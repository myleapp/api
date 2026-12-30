// Copied by sdk/generator from sdk/generator/templates/cli/src/invoke.rs: edit the template.

//! Making a call: a resource command or a raw HTTP command becomes an [`Invocation`] (the operation, its path, query
//! and body), sent through the SDK's raw request — the client's key, `Myle-API-Version`, `Myle-Client: cli/…`,
//! idempotency key and retries — then printed. A raw path that matches an operation of the table is typed like the
//! resource command (`-d` after its schema, its idempotency, its pagination, its files). A file answer (a PDF) is
//! written as received with `-o <file>` (`-o -`: stdout), never printed on a terminal.
//!
//! The credential, in Stripe's order: `--api-key`, `MYLE_API_KEY`, then the project's — its key, or its browser login
//! (`myle login`, [`crate::credentials`]), whose access token is renewed through the SDK's token provider.

use std::io::{BufRead, IsTerminal, Write};
use std::sync::Arc;
use std::time::Instant;

use myle::ResponseInfo;

use clap::Args;
use myle::{Method, Myle};
use serde_json::{Map, Value};

use crate::commands::OPS;
use crate::config::Config;
use crate::credentials::{Provider, Session, Store, StoreKind};
use crate::data;
use crate::multipart;
use crate::output::{Format, Output};
use crate::Settings;

/// An operation of the API, as the CLI needs it.
#[derive(Debug)]
pub struct Op {
    pub id: &'static str,
    pub resource: &'static str,
    pub verb: &'static str,
    pub method: &'static str,
    pub path: &'static str,
    /// Under `/organizations/{id}`: the organization comes from `--organization` or the project.
    pub organization: bool,
    pub summary: &'static str,
    /// A list: `Some(true)` follows `nextCursor`, `Some(false)` is one page.
    pub list: Option<bool>,
    pub idempotent: bool,
    pub if_match: bool,
    pub authenticated: bool,
    pub destructive: bool,
    pub merge_patch: bool,
    pub session_only: bool,
    pub body: Option<&'static [Member]>,
    pub query: &'static [Member],
    /// The files it can answer instead of JSON (`--format pdf -o invoice.pdf`).
    pub files: &'static [FileOp],
    /// It answers files only: `-o` is needed.
    pub files_only: bool,
    /// It receives a file (`multipart/form-data`): `--file <path>`, the other parts as flags.
    pub upload: Option<UploadOp>,
}

/// The `multipart/form-data` body of an operation that receives a file.
#[derive(Debug)]
pub struct UploadOp {
    /// The name of the file part (`file`).
    pub file_field: &'static str,
    pub file_required: bool,
    /// The text parts (`filename`, `importId`), sent as flags.
    pub fields: &'static [Member],
}

/// A file an operation can answer (`Accept: application/pdf`).
#[derive(Debug)]
pub struct FileOp {
    /// Sent as `Accept`.
    pub accept: &'static str,
    /// The `--format` value naming it: its extension (`pdf`).
    pub extension: &'static str,
    /// The query parameter only this file reads whose values name variants of it (`format`: `pdf`, `facturx`): sent
    /// with `--format <value>`.
    pub selector: Option<(&'static str, &'static [&'static str])>,
}

impl FileOp {
    fn names(&self, format: &str) -> bool {
        self.extension == format || self.selector.is_some_and(|(_, values)| values.contains(&format))
    }
}

/// A member of a body or a query parameter.
#[derive(Debug)]
pub struct Member {
    pub name: &'static str,
    pub kind: Kind,
    pub required: bool,
}

/// What a member holds, for typing `-d` values (every kind exists for some document, not all for every one).
#[derive(Debug)]
#[allow(dead_code)]
pub enum Kind {
    String,
    Integer,
    Number,
    Boolean,
    Any,
    Enum(&'static [&'static str]),
    Array(&'static Kind),
    Map(&'static Kind),
    Object(&'static [Member]),
}

/// The flags of every call.
#[derive(Debug, Args, Default)]
pub struct CallArgs {
    /// Data: key=value (nested a[b]=c, arrays a[]=x), key:=<JSON>, or @file.json / @- (stdin) for a whole JSON
    /// body. Query parameters on GET and DELETE
    #[arg(short = 'd', long = "data", value_name = "DATA")]
    pub data: Vec<String>,
    /// An extra header: -H "traceparent: 00-…". It replaces the CLI's own of the same name: -H "Myle-Client:
    /// my-export/1.0.0" names your program in Myle's logs instead of cli/<version>
    #[arg(short = 'H', long = "header", value_name = "NAME: VALUE")]
    pub headers: Vec<String>,
    /// Print the response's status and headers before its body, on stdout (on stderr before an error). With
    /// --format json, one JSON object instead: {status, headers, body} (headers by lowercase name), so that a pipe
    /// reads a header with jq: -i --format json | jq -r '.headers.etag'
    #[arg(short = 'i', long = "show-headers")]
    pub show_headers: bool,
    /// Write the answer's body to FILE instead of stdout (- for stdout): a file answer (a PDF) as received, JSON as it
    /// would print. On a command that answers a file (its help says « Answers a file »), -o downloads the file;
    /// --format picks which one
    #[arg(short = 'o', long = "output", value_name = "FILE")]
    pub output: Option<String>,
    /// The Idempotency-Key to send (one is generated for a POST)
    #[arg(long = "idempotency-key", visible_alias = "idempotency", value_name = "KEY")]
    pub idempotency_key: Option<String>,
    /// If-Match: the etag you read; the call fails with 412 if the resource changed since
    #[arg(long = "if-match", value_name = "ETAG")]
    pub if_match: Option<String>,
    /// The Myle-API-Version to send [default: the CLI's, or the project's api_version]
    #[arg(short = 'v', long = "version", value_name = "YYYY-MM-DD")]
    pub api_version: Option<String>,
    /// Every page of a list, following nextCursor
    #[arg(long = "all", visible_alias = "auto-paging")]
    pub all: bool,
    /// Do not ask before a delete (needed off a terminal)
    #[arg(short = 'c', long = "confirm")]
    pub confirm: bool,
}

/// `myle get|post|patch|delete <path>`.
#[derive(Debug, Args)]
pub struct RawArgs {
    /// The path, from the API's root: /organizations/organization_…/articles
    #[arg(value_name = "PATH")]
    pub path: String,
    /// The number of items of a list's page (GET)
    #[arg(short = 'l', long, value_name = "N")]
    pub limit: Option<u32>,
    /// The cursor to start a list from (GET)
    #[arg(long, value_name = "CURSOR")]
    pub cursor: Option<String>,
    #[command(flatten)]
    pub call: CallArgs,
}

/// A call to make.
#[derive(Debug)]
pub struct Invocation {
    pub op: Option<&'static Op>,
    pub method: &'static str,
    /// A raw command's path; a resource command's comes from the operation and `ids`.
    pub raw_path: Option<String>,
    /// The organization given as a positional argument (`myle organizations retrieve <id>`).
    pub organization: Option<String>,
    pub ids: Vec<(&'static str, String)>,
    pub query: Vec<(String, String)>,
    pub body: Map<String, Value>,
    /// An upload's file: a path (`-` for stdin), its media type when given, and its text parts.
    pub file: Option<String>,
    pub file_content_type: Option<String>,
    pub form: Vec<(String, String)>,
    pub call: CallArgs,
}

// `new`, `query` and `body` serve the generated resource commands (none for a document without operations).
#[allow(dead_code)]
impl Invocation {
    pub fn new(op: &'static Op, call: CallArgs) -> Self {
        Self { op: Some(op), method: op.method, raw_path: None, organization: None, ids: Vec::new(), query: Vec::new(), body: Map::new(), file: None, file_content_type: None, form: Vec::new(), call }
    }

    pub fn raw(method: &'static str, args: RawArgs) -> Self {
        let mut inv = Self { op: None, method, raw_path: Some(args.path), organization: None, ids: Vec::new(), query: Vec::new(), body: Map::new(), file: None, file_content_type: None, form: Vec::new(), call: args.call };
        if let Some(limit) = args.limit {
            inv.query.push(("limit".into(), limit.to_string()));
        }
        if let Some(cursor) = args.cursor {
            inv.query.push(("cursor".into(), cursor));
        }
        inv
    }

    /// A typed flag of a query parameter (an array: one pair per value).
    pub fn query(&mut self, name: &str, value: Value) {
        let text = |v: &Value| match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        match value {
            Value::Array(values) => self.query.extend(values.iter().map(|v| (name.to_string(), text(v)))),
            other => self.query.push((name.to_string(), text(&other))),
        }
    }

    /// A typed flag of a text part of an upload.
    pub fn form(&mut self, name: &str, value: Value) {
        let text = match value {
            Value::String(s) => s,
            other => other.to_string(),
        };
        self.form.retain(|(n, _)| n != name);
        self.form.push((name.to_string(), text));
    }

    /// A typed flag of a body member.
    pub fn body(&mut self, name: &str, value: Value) {
        self.body.insert(name.to_string(), value);
    }
}

/// Why a command failed: the SDK's error (an error answer, the network), the same with what the CLI knows about it
/// (`hint`, added to the error object), or the CLI's own.
#[derive(Debug)]
pub enum Failure {
    Sdk(myle::Error),
    Hinted { error: myle::Error, hint: String },
    Local { code: String, message: String },
}

impl Failure {
    pub fn local(code: &str, message: impl Into<String>) -> Self {
        Failure::Local { code: code.to_string(), message: message.into() }
    }
}

impl From<myle::Error> for Failure {
    fn from(e: myle::Error) -> Self {
        Failure::Sdk(e)
    }
}

/// Where the credential comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Flag,
    Env,
    Config,
    Keyring,
    File,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Flag => "flag",
            Source::Env => "env",
            Source::Config => "config",
            Source::Keyring => "keyring",
            Source::File => "file",
        }
    }
}

impl From<Source> for Value {
    fn from(s: Source) -> Value {
        Value::String(s.name().into())
    }
}

/// What a call authenticates with.
pub enum Credential {
    /// An API key: `--api-key`, `MYLE_API_KEY` or the project's.
    Key(String, Source),
    /// The project's browser login.
    Login(Arc<Session>),
    /// An access token just obtained (`myle login`, before anything is stored).
    Bearer(String),
}

impl Credential {
    pub fn source(&self) -> Option<Source> {
        match self {
            Credential::Key(_, source) => Some(*source),
            Credential::Login(session) => Some(match session.store.kind {
                StoreKind::Keyring => Source::Keyring,
                StoreKind::File => Source::File,
            }),
            Credential::Bearer(_) => None,
        }
    }
}

/// The API's address of a project: `MYLE_BASE_URL`, else its `base_url`, else <https://api.myleapp.fr>.
pub fn base_url(project: &str, config: &Config) -> String {
    env("MYLE_BASE_URL").or_else(|| config.get(project, "base_url")).unwrap_or_else(|| myle::DEFAULT_BASE_URL.to_string()).trim_end_matches('/').to_string()
}

/// Where a project's browser login is kept, if it has one (`auth = "oauth"` in its table).
pub fn login_store(project: &str, config: &Config) -> Option<Store> {
    if config.get(project, "auth").as_deref() != Some("oauth") {
        return None;
    }
    let kind = config.get(project, "credentials").and_then(|k| StoreKind::parse(&k)).unwrap_or(StoreKind::Keyring);
    Some(Store::new(kind, &config.dir(), project, &base_url(project, config)))
}

/// What every call needs: the client, the organization, how to print.
pub struct Context<'a> {
    pub credential: Option<Credential>,
    pub organization: Option<String>,
    base_url: Option<String>,
    api_version: Option<String>,
    accept_language: Option<String>,
    max_retries: Option<u32>,
    /// `--format pdf`: the file to ask for.
    file_format: Option<String>,
    project: String,
    out: &'a Output,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

impl<'a> Context<'a> {
    /// The settings, in Stripe's order: the flag, the environment, the project of the config file (its browser login,
    /// else its key).
    pub fn new(settings: &Settings, project: &str, config: &Config, out: &'a Output) -> Result<Self, Failure> {
        let key = settings
            .api_key
            .clone()
            .map(|k| (k, Source::Flag))
            .or_else(|| env("MYLE_API_KEY").map(|k| (k, Source::Env)));
        let credential = match key {
            Some((key, source)) => Some(Credential::Key(key, source)),
            None => match login_store(project, config) {
                Some(store) => {
                    let where_ = store.describe();
                    let session = Session::open(store, out.logger())?.ok_or_else(|| {
                        Failure::local(
                            "cli.not-logged-in",
                            format!("Project {project} has no connection left in {where_}: run `myle login`"),
                        )
                    })?;
                    Some(Credential::Login(session))
                }
                None => config.get(project, "api_key").map(|k| Credential::Key(k, Source::Config)),
            },
        };
        Ok(Self::with(credential, settings, project, config, out))
    }

    /// The same settings with this credential.
    pub fn with(credential: Option<Credential>, settings: &Settings, project: &str, config: &Config, out: &'a Output) -> Self {
        let organization = settings.organization.clone().or_else(|| env("MYLE_ORGANIZATION")).or_else(|| config.get(project, "organization"));
        Self {
            credential,
            organization,
            base_url: env("MYLE_BASE_URL").or_else(|| config.get(project, "base_url")),
            api_version: config.get(project, "api_version"),
            accept_language: settings.accept_language.clone().or_else(|| config.get(project, "accept_language")),
            max_retries: settings.max_retries,
            file_format: settings.file_format.clone(),
            project: project.to_string(),
            out,
        }
    }

    fn client(&self) -> Result<Myle, Failure> {
        let mut builder = Myle::builder().myle_client(format!("cli/{}", env!("CARGO_PKG_VERSION")));
        match &self.credential {
            Some(Credential::Key(key, _)) | Some(Credential::Bearer(key)) => builder = builder.api_key(key),
            Some(Credential::Login(session)) => builder = builder.token_provider(Provider(session.clone())),
            None => {}
        }
        if let Some(url) = &self.base_url {
            builder = builder.base_url(url);
        }
        if let Some(version) = &self.api_version {
            builder = builder.api_version(version);
        }
        if let Some(language) = &self.accept_language {
            builder = builder.accept_language(language);
        }
        if let Some(retries) = self.max_retries {
            builder = builder.max_retries(retries);
        }
        let log = self.out.logger();
        builder = builder.on_deprecation(move |n| {
            log.warn(&format!(
                "{} {} answered with the deprecated behavior of Myle-API-Version {}{}{}",
                n.method,
                n.path,
                n.api_version,
                n.sunset.as_deref().map(|s| format!(", served until {s}")).unwrap_or_default(),
                n.link.as_deref().map(|l| format!(": {l}")).unwrap_or_default()
            ))
        });
        Ok(builder.build()?)
    }

    fn need_key(&self) -> Result<(), Failure> {
        if self.credential.is_none() {
            return Err(Failure::local(
                "cli.no-api-key",
                format!("Not logged in for project {}: run `myle login`, pass --api-key, or set MYLE_API_KEY", self.project),
            ));
        }
        Ok(())
    }

    /// `GET /me`, for `whoami`, `auth status` and `login`.
    pub async fn call_me(&self) -> Result<Value, Failure> {
        self.need_key()?;
        let answer = self.client()?.request(Method::GET, "/me").operation("getMe", "/me").send().await.map_err(|e| self.failure(e, None))?;
        Ok(answer.json()?)
    }

    /// An organization's name, to show next to its id: `None` when Myle does not say it (the id is then shown alone).
    /// On one line whatever was typed in Myle: it goes to a terminal.
    pub async fn organization_name(&self, id: &str) -> Option<String> {
        let path = format!("/organizations/{id}");
        let answer = self.client().ok()?.request(Method::GET, &path).operation("getOrganization", "/organizations/{id}").send().await.ok()?;
        let body: Value = answer.json().ok()?;
        let name: String = body["name"].as_str()?.chars().filter(|c| !c.is_control()).collect();
        Some(name.trim().to_string()).filter(|n| !n.is_empty())
    }

    /// What the CLI knows of an error of the API: a renewal of the login that failed (its own error), an organization
    /// out of the login's authorization, an operation no credential of a terminal may call.
    fn failure(&self, error: myle::Error, organization: Option<&str>) -> Failure {
        let login = match &self.credential {
            Some(Credential::Login(session)) => {
                if let Some(failure) = session.take_failure() {
                    return failure;
                }
                Some(session)
            }
            _ => None,
        };
        let Some(meta) = error.api_error() else { return Failure::Sdk(error) };
        let hint = match (meta.status, meta.code.as_str()) {
            (403, "auth.session.refused") => login.map(|session| {
                let granted = session.tokens().organization_ids;
                match (organization, granted) {
                    (Some(org), Some(granted)) if !granted.iter().any(|g| g == org) => format!(
                        "Organization {org} is not in the authorization of this login (it covers {}): run `myle login` \
                         again and tick it on Myle's consent page",
                        if granted.is_empty() { "none".to_string() } else { granted.join(", ") }
                    ),
                    _ => "This login may not reach it: an organization not ticked on Myle's consent page is refused. \
                          Run `myle login` again to change them"
                        .to_string(),
                }
            }),
            (403, "auth.session.required") => Some(
                "Only a person signed in to Myle (the web app) can do this: neither `myle login` nor an API key may"
                    .to_string(),
            ),
            _ => None,
        };
        match hint {
            Some(hint) => Failure::Hinted { error, hint },
            None => Failure::Sdk(error),
        }
    }

    /// Sends an invocation and prints its answer.
    pub async fn invoke(&self, mut inv: Invocation) -> Result<(), Failure> {
        let (path, op) = self.resolve(&inv)?;
        let method = Method::from_bytes(inv.method.as_bytes()).map_err(|_| Failure::local("cli.method", inv.method))?;
        let items: Vec<data::Item> = inv.call.data.iter().map(|d| data::parse(d)).collect::<Result<_, _>>().map_err(|e| Failure::local("cli.data", e))?;
        let in_query = matches!(inv.method, "GET" | "DELETE");
        if in_query {
            data::apply_query(&items, &mut inv.query).map_err(|e| Failure::local("cli.data", e))?;
        } else {
            data::apply_body(&items, &mut inv.body, op.and_then(|o| o.body)).map_err(|e| Failure::local("cli.data", e))?;
        }
        if let Some(op) = op {
            check(op, &inv, in_query, self.out)?;
        }
        let upload = match op.and_then(|o| o.upload.as_ref()) {
            Some(u) => Some(multipart::prepare(u, &mut inv)?),
            None => None,
        };
        let file = self.file_choice(op, &mut inv)?;
        if inv.call.show_headers && self.out.format == Format::Jsonl {
            return Err(Failure::local("cli.show-headers", "-i takes --format json ({status, headers, body}), not jsonl"));
        }
        self.out.show_error_headers(inv.call.show_headers);
        if op.is_none_or(|o| o.authenticated) {
            self.need_key()?;
        }
        if op.map_or(inv.method == "DELETE", |o| o.destructive) && !inv.call.confirm {
            self.confirm(inv.method, &path)?;
        }

        let mut request = self.client()?.request(method, path.clone());
        if let Some(op) = op {
            request = request.operation(op.id, op.path).idempotent(op.idempotent).authenticated(op.authenticated);
            if op.body.is_some() || !inv.body.is_empty() {
                request = request.content_type(if op.merge_patch { "application/merge-patch+json" } else { "application/json" });
            }
        }
        let send_body = !in_query && (op.is_some_and(|o| o.body.is_some()) || !inv.body.is_empty());
        if send_body {
            request = request.json(Value::Object(std::mem::take(&mut inv.body)));
        }
        if let Some((content_type, body)) = upload {
            request = request.header("Content-Type", content_type).raw_body(body);
        }
        if let Some(key) = &inv.call.idempotency_key {
            request = request.idempotency_key(key);
        }
        if let Some(etag) = &inv.call.if_match {
            request = request.if_match(etag.as_str());
        }
        if let Some(version) = &inv.call.api_version {
            request = request.header("Myle-API-Version", version);
        }
        if let Some(file) = file {
            request = request.header("Accept", file.accept);
        } else if op.is_none() {
            // A route added to the API after this version: nothing says whether it answers JSON or a file.
            request = request.header("Accept", "application/json, */*;q=0.1");
        }
        for header in &inv.call.headers {
            let (name, value) = header
                .split_once(':')
                .ok_or_else(|| Failure::local("cli.header", format!("-H {header}: expected \"Name: value\"")))?;
            request = request.header(name.trim(), value.trim());
        }

        let follow = inv.call.all && inv.method == "GET" && op.is_none_or(|o| o.list == Some(true));
        let mut query = inv.query.clone();
        let mut collected: Vec<Value> = Vec::new();
        let mut lines = String::new();
        let mut info: Option<ResponseInfo> = None;
        let mut first = true;
        loop {
            let mut call = request.clone();
            for (k, v) in &query {
                call = call.query(k, v);
            }
            let started = Instant::now();
            self.out.debug(&format!("{} {}{}", inv.method, path, query_string(&query)));
            let answer = call.send().await;
            let elapsed = started.elapsed().as_millis();
            let answer = match answer {
                Ok(a) => a,
                Err(e) => {
                    self.out.debug(&format!("← {} in {elapsed} ms", e.status().map_or("no answer".into(), |s| s.to_string())));
                    return Err(self.failure(e, organization_of(&path)));
                }
            };
            self.out.debug(&format!(
                "← {} in {elapsed} ms (request {})",
                answer.info.status,
                answer.info.request_id().unwrap_or("-")
            ));
            let envelope = inv.call.show_headers && self.out.format_explicit && self.out.format == Format::Json;
            if file.is_some() || !is_json(&answer.info, &answer.body) {
                if inv.call.show_headers {
                    self.out.headers(answer.info.status, &header_pairs(&answer.info));
                }
                return self.write_file(&answer.info, &answer.body, inv.call.output.as_deref());
            }
            if first && inv.call.show_headers && !envelope {
                self.out.headers(answer.info.status, &header_pairs(&answer.info));
            }
            if first {
                info = Some(answer.info.clone());
            }
            first = false;
            let body = answer.json()?;
            if !follow {
                return match &info {
                    Some(info) if envelope => self.deliver(&self.out.render(&enveloped(info, body)), &inv),
                    _ => self.deliver(&self.print(&body), &inv),
                };
            }
            let next = body.get("nextCursor").and_then(Value::as_str).map(str::to_string);
            let items = body.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
            if self.out.format == Format::Jsonl {
                lines.push_str(&self.out.render_items(&items));
                if inv.call.output.is_none() {
                    self.out.text(&std::mem::take(&mut lines));
                }
            } else {
                collected.extend(items);
            }
            match next {
                Some(cursor) => {
                    query.retain(|(k, _)| k != "cursor");
                    query.push(("cursor".into(), cursor));
                }
                None => break,
            }
        }
        if self.out.format == Format::Json {
            let mut all = Map::new();
            all.insert("data".into(), Value::Array(collected));
            let all = Value::Object(all);
            return match &info {
                Some(info) if inv.call.show_headers && self.out.format_explicit => {
                    self.deliver(&self.out.render(&enveloped(info, all)), &inv)
                }
                _ => self.deliver(&self.out.render(&all), &inv),
            };
        }
        self.deliver(&lines, &inv)
    }

    /// What a JSON answer prints: the value, or a list's items one per line in `jsonl`; nothing for no body.
    fn print(&self, body: &Value) -> String {
        match (self.out.format, body) {
            (_, Value::Null) => String::new(),
            (Format::Jsonl, Value::Object(o)) if o.get("data").is_some_and(Value::is_array) => {
                self.out.render_items(o["data"].as_array().map(Vec::as_slice).unwrap_or_default())
            }
            _ => self.out.render(body),
        }
    }

    /// Prints on stdout, or writes into `-o <file>` (`-o -`: stdout).
    fn deliver(&self, text: &str, inv: &Invocation) -> Result<(), Failure> {
        match inv.call.output.as_deref() {
            None | Some("-") => {
                if !text.is_empty() {
                    self.out.text(text);
                }
                Ok(())
            }
            Some(path) => write(path, text.as_bytes()),
        }
    }

    /// A file answer (or any answer that is not JSON): its bytes as received into `-o <file>` or stdout (`-o -`);
    /// without `-o`, nothing is written (a PDF on a terminal is noise, and a pipe would get it by surprise).
    fn write_file(&self, info: &ResponseInfo, body: &[u8], output: Option<&str>) -> Result<(), Failure> {
        let content_type = info.headers.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream");
        match output {
            None => Err(Failure::local(
                "cli.output-required",
                format!("The answer is a file ({content_type}, {} bytes): pass -o <file>, or -o - for stdout", body.len()),
            )),
            Some("-") => {
                let mut stdout = std::io::stdout().lock();
                stdout.write_all(body).and_then(|()| stdout.flush()).map_err(|e| Failure::local("cli.output", e.to_string()))
            }
            Some(path) => {
                write(path, body)?;
                self.out.info(&format!("Saved {path} ({content_type}, {} bytes).", body.len()));
                Ok(())
            }
        }
    }

    /// The file an invocation asks for: `--format <file format>` (its selector sent as a query parameter), or `-o`
    /// on an operation that answers a file; `None` for JSON.
    fn file_choice(&self, op: Option<&'static Op>, inv: &mut Invocation) -> Result<Option<&'static FileOp>, Failure> {
        let files = op.map_or(&[][..], |o| o.files);
        let what = op.map_or_else(|| format!("{} {}", inv.method, inv.raw_path.as_deref().unwrap_or_default()), |o| format!("{} {}", o.resource, o.verb));
        let output = inv.call.output.is_some();
        let needs_output = |format: &str| {
            Failure::local(
                "cli.output-required",
                format!("{what} answers {}: pass -o <file>, or -o - for stdout", if format == "file" { "a file".to_string() } else { format!("a {format} file") }),
            )
        };
        let Some(format) = &self.file_format else {
            if op.is_some_and(|o| o.files_only) && !output {
                return Err(needs_output(files.first().map_or("", |f| f.extension)));
            }
            return Ok(if output { files.first() } else { None });
        };
        let Some(file) = files.iter().find(|f| f.names(format)) else {
            let mut known: Vec<&str> = files.iter().flat_map(|f| std::iter::once(f.extension).chain(f.selector.map_or(&[][..], |(_, v)| v).iter().copied())).collect();
            known.dedup();
            let others = if known.is_empty() { String::new() } else { format!(" or {}", known.join(", ")) };
            return Err(Failure::local("cli.format", format!("{what} answers no {format} file: --format json, jsonl{others}")));
        };
        if !output {
            return Err(needs_output(format));
        }
        if let Some((param, values)) = file.selector
            && values.contains(&format.as_str())
        {
            inv.query.retain(|(k, _)| k != param);
            inv.query.push((param.to_string(), format.clone()));
        }
        Ok(Some(file))
    }

    /// The concrete path and the operation of an invocation.
    fn resolve(&self, inv: &Invocation) -> Result<(String, Option<&'static Op>), Failure> {
        if let Some(raw) = &inv.raw_path {
            let mut path = raw.clone();
            for prefix in [self.base_url.as_deref().unwrap_or(myle::DEFAULT_BASE_URL), myle::DEFAULT_BASE_URL] {
                if let Some(rest) = path.strip_prefix(prefix.trim_end_matches('/')) {
                    path = rest.to_string();
                }
            }
            if !path.starts_with('/') {
                path = format!("/{path}");
            }
            let op = find_op(inv.method, path.split('?').next().unwrap_or_default());
            return Ok((path, op));
        }
        let op = inv.op.ok_or_else(|| Failure::local("cli.internal", "an invocation without operation"))?;
        let mut path = op.path.to_string();
        if op.organization {
            let organization = inv.organization.clone().or_else(|| self.organization.clone()).ok_or_else(|| {
                Failure::local(
                    "cli.no-organization",
                    format!(
                        "No organization: pass --organization organization_…, or store one for project {} with \
                         `myle config --set organization organization_…`",
                        self.project
                    ),
                )
            })?;
            path = path.replace("{id}", &encode(&organization));
        }
        for (name, value) in &inv.ids {
            path = path.replace(&format!("{{{name}}}"), &encode(value));
        }
        Ok((path, Some(op)))
    }

    fn confirm(&self, method: &str, path: &str) -> Result<(), Failure> {
        if !(std::io::stdin().is_terminal() && std::io::stderr().is_terminal()) {
            return Err(Failure::local(
                "cli.confirmation-required",
                format!("{method} {path}: pass --confirm to delete without a terminal to ask on"),
            ));
        }
        eprint!("Are you sure you want to perform the command: {method} {path}? [y/N] ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
        if matches!(line.trim(), "y" | "Y" | "yes" | "Yes") {
            Ok(())
        } else {
            Err(Failure::local("cli.cancelled", "cancelled: nothing was deleted"))
        }
    }
}

/// What the table says about an invocation, before it goes out: required members, enum values, flags it ignores.
fn check(op: &Op, inv: &Invocation, in_query: bool, out: &Output) -> Result<(), Failure> {
    if inv.call.if_match.is_some() && !op.if_match {
        return Err(Failure::local("cli.if-match", format!("{} {} takes no If-Match", op.method, op.path)));
    }
    if op.session_only {
        out.warn(&format!(
            "{} {} needs a person signed in to Myle: an API key gets 403 auth.session.required",
            op.method, op.path
        ));
    }
    if in_query {
        for (name, _) in &inv.query {
            if !op.query.iter().any(|m| m.name == name) {
                out.warn(&format!("{} {} has no query parameter {name:?}", op.method, op.path));
            }
        }
    }
    if let Some(members) = op.body {
        if let Some(missing) = members.iter().find(|m| m.required && !inv.body.contains_key(m.name)) {
            return Err(Failure::local(
                "cli.missing-member",
                format!("{}: `{}` is required (-d {}=…)", op.id, missing.name, missing.name),
            ));
        }
        for m in members {
            if let (Kind::Enum(values), Some(Value::String(v))) = (&m.kind, inv.body.get(m.name))
                && !values.contains(&v.as_str())
            {
                return Err(Failure::local("cli.data", format!("-d {}={v}: one of {}", m.name, values.join(", "))));
            }
        }
    }
    Ok(())
}

/// Whether an answer is JSON (its `Content-Type`, or no type and no body).
fn is_json(info: &ResponseInfo, body: &[u8]) -> bool {
    match info.headers.get("content-type").and_then(|v| v.to_str().ok()) {
        Some(t) => {
            let t = t.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
            t == "application/json" || t.ends_with("+json")
        }
        None => body.is_empty() || body.first().is_some_and(|b| matches!(b, b'{' | b'[')),
    }
}

/// The headers of an answer, by lowercase name, in order.
pub fn header_pairs(info: &ResponseInfo) -> Vec<(String, String)> {
    info.headers.iter().map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string())).collect()
}

/// `-i --format json`: `{status, headers, body}`, a header's values joined by `, `.
pub fn enveloped(info: &ResponseInfo, body: Value) -> Value {
    let mut headers = Map::new();
    for (name, value) in header_pairs(info) {
        match headers.get_mut(&name) {
            Some(Value::String(s)) => {
                s.push_str(", ");
                s.push_str(&value);
            }
            _ => {
                headers.insert(name, Value::String(value));
            }
        }
    }
    serde_json::json!({ "status": info.status, "headers": headers, "body": body })
}

fn write(path: &str, bytes: &[u8]) -> Result<(), Failure> {
    std::fs::write(path, bytes).map_err(|e| Failure::local("cli.output", format!("cannot write {path}: {e}")))
}

/// The organization of a path: `/organizations/<id>/…`.
fn organization_of(path: &str) -> Option<&str> {
    let mut segments = path.split('?').next().unwrap_or_default().split('/').filter(|s| !s.is_empty());
    while let Some(segment) = segments.next() {
        if segment == "organizations" {
            return segments.next();
        }
    }
    None
}

fn query_string(query: &[(String, String)]) -> String {
    if query.is_empty() {
        return String::new();
    }
    "?".to_string() + &query.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&")
}

/// A path segment percent-encoded.
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// The operation a method and a concrete path call (literal segments win over parameters).
pub fn find_op(method: &str, path: &str) -> Option<&'static Op> {
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut best: Option<(usize, &'static Op)> = None;
    for op in OPS.iter().filter(|o| o.method == method) {
        let template: Vec<&str> = op.path.split('/').filter(|s| !s.is_empty()).collect();
        if template.len() != segments.len() {
            continue;
        }
        let mut literal = 0;
        if template.iter().zip(&segments).all(|(t, s)| t.starts_with('{') || { literal += 1; t == s }) && best.is_none_or(|(n, _)| literal > n) {
            best = Some((literal, op));
        }
    }
    best.map(|(_, op)| op)
}
