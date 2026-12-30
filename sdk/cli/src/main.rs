// Copied by sdk/generator from sdk/generator/templates/cli/src/main.rs: edit the template.

//! `myle`: the Myle API from a terminal, with the Stripe CLI's commands and habits (`myle login`, `myle articles
//! list`, `myle get /…`, `-d key=value`, `--project-name`), on the Rust SDK. Guide:
//! <https://developers.myleapp.fr/en/guides/cli>.

mod auth;
mod commands;
mod config;
mod credentials;
mod data;
mod invoke;
mod multipart;
mod output;

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{ArgAction, Args, CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use serde_json::json;

use crate::commands::ResourceCommand;
use crate::config::{mask, Config};
use crate::credentials::{Session, Store, StoreKind, Tokens};
use crate::invoke::{Context, Credential, Failure, Invocation, RawArgs, Source};
use crate::output::{Color, Format, Level, Output};

/// The CLI's version (the SDK's: one version for every package of a publication).
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The Myle API from your terminal: resource commands, raw HTTP requests, keys kept per project.
///
/// Start with `myle login` (the browser), then `myle resources`. Every answer is JSON on stdout (a file, a PDF,
/// with `-o <file>`); errors are the API's error object on stderr, with exit code 1.
///
/// In a script, pass `--format json`: warnings and other messages are then off (stderr holds the error object
/// alone), unless `--log-level warn|info|debug` asks for them, as JSON lines on stderr. `-i --format json` prints
/// `{status, headers, body}`: `myle articles retrieve article_… -i --format json | jq -r '.headers.etag'`.
#[derive(Debug, Parser)]
#[command(name = "myle", version, disable_version_flag = true, max_term_width = 110)]
struct Cli {
    /// Print the version
    #[arg(short = 'v', long = "version", action = ArgAction::Version)]
    version: Option<bool>,

    #[command(flatten)]
    global: Global,

    #[command(subcommand)]
    command: Command,
}

/// The flags every command takes.
#[derive(Debug, Args)]
struct Global {
    /// Use this API key for this command only (overrides MYLE_API_KEY and the project's key)
    #[arg(long, global = true, value_name = "KEY", hide_env_values = true)]
    api_key: Option<String>,

    /// The project (a profile of the config file: a login or a key, an organization) [default: default]
    #[arg(short = 'p', long, global = true, value_name = "NAME", env = "MYLE_PROJECT_NAME")]
    project_name: Option<String>,

    /// The organization of the resource commands [default: the project's]
    #[arg(long, global = true, value_name = "ORGANIZATION_ID")]
    organization: Option<String>,

    /// The output: json (pretty on a terminal, compact in a pipe), jsonl (a list's items one per line), or the file
    /// of a command that answers one (its help says « Answers a file »), written with -o. Given json or jsonl, logs
    /// are off unless --log-level says otherwise, and JSON lines [default: json]
    #[arg(long, global = true, value_name = "FORMAT", value_parser = output::format_parser())]
    format: Option<String>,

    /// How many times a call is retried after a network error, a 429 or a 5xx when repeating is safe (0: never)
    /// [default: 2]
    #[arg(long, global = true, value_name = "N", env = "MYLE_MAX_RETRIES")]
    max_retries: Option<u32>,

    /// The language of error messages, fr or en (Accept-Language) [default: the project's accept_language, else
    /// English]
    #[arg(long, global = true, value_name = "TAG", env = "MYLE_ACCEPT_LANGUAGE")]
    accept_language: Option<String>,

    /// Colors: on, off, or auto (on a terminal, unless NO_COLOR is set)
    #[arg(long, global = true, value_enum, default_value_t = Color::Auto)]
    color: Color,

    /// How much to log on stderr [default: info; error with --format json or jsonl, where the logs given are JSON
    /// lines: {"level": "warn", "message": "…"}]
    #[arg(long, global = true, value_enum)]
    log_level: Option<Level>,

    /// The config file [default: $XDG_CONFIG_HOME/myle/config.toml, else ~/.config/myle/config.toml]
    #[arg(long, global = true, value_name = "FILE")]
    config: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Log in to Myle in the browser (or store an API key: --with-key), for the project
    Login(LoginArgs),
    /// Log out: revoke the project's login in Myle and forget it (forget its key)
    Logout {
        /// Every project
        #[arg(long)]
        all: bool,
    },
    /// The project's login: `auth status`, `auth token`
    #[command(subcommand)]
    Auth(AuthCommand),
    /// Show or change the project's settings (api_key, organization, base_url, api_version, accept_language,
    /// credential_store)
    #[command(arg_required_else_help = true)]
    Config(ConfigArgs),
    /// Who the credential is: the user (GET /me), the project, the key's id and suffix (JSON; see `auth status`)
    Whoami,
    /// GET a path of the API: myle get /organizations/organization_…/articles --limit 3
    Get(RawArgs),
    /// POST to a path of the API: myle post /organizations/organization_…/articles -d name=…
    Post(RawArgs),
    /// PATCH a path of the API (a merge patch): myle patch /organizations/…/articles/article_… -d name=…
    Patch(RawArgs),
    /// DELETE a path of the API (asks on a terminal, refused off one, without --confirm)
    Delete(RawArgs),
    /// List the resource commands and their verbs
    Resources,
    /// Print a completion script: myle completion --shell bash > /etc/bash_completion.d/myle
    Completion {
        /// The shell
        #[arg(long, value_enum)]
        shell: Shell,
    },
    /// Print the version and the Myle-API-Version
    Version,
    #[command(flatten)]
    Resource(Box<ResourceCommand>),
}

/// Plain `myle login` on a terminal opens Myle's consent page in the browser, and the browser comes back to the
/// terminal; with no browser here (--no-browser, SSH, no display) it prints the address to open anywhere and asks for
/// the code that page shows. The login is kept in the system keyring (else in credentials.toml, mode 600), renewed as
/// it is used, and ends after 90 days unused. Scripts and CI keep API keys: `echo "$MYLE_KEY" | myle login --with-key`.
#[derive(Debug, Args)]
struct LoginArgs {
    /// Read an API key on stdin, without a prompt (a script, the CI): never as an argument
    #[arg(long, conflicts_with_all = ["interactive", "no_browser", "web"])]
    with_key: bool,
    /// Paste an API key at a prompt (read on stdin, never as an argument)
    #[arg(short = 'i', long, conflicts_with_all = ["no_browser", "web"])]
    interactive: bool,
    /// Log in without opening a browser here: open the address it prints on any device, paste the code it shows
    #[arg(long)]
    no_browser: bool,
    /// Log in with the browser even off a terminal (where plain `myle login` reads a key on stdin)
    #[arg(long)]
    web: bool,
}

#[derive(Debug, Subcommand)]
enum AuthCommand {
    /// The project's credential: its kind, where it comes from, the user, the organizations, when it ends. Exit 1 when
    /// not logged in. Text, or JSON with --format json
    Status,
    /// Print an access token of the project's login, valid 5 minutes at least (renewed if needed), never the refresh
    /// token: --format json prints {accessToken, expiresAt}. For the MCP server and a one-off curl
    Token,
}

#[derive(Debug, Args)]
struct ConfigArgs {
    /// Print the config file (keys shown by their id and suffix)
    #[arg(long)]
    list: bool,
    /// Set a setting of the project: organization, base_url, api_version, accept_language
    #[arg(long, num_args = 2, value_names = ["KEY", "VALUE"])]
    set: Vec<String>,
    /// Remove a setting of the project
    #[arg(long, value_name = "KEY")]
    unset: Option<String>,
}

const SETTINGS: &[&str] = &["api_key", "organization", "base_url", "api_version", "accept_language", "credential_store"];

fn main() -> ExitCode {
    let cli = Cli::parse();
    let explicit = matches!(cli.global.format.as_deref(), Some("json" | "jsonl"));
    let format = if cli.global.format.as_deref() == Some("jsonl") { Format::Jsonl } else { Format::Json };
    let out = Output::new(format, explicit, cli.global.color, cli.global.log_level);
    match run(cli, &out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            out.failure(&failure);
            ExitCode::from(1)
        }
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, Failure> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| Failure::local("cli.runtime", format!("cannot start: {e}")))
}

fn run(cli: Cli, out: &Output) -> Result<(), Failure> {
    let global = cli.global;
    let project = global.project_name.clone().unwrap_or_else(|| "default".to_string());
    let path = Config::path(global.config.as_deref()).map_err(|e| Failure::local("cli.config", e))?;
    let mut config = Config::load(&path).map_err(|e| Failure::local("cli.config", e))?;
    match cli.command {
        Command::Login(args) => login(&args, &global, &project, &mut config, out),
        Command::Logout { all } => logout(all, &project, &mut config, out),
        Command::Auth(AuthCommand::Status) => auth_status(&global, &project, &config, out),
        Command::Auth(AuthCommand::Token) => auth_token(&global, &project, &config, out),
        Command::Config(args) => configure(&args, &project, &mut config, out),
        Command::Whoami => {
            let status = status_of(&global, &project, &config, out, "cli.no-api-key")?;
            out.value(&json!({
                "project": project,
                "key": status["key"],
                "keySource": status["source"],
                "kind": status["kind"],
                "organization": status["organization"],
                "user": status["user"],
            }));
            Ok(())
        }
        Command::Get(args) => raw("GET", args, &global, &project, &config, out),
        Command::Post(args) => raw("POST", args, &global, &project, &config, out),
        Command::Patch(args) => raw("PATCH", args, &global, &project, &config, out),
        Command::Delete(args) => raw("DELETE", args, &global, &project, &config, out),
        Command::Resources => {
            resources(out);
            Ok(())
        }
        Command::Completion { shell } => {
            clap_complete::generate(shell, &mut Cli::command(), "myle", &mut std::io::stdout());
            Ok(())
        }
        Command::Version => {
            println!("myle version {VERSION}");
            println!("Myle-API-Version {}", commands::API_VERSION);
            Ok(())
        }
        Command::Resource(command) => {
            let ctx = Context::new(&global_settings(&global), &project, &config, out)?;
            runtime()?.block_on(ctx.invoke(command.invocation()))
        }
    }
}

/// What the commands need of the global flags.
#[derive(Default)]
pub struct Settings {
    /// `--api-key`.
    pub api_key: Option<String>,
    /// `--organization`.
    pub organization: Option<String>,
    /// `--accept-language` (`MYLE_ACCEPT_LANGUAGE`).
    pub accept_language: Option<String>,
    /// `--max-retries` (`MYLE_MAX_RETRIES`).
    pub max_retries: Option<u32>,
    /// `--format <file format>`: the file to download (`pdf`).
    pub file_format: Option<String>,
}

fn global_settings(global: &Global) -> Settings {
    Settings {
        api_key: global.api_key.clone(),
        organization: global.organization.clone(),
        accept_language: global.accept_language.clone(),
        max_retries: global.max_retries,
        file_format: global.format.clone().filter(|f| !matches!(f.as_str(), "json" | "jsonl")),
    }
}

fn raw(method: &'static str, args: RawArgs, global: &Global, project: &str, config: &Config, out: &Output) -> Result<(), Failure> {
    let ctx = Context::new(&global_settings(global), project, config, out)?;
    runtime()?.block_on(ctx.invoke(Invocation::raw(method, args)))
}

fn read_secret(prompt: &str) -> Result<String, Failure> {
    let stdin = std::io::stdin();
    let line = if stdin.is_terminal() {
        rpassword::prompt_password(prompt).map_err(|e| Failure::local("cli.input", e.to_string()))?
    } else {
        read_line()?
    };
    Ok(line.trim().to_string())
}

fn read_line() -> Result<String, Failure> {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line).map_err(|e| Failure::local("cli.input", e.to_string()))?;
    Ok(line)
}

/// `--with-key`: a line of stdin, no prompt (without echo on a terminal).
fn read_key() -> Result<String, Failure> {
    let line = if std::io::stdin().is_terminal() {
        rpassword::read_password().map_err(|e| Failure::local("cli.input", e.to_string()))?
    } else {
        read_line()?
    };
    Ok(line.trim().to_string())
}

/// The kind of a credential as `GET /me` says it (`credential.kind`), else as the CLI knows it.
fn kind_of(me: &serde_json::Value, credential: Option<&Credential>) -> serde_json::Value {
    if let Some(kind) = me.pointer("/credential/kind").and_then(|k| k.as_str()) {
        return json!(kind);
    }
    match credential {
        Some(Credential::Login(_)) | Some(Credential::Bearer(_)) => json!("OAUTH_GRANT"),
        Some(Credential::Key(key, _)) if key.starts_with("myleOrganizationKey_") => json!("ORGANIZATION_KEY"),
        Some(Credential::Key(key, _)) if key.starts_with("myleAccountKey_") => json!("USER_KEY"),
        _ => json!(null),
    }
}

/// `credential.organizationIds` of `GET /me`: `None` when the API did not say (older than `credential`) or for « all ».
fn granted_organizations(me: &serde_json::Value) -> Option<Vec<String>> {
    me.pointer("/credential/organizationIds")?
        .as_array()
        .map(|ids| ids.iter().filter_map(|i| i.as_str()).map(str::to_string).collect())
}

fn who(me: &serde_json::Value) -> String {
    format!(
        "{} {} <{}>",
        me["firstName"].as_str().unwrap_or_default(),
        me["lastName"].as_str().unwrap_or_default(),
        me["email"].as_str().unwrap_or_default()
    )
}

/// The names of the organizations a login may show: the one asked for, else those the credential reaches.
type Names = std::collections::HashMap<String, String>;

fn organization_names(ctx: &Context, rt: &tokio::runtime::Runtime, flag: Option<&String>, granted: Option<&Vec<String>>) -> Names {
    let ids: Vec<&String> = match flag {
        Some(org) => vec![org],
        None => granted.into_iter().flatten().collect(),
    };
    ids.into_iter().filter_map(|id| rt.block_on(ctx.organization_name(id)).map(|name| (id.clone(), name))).collect()
}

/// `Ferme des Lilas (organization_…)`, or the id alone.
fn named(id: &str, names: &Names) -> String {
    names.get(id).map(|name| format!("{name} ({id})")).unwrap_or_else(|| id.to_string())
}

/// The project's organization after a login: `--organization`, else the only one the credential reaches, else (on a
/// terminal) the one the person picks; `None` = none.
fn choose_organization(flag: Option<String>, granted: Option<Vec<String>>, names: &Names, project: &str, out: &Output) -> Result<Option<String>, Failure> {
    if let Some(org) = flag {
        if let Some(granted) = &granted
            && !granted.contains(&org)
        {
            out.warn(&format!(
                "{org} is not among the organizations of this credential ({}): calls to it will be refused",
                granted.join(", ")
            ));
        }
        return Ok(Some(org));
    }
    let terminal = std::io::stdin().is_terminal();
    match granted {
        Some(granted) if granted.len() == 1 => Ok(granted.into_iter().next()),
        Some(granted) if granted.len() > 1 && terminal => {
            eprintln!("This credential reaches {} organizations:", granted.len());
            for (i, org) in granted.iter().enumerate() {
                eprintln!("  {}. {}", i + 1, named(org, names));
            }
            eprint!("The default organization of project {project} (a number or an id, Enter for none): ");
            let _ = std::io::stderr().flush();
            let line = read_line()?;
            let line = line.trim();
            Ok(match line.parse::<usize>() {
                Ok(n) if (1..=granted.len()).contains(&n) => Some(granted[n - 1].clone()),
                _ if line.is_empty() => None,
                _ => Some(line.to_string()),
            })
        }
        Some(granted) if granted.len() > 1 => {
            out.info(&format!(
                "This credential reaches {} organizations: {}. Pass --organization, or `myle config --set organization …`.",
                granted.len(),
                granted.iter().map(|org| named(org, names)).collect::<Vec<_>>().join(", ")
            ));
            Ok(None)
        }
        _ if terminal => {
            eprint!("Organization id (organization_…), or Enter for none: ");
            let _ = std::io::stderr().flush();
            let line = read_line()?;
            Ok(Some(line.trim().to_string()).filter(|l| !l.is_empty()))
        }
        _ => Ok(None),
    }
}

fn login(args: &LoginArgs, global: &Global, project: &str, config: &mut Config, out: &Output) -> Result<(), Failure> {
    if global.api_key.is_some() {
        return Err(Failure::local(
            "cli.login",
            "`myle login` reads the key on stdin, never as an argument (it would stay in the shell history)",
        ));
    }
    let browser = args.web || args.no_browser || (!args.with_key && !args.interactive && std::io::stdin().is_terminal());
    if browser {
        return browser_login(args, global, project, config, out);
    }
    let key = if args.interactive {
        read_secret("Enter your API key: ")?
    } else {
        if !args.with_key {
            out.warn("Reading an API key on stdin: pass --with-key (plain `myle login` off a terminal will stop reading a key in the next major version).");
        }
        read_key()?
    };
    if key.is_empty() {
        return Err(Failure::local("cli.login", "no API key was entered"));
    }
    key_login(key, global, project, config, out)
}

fn key_login(key: String, global: &Global, project: &str, config: &mut Config, out: &Output) -> Result<(), Failure> {
    // The key is checked before it is stored: GET /me with it, whatever MYLE_API_KEY says.
    let settings = global_settings(global);
    let ctx = Context::with(Some(Credential::Key(key.clone(), Source::Flag)), &settings, project, config, out);
    let rt = runtime()?;
    let me = rt.block_on(ctx.call_me())?;
    let granted = granted_organizations(&me);
    let names = organization_names(&ctx, &rt, global.organization.as_ref(), granted.as_ref());
    let organization = choose_organization(global.organization.clone(), granted, &names, project, out)?;
    let replaced = forget_login(project, config, out, &rt);
    config.set(project, "api_key", &key);
    config.set(project, "auth", "key");
    config.unset(project, "credentials");
    match &organization {
        Some(org) => config.set(project, "organization", org),
        None => {
            config.unset(project, "organization");
        }
    }
    config.save().map_err(|e| Failure::local("cli.config", e))?;
    if replaced {
        out.info(&format!("The browser login of project {project} is replaced by this key."));
    }
    out.info(&format!(
        "Done! Project {project}: {}, key {}{}. Stored in {}.",
        who(&me),
        mask(&key),
        organization.map(|o| format!(", organization {}", named(&o, &names))).unwrap_or_default(),
        config.path.display()
    ));
    if std::env::var_os("MYLE_API_KEY").is_some() {
        out.warn("MYLE_API_KEY is set: it takes precedence over the stored key.");
    }
    Ok(())
}

/// The store a new login goes to: `MYLE_CREDENTIAL_STORE`, else the project's `credential_store`, else the keyring if
/// it works here, else the file (`None` = try the keyring, fall back to the file).
fn wanted_store(project: &str, config: &Config) -> Result<Option<StoreKind>, Failure> {
    let wanted = std::env::var("MYLE_CREDENTIAL_STORE").ok().filter(|v| !v.trim().is_empty()).or_else(|| config.get(project, "credential_store"));
    match wanted {
        None => Ok(None),
        Some(w) => StoreKind::parse(&w)
            .map(Some)
            .ok_or_else(|| Failure::local("cli.config", format!("credential store {w:?}: keyring or file (MYLE_CREDENTIAL_STORE, credential_store)"))),
    }
}

/// Saves a new login's tokens where they go; answers the store.
fn save_login(tokens: &Tokens, project: &str, config: &Config, base: &str, out: &Output) -> Result<Store, Failure> {
    let dir = config.dir();
    let wanted = wanted_store(project, config)?;
    if wanted != Some(StoreKind::File) {
        let store = Store::new(StoreKind::Keyring, &dir, project, base);
        match store.save(tokens) {
            Ok(()) => return Ok(store),
            Err(e) if wanted == Some(StoreKind::Keyring) => {
                return Err(Failure::local("cli.keyring-unavailable", format!("the system keyring is not available ({e}), and MYLE_CREDENTIAL_STORE=keyring refuses the file")));
            }
            Err(e) => {
                let file = Store::new(StoreKind::File, &dir, project, base);
                out.warn(&format!(
                    "No system keyring ({e}): the login is kept in {} (mode 600, readable by your account only).",
                    file.describe()
                ));
            }
        }
    }
    let store = Store::new(StoreKind::File, &dir, project, base);
    store.save(tokens).map_err(|e| Failure::local("cli.credentials", format!("cannot save the login: {e}")))?;
    Ok(store)
}

fn browser_login(args: &LoginArgs, global: &Global, project: &str, config: &mut Config, out: &Output) -> Result<(), Failure> {
    let base = invoke::base_url(project, config);
    let http = auth::http()?;
    let rt = runtime()?;
    let endpoints = rt.block_on(auth::discover(&http, &base, out))?;
    let pkce = auth::Pkce::new()?;
    let state = auth::new_state()?;
    let mut mode = auth::choose_mode(args.no_browser);
    let mut way_back = None;
    if mode == auth::Mode::Browser {
        let listener = auth::Listener::bind()?;
        let redirect_uri = listener.redirect_uri();
        let url = auth::authorize_url(&endpoints, &redirect_uri, &state, &pkce.challenge());
        match auth::open_browser(&url) {
            Ok(()) => {
                out.info("Opening Myle in your browser to log in…");
                out.info(&format!("If it does not open, visit this address on this computer:\n\n  {url}\n"));
                out.info("Waiting for the authorization in the browser (Ctrl-C to cancel)…");
                way_back = Some((listener.wait(&state, auth::login_timeout(), out)?, redirect_uri));
            }
            Err(e) => {
                out.warn(&format!("Could not open a browser ({e})."));
                mode = auth::Mode::Manual("no browser could be opened");
            }
        }
    }
    let (code, redirect_uri) = match way_back {
        Some(found) => found,
        None => {
            let redirect_uri = auth::manual_redirect_uri(&endpoints);
            let url = auth::authorize_url(&endpoints, &redirect_uri, &state, &pkce.challenge());
            if let auth::Mode::Manual(why) = mode {
                out.debug(&format!("login without a browser here: {why}"));
            }
            out.info(&format!(
                "Open this address in a browser, on any device, and authorize Myle CLI:\n\n  {url}\n\nThen paste here the code the page shows (it expires in 5 minutes)."
            ));
            (auth::read_manual_code(&state)?, redirect_uri)
        }
    };
    let answer = rt.block_on(auth::exchange(&http, &endpoints, &code, &redirect_uri, &pkce))?;
    drop(code);
    let refresh_token = answer.refresh_token.unwrap_or_default();
    let mut tokens = Tokens {
        refresh_token,
        access_token: Some(answer.access_token),
        expires_at: credentials::now() + answer.expires_in,
        token_endpoint: endpoints.token.clone(),
        revocation_endpoint: endpoints.revocation.clone(),
        organization_ids: None,
        grant_expires_at: None,
    };
    // Who it is and which organizations were ticked, before anything is stored.
    let settings = global_settings(global);
    let ctx = Context::with(Some(Credential::Bearer(tokens.access_token.clone().unwrap_or_default())), &settings, project, config, out);
    let me = match rt.block_on(ctx.call_me()) {
        Ok(me) => me,
        Err(failure) => {
            // Nothing keeps this grant: end it rather than leave it in « Applications connectées ».
            if let Some(endpoint) = &tokens.revocation_endpoint {
                let _ = rt.block_on(auth::revoke(&http, endpoint, &tokens.refresh_token));
            }
            return Err(failure);
        }
    };
    tokens.organization_ids = granted_organizations(&me);
    tokens.grant_expires_at = me.pointer("/credential/expiresAt").and_then(|v| v.as_str()).map(str::to_string);
    let names = organization_names(&ctx, &rt, global.organization.as_ref(), tokens.organization_ids.as_ref());
    let organization = choose_organization(global.organization.clone(), tokens.organization_ids.clone(), &names, project, out)?;

    // The project's previous login (a login again), to end once the new one is saved.
    let previous = invoke::login_store(project, config).and_then(|s| s.load().ok().flatten().map(|t| (s, t)));
    let store = match save_login(&tokens, project, config, &base, out) {
        Ok(store) => store,
        Err(failure) => {
            if let Some(endpoint) = &tokens.revocation_endpoint {
                let _ = rt.block_on(auth::revoke(&http, endpoint, &tokens.refresh_token));
            }
            return Err(failure);
        }
    };
    let had_key = config.get(project, "api_key").is_some();
    config.unset(project, "api_key");
    config.set(project, "auth", "oauth");
    config.set(project, "credentials", store.kind.name());
    match &organization {
        Some(org) => config.set(project, "organization", org),
        None => {
            config.unset(project, "organization");
        }
    }
    config.save().map_err(|e| Failure::local("cli.config", e))?;
    if let Some((old_store, old)) = previous
        && old.refresh_token != tokens.refresh_token
    {
        if let Some(endpoint) = &old.revocation_endpoint
            && let Err(e) = rt.block_on(auth::revoke(&http, endpoint, &old.refresh_token))
        {
            out.debug(&format!("the previous login could not be revoked ({e})"));
        }
        if old_store.kind != store.kind {
            let _ = old_store.wipe();
        }
    }
    if had_key {
        out.info(&format!("The API key of project {project} is replaced by this login (the key itself still works until revoked in Myle)."));
    }
    out.info(&format!(
        "Done! Project {project}: {}, logged in with the browser (Myle CLI){}. Kept in {}.",
        who(&me),
        organization.map(|o| format!(", organization {}", named(&o, &names))).unwrap_or_default(),
        store.describe()
    ));
    if std::env::var_os("MYLE_API_KEY").is_some() {
        out.warn("MYLE_API_KEY is set: it takes precedence over this login.");
    }
    Ok(())
}

/// Ends a project's browser login, if it has one: revoked in Myle (best effort), forgotten here in any case. `true`
/// if there was one.
fn forget_login(project: &str, config: &Config, out: &Output, rt: &tokio::runtime::Runtime) -> bool {
    let Some(store) = invoke::login_store(project, config) else { return false };
    match sign_out(&store, rt) {
        Ok(()) => {}
        Err(e) => out.warn(&format!("The previous login of project {project} could not be revoked in Myle ({e}): revoke « Myle CLI » in Myle, « Applications connectées ».")),
    }
    true
}

/// Revokes a login (its refresh token: the whole connection) under the project's lock, then wipes it, even when the
/// revocation failed. `Err`: why Myle did not revoke it.
fn sign_out(store: &Store, rt: &tokio::runtime::Runtime) -> Result<(), String> {
    let lock = credentials::lock_project(&store.dir, &store.project);
    let revoked = match store.load() {
        Ok(Some(tokens)) => match &tokens.revocation_endpoint {
            Some(endpoint) => auth::http().map_err(|f| format!("{f:?}")).and_then(|http| rt.block_on(auth::revoke(&http, endpoint, &tokens.refresh_token))),
            None => Err("the server has no revocation endpoint".to_string()),
        },
        Ok(None) => Ok(()),
        Err(e) => Err(format!("cannot read it from {}: {e}", store.describe())),
    };
    let wiped = store.wipe();
    drop(lock);
    match (revoked, wiped) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(e), _) => Err(e),
        (Ok(()), Err(e)) => Err(format!("revoked, but not erased from {}: {e}", store.describe())),
    }
}

fn logout(all: bool, project: &str, config: &mut Config, out: &Output) -> Result<(), Failure> {
    let projects: Vec<String> = if all {
        config.projects()
    } else {
        config.projects().into_iter().filter(|p| p == project).collect()
    };
    if projects.is_empty() {
        out.info(&format!("Not logged in: nothing stored for {}.", if all { "any project".to_string() } else { format!("project {project}") }));
        return Ok(());
    }
    let rt = runtime()?;
    let mut notes = Vec::new();
    for p in &projects {
        match invoke::login_store(p, config) {
            Some(store) => match sign_out(&store, &rt) {
                Ok(()) => notes.push(Ok(format!("Done! Logged out of project {p}: the login is revoked in Myle."))),
                Err(e) => notes.push(Err(format!(
                    "Logged out of project {p} on this computer, but revoking the login in Myle failed ({e}): revoke « Myle CLI » in Myle, « Applications connectées »."
                ))),
            },
            None if config.get(p, "api_key").is_some() => notes.push(Ok(format!(
                "Done! Forgot the key of project {p}. The key itself still works until revoked in Myle (« Mes clés d'API », or the organization's « Clés d'API »)."
            ))),
            None => notes.push(Ok(format!("Done! Forgot project {p}."))),
        }
        config.remove_project(p);
    }
    config.save().map_err(|e| Failure::local("cli.config", e))?;
    for note in notes {
        match note {
            Ok(text) => out.info(&text),
            Err(text) => out.warn(&text),
        }
    }
    Ok(())
}

/// What `auth status` and `whoami` print: the credential that wins, checked with `GET /me`. No credential: the error
/// `missing` (`whoami` keeps its `cli.no-api-key`).
fn status_of(global: &Global, project: &str, config: &Config, out: &Output, missing: &str) -> Result<serde_json::Value, Failure> {
    let ctx = Context::new(&global_settings(global), project, config, out)?;
    let Some(credential) = &ctx.credential else {
        return Err(Failure::local(
            missing,
            format!("Not logged in for project {project}: run `myle login` (or pass --api-key, set MYLE_API_KEY)"),
        ));
    };
    let me = runtime()?.block_on(ctx.call_me())?;
    let login = match credential {
        Credential::Login(session) => Some(session.tokens()),
        _ => None,
    };
    let organization_ids = granted_organizations(&me).or_else(|| login.as_ref().and_then(|t| t.organization_ids.clone()));
    let expires_at = me
        .pointer("/credential/expiresAt")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| login.as_ref().and_then(|t| t.grant_expires_at.clone()));
    let mut user = me.clone();
    if let Some(object) = user.as_object_mut() {
        object.remove("credential");
    }
    Ok(json!({
        "project": project,
        "kind": kind_of(&me, Some(credential)),
        "source": credential.source().map(Source::name),
        "key": match credential {
            Credential::Key(key, _) => json!(mask(key)),
            _ => json!(null),
        },
        "user": user,
        "organizationIds": organization_ids,
        "organization": ctx.organization,
        "expiresAt": expires_at,
        "apiBase": invoke::base_url(project, config),
    }))
}

fn auth_status(global: &Global, project: &str, config: &Config, out: &Output) -> Result<(), Failure> {
    let status = status_of(global, project, config, out, "cli.not-logged-in")?;
    if out.format_explicit {
        out.value(&status);
        return Ok(());
    }
    // For a person: the names next to the ids (the JSON keeps the ids alone).
    let ctx = Context::new(&global_settings(global), project, config, out)?;
    let mut shown: Vec<String> = status["organizationIds"].as_array().into_iter().flatten().filter_map(|i| i.as_str()).map(str::to_string).collect();
    if let Some(default) = status["organization"].as_str()
        && !shown.iter().any(|id| id == default)
    {
        shown.push(default.to_string());
    }
    let names = organization_names(&ctx, &runtime()?, None, Some(&shown));
    let text = |k: &str| status[k].as_str().unwrap_or_default().to_string();
    let kind = match status["kind"].as_str() {
        Some("OAUTH_GRANT") => "a browser login (Myle CLI)",
        Some("USER_KEY") => "a user API key",
        Some("ORGANIZATION_KEY") => "an organization API key",
        Some("SESSION") => "a session",
        _ => "an API key",
    };
    let source = match status["source"].as_str() {
        Some("flag") => "--api-key".to_string(),
        Some("env") => "MYLE_API_KEY".to_string(),
        Some("config") => config.path.display().to_string(),
        Some("keyring") => "the system keyring".to_string(),
        Some("file") => Store::file_path(&config.dir()).display().to_string(),
        _ => "-".to_string(),
    };
    let organizations = match status["organizationIds"].as_array() {
        Some(ids) if !ids.is_empty() => ids.iter().filter_map(|i| i.as_str()).map(|id| named(id, &names)).collect::<Vec<_>>().join("\n               "),
        Some(_) => "none".to_string(),
        None => "every organization of the user".to_string(),
    };
    let mut lines = vec![
        format!("Project        {project}"),
        format!("Credential     {kind}{}", status["key"].as_str().map(|k| format!(", {k}")).unwrap_or_default()),
        format!("From           {source}"),
        format!("User           {}", who(&status["user"])),
        format!("Organizations  {organizations}"),
        format!("Default        {}", status["organization"].as_str().map(|id| named(id, &names)).unwrap_or_else(|| "none".to_string())),
    ];
    match (status["expiresAt"].as_str(), status["kind"].as_str()) {
        (Some(at), Some("OAUTH_GRANT")) => lines.push(format!("Ends           {at} if unused (each use renews it)")),
        (Some(at), _) => lines.push(format!("Expires        {at}")),
        (None, _) => {}
    }
    lines.push(format!("API            {}", text("apiBase")));
    out.text(&(lines.join("\n") + "\n"));
    Ok(())
}

fn auth_token(global: &Global, project: &str, config: &Config, out: &Output) -> Result<(), Failure> {
    let ctx = Context::new(&global_settings(global), project, config, out)?;
    let session: std::sync::Arc<Session> = match ctx.credential {
        Some(Credential::Login(session)) => session,
        Some(Credential::Key(_, source)) => {
            let from = match source {
                Source::Flag => "--api-key".to_string(),
                Source::Env => "MYLE_API_KEY".to_string(),
                _ => format!("project {project}"),
            };
            return Err(Failure::local(
                "cli.auth-token-unavailable",
                format!("The credential in use is an API key ({from}): `myle auth token` gives the token of a browser login (`myle login`) only"),
            ));
        }
        _ => return Err(Failure::local("cli.not-logged-in", format!("Not logged in for project {project}: run `myle login`"))),
    };
    let (token, expires_at) = runtime()?.block_on(session.access_token(300))?;
    if out.format_explicit {
        out.value(&json!({ "accessToken": token, "expiresAt": credentials::rfc3339(expires_at) }));
    } else {
        out.text(&format!("{token}\n"));
    }
    Ok(())
}

fn configure(args: &ConfigArgs, project: &str, config: &mut Config, out: &Output) -> Result<(), Failure> {
    let check = |key: &str| {
        if SETTINGS.contains(&key) {
            Ok(())
        } else {
            Err(Failure::local("cli.config", format!("unknown setting {key:?} (one of {})", SETTINGS.join(", "))))
        }
    };
    if let [key, value] = args.set.as_slice() {
        check(key)?;
        if key == "api_key" {
            return Err(Failure::local("cli.config", "set the key with `myle login --with-key` or `--interactive` (never as an argument)"));
        }
        if key == "credential_store" && StoreKind::parse(value).is_none() {
            return Err(Failure::local("cli.config", "credential_store is keyring or file"));
        }
        config.set(project, key, value);
        config.save().map_err(|e| Failure::local("cli.config", e))?;
        out.info(&format!("Done! {key} of project {project} set."));
    }
    if let Some(key) = &args.unset {
        check(key)?;
        config.unset(project, key);
        config.save().map_err(|e| Failure::local("cli.config", e))?;
        out.info(&format!("Done! {key} of project {project} removed."));
    }
    if args.list {
        print!("{}", config.listing());
        if config.is_empty() {
            out.info(&format!("{}: nothing stored yet (myle login).", config.path.display()));
        }
    }
    Ok(())
}

fn resources(out: &Output) {
    let command = |op: &invoke::Op| if op.resource == "me" { "me".to_string() } else { format!("{} {}", op.resource, op.verb) };
    let width = commands::OPS.iter().map(|op| command(op).len()).max().unwrap_or(0);
    let mut text = String::from("Resource commands (myle <resource> <verb> --help):\n");
    let mut last = "";
    for op in commands::OPS {
        if op.resource != last && !last.is_empty() {
            text.push('\n');
        }
        last = op.resource;
        text.push_str(&format!("  {:width$}  {}\n", command(op), op.summary));
    }
    out.text(&text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_are_well_formed() {
        Cli::command().debug_assert();
    }
}
