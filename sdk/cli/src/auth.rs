// Copied by sdk/generator from sdk/generator/templates/cli/src/auth.rs: edit the template.

//! `myle login` by the browser: the authorization code flow with PKCE S256 of Myle's OAuth server
//! (`api/app/auths/oauth/`), public client `myle-cli`, scope `api` (what a user API key may do on the new API). Design:
//! `docs/superpowers/specs/2026-11-27-myle-cli-oauth-login-design.md`. PKCE and the loopback listener follow Myle
//! Desktop's (`client-core/src/pkce.rs`, `desktop/core/src/loopback.rs`), copied rather than shared: this crate is
//! published, they are not.
//!
//! - Where: `GET <API>/.well-known/oauth-authorization-server` (RFC 8414). Its `issuer` must be the API itself; the
//!   token and revocation endpoints, which receive the code, the verifier and the tokens, must be on the API's very
//!   origin (scheme, host, port); the consent page (`authorization_endpoint`, which only gets the challenge) on the
//!   API's host or a sibling of it (`app.myleapp.fr` for `api.myleapp.fr`: same parent domain). All https, plain
//!   http only to this machine (127.0.0.1, ::1, localhost: a dev API, the tests). A server whose `scopes_supported`
//!   lacks `api` does not offer it yet: `myle login --with-key`.
//! - The way back: a one-shot listener on `127.0.0.1:<port the system picks>/callback` (RFC 8252 §7.3), which takes
//!   only the request carrying our `state` (any other is answered and ignored) and closes after it; or, with no
//!   browser here (`--no-browser`, SSH, no display), `<web origin>/oauth/cli`, the page that shows `<code>#<state>`
//!   to paste in the terminal.
//! - The exchange sends the very `redirect_uri` of the request, the verifier, and the machine's name
//!   (`Myle-Device-Name`, how « Applications connectées » names this `myle`).
//!
//! Never printed or logged: the code, the verifier, the tokens. The authorization URL may be (it holds the challenge
//! and the state, nothing that opens anything).

use std::io::{BufRead, IsTerminal, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::invoke::Failure;
use crate::output::Output;

/// The OAuth client of the CLI (`api/conf/db/migration/V730__myle_cli_oauth_client.sql`).
pub const CLIENT_ID: &str = "myle-cli";
/// The scope it asks for.
pub const SCOPE: &str = "api";
const MAX_REQUEST: usize = 16 * 1024;
/// How long one connection to the listener may take to send its request.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the consent may take (`MYLE_LOGIN_TIMEOUT`, in seconds, changes it).
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// The HTTP client of the OAuth calls: no redirect followed (a code or a token never goes anywhere it was not sent),
/// 30 s at most.
pub fn http() -> Result<reqwest::Client, Failure> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .user_agent(format!("myle-cli/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| Failure::local("cli.runtime", format!("cannot start the HTTP client: {e}")))
}

/// The server's endpoints, checked.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub authorization: url::Url,
    pub token: String,
    pub revocation: Option<String>,
}

/// https, or http to this machine.
fn secure(url: &url::Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => loopback(url),
        _ => false,
    }
}

fn loopback(url: &url::Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(h)) => h.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

fn same_origin(a: &url::Url, b: &url::Url) -> bool {
    a.scheme() == b.scheme() && a.host() == b.host() && a.port_or_known_default() == b.port_or_known_default()
}

/// The domain a host's siblings share: `myleapp.fr` for `api.myleapp.fr`; a host of two labels is its own.
fn parent(host: &str) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    match host.split_once('.') {
        Some((_, rest)) if rest.contains('.') => rest.to_string(),
        _ => host,
    }
}

/// The checks of the metadata against the API it came from (see the module's documentation).
pub fn check_metadata(api_base: &str, meta: &Value) -> Result<Endpoints, String> {
    let api = url::Url::parse(api_base).map_err(|_| format!("the API address {api_base} is unreadable"))?;
    if !secure(&api) {
        return Err(format!("the API address {api_base} is not https (plain http only to this machine)"));
    }
    let text = |k: &str| meta.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
    let parse = |k: &str| -> Result<url::Url, String> {
        let raw = text(k).ok_or(format!("the server's OAuth metadata have no {k}"))?;
        let url = url::Url::parse(raw).map_err(|_| format!("the server's {k} is unreadable"))?;
        if !secure(&url) || !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
            return Err(format!("the server's {k} {raw} is not a plain https address"));
        }
        Ok(url)
    };
    let issuer = parse("issuer")?;
    if !same_origin(&issuer, &api) || issuer.path().trim_end_matches('/') != api.path().trim_end_matches('/') {
        return Err(format!("the OAuth metadata name another server ({issuer}) than the API ({api_base})"));
    }
    let token = parse("token_endpoint")?;
    if !same_origin(&token, &api) {
        return Err(format!("the token endpoint {token} is not on the API's origin"));
    }
    let revocation = match text("revocation_endpoint") {
        Some(_) => {
            let r = parse("revocation_endpoint")?;
            if !same_origin(&r, &api) {
                return Err(format!("the revocation endpoint {r} is not on the API's origin"));
            }
            Some(r.to_string())
        }
        None => None,
    };
    let authorization = parse("authorization_endpoint")?;
    let host = |u: &url::Url| u.host_str().unwrap_or_default().to_ascii_lowercase();
    let sibling = if loopback(&api) {
        loopback(&authorization)
    } else {
        let (h, p) = (host(&authorization), parent(&host(&api)));
        authorization.scheme() == "https" && (h == p || h.ends_with(&format!(".{p}")))
    };
    if !sibling {
        return Err(format!("the consent page {authorization} is not on the API's domain"));
    }
    Ok(Endpoints { authorization, token: token.to_string(), revocation })
}

/// Whether the server offers the `api` scope; `Ok(false)` for a server without it (an older API).
pub fn offers_api_scope(meta: &Value) -> bool {
    meta.get("scopes_supported").and_then(Value::as_array).is_some_and(|s| s.iter().any(|v| v == SCOPE))
}

fn unavailable() -> Failure {
    Failure::local(
        "cli.login-unavailable",
        "Browser login is not available on this Myle server yet: use `myle login --with-key` (an API key on stdin)",
    )
}

/// The checked endpoints of the API's OAuth server.
pub async fn discover(http: &reqwest::Client, api_base: &str, out: &Output) -> Result<Endpoints, Failure> {
    let url = format!("{}/.well-known/oauth-authorization-server", api_base.trim_end_matches('/'));
    out.debug(&format!("GET {url}"));
    let answer = http.get(&url).send().await.map_err(|e| Failure::local("cli.connection-failed", format!("cannot reach {url}: {e}")))?;
    out.debug(&format!("← {}", answer.status().as_u16()));
    if answer.status().as_u16() == 404 {
        return Err(unavailable());
    }
    if !answer.status().is_success() {
        return Err(Failure::local("cli.login-failed", format!("{url} answered HTTP {}", answer.status().as_u16())));
    }
    let bytes = answer.bytes().await.map_err(|e| Failure::local("cli.connection-failed", format!("{url}: {e}")))?;
    let meta: Value = serde_json::from_slice(&bytes).map_err(|_| Failure::local("cli.login-failed", format!("{url}: unreadable metadata")))?;
    if !offers_api_scope(&meta) {
        return Err(unavailable());
    }
    check_metadata(api_base, &meta).map_err(|e| Failure::local("cli.login-refused-server", e))
}

/// `n` random octets, base64url.
fn random(n: usize) -> Result<String, Failure> {
    let mut octets = vec![0u8; n];
    getrandom::fill(&mut octets).map_err(|e| Failure::local("cli.runtime", format!("no randomness: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(octets))
}

/// A PKCE verifier (32 random octets, 43 characters) and its S256 challenge. Not `Debug`.
pub struct Pkce {
    verifier: String,
}

impl Pkce {
    pub fn new() -> Result<Self, Failure> {
        Ok(Self { verifier: random(32)? })
    }

    pub fn challenge(&self) -> String {
        challenge_of(&self.verifier)
    }
}

/// BASE64URL(SHA256(verifier)), no padding (RFC 7636 §4.2).
pub fn challenge_of(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// The consent page's address for one login.
pub fn authorize_url(endpoints: &Endpoints, redirect_uri: &str, state: &str, challenge: &str) -> String {
    let mut url = endpoints.authorization.clone();
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("scope", SCOPE)
        .append_pair("state", state)
        .append_pair("code_challenge", challenge)
        .append_pair("code_challenge_method", "S256");
    url.to_string()
}

/// The page that shows the code to paste: `/oauth/cli` on the consent page's origin (`https://app.myleapp.fr`).
pub fn manual_redirect_uri(endpoints: &Endpoints) -> String {
    let mut url = endpoints.authorization.clone();
    url.set_path("/oauth/cli");
    url.set_query(None);
    url.to_string()
}

/// How the person comes back from the consent page.
#[derive(Debug, PartialEq, Eq)]
pub enum Mode {
    Browser,
    /// The code pasted in the terminal, and why.
    Manual(&'static str),
}

/// The browser on this machine, unless `--no-browser`, an SSH session, or (Linux and the BSDs) no display and no
/// `BROWSER`. macOS and Windows are taken to have one.
pub fn choose_mode(no_browser: bool) -> Mode {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    if no_browser {
        return Mode::Manual("--no-browser");
    }
    if set("SSH_CONNECTION") || set("SSH_TTY") {
        return Mode::Manual("an SSH session");
    }
    if cfg!(all(unix, not(target_os = "macos"))) && !set("DISPLAY") && !set("WAYLAND_DISPLAY") && !set("BROWSER") {
        return Mode::Manual("no display");
    }
    Mode::Browser
}

/// The commands that may open `url`, in order: each a program and its arguments, the URL one argument of its own,
/// never through a shell (`sh -c`, `cmd /c`) that would read its `&`.
pub fn browser_commands(url: &str) -> Vec<(String, Vec<String>)> {
    let mut commands = Vec::new();
    // `BROWSER`: a list of commands (`:`-separated, `;` on Windows), `%s` standing for the URL, else the URL last.
    if let Some(browser) = std::env::var("BROWSER").ok().filter(|b| !b.trim().is_empty()) {
        for command in browser.split(if cfg!(windows) { ';' } else { ':' }) {
            let mut words = command.split_whitespace().map(str::to_string);
            let Some(program) = words.next() else { continue };
            let mut args: Vec<String> = words.collect();
            if args.iter().any(|a| a.contains("%s")) {
                args = args.into_iter().map(|a| a.replace("%s", url)).collect();
            } else {
                args.push(url.to_string());
            }
            commands.push((program, args));
        }
        return commands;
    }
    if cfg!(target_os = "macos") {
        commands.push(("/usr/bin/open".into(), vec![url.into()]));
    } else if cfg!(windows) {
        // The URL handler of the system (Go's browser package does the same), no cmd.exe.
        commands.push(("rundll32.exe".into(), vec!["url.dll,FileProtocolHandler".into(), url.into()]));
    } else {
        commands.push(("xdg-open".into(), vec![url.into()]));
        commands.push(("wslview".into(), vec![url.into()]));
    }
    commands
}

/// Opens `url` with the first command that works: started and, if it ends within 3 s, successful.
pub fn open_browser(url: &str) -> Result<(), String> {
    let mut why = String::from("no command to open it");
    for (program, args) in browser_commands(url) {
        let child = std::process::Command::new(&program)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                why = format!("{program}: {e}");
                continue;
            }
        };
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => {
                    why = format!("{program} ended with {status}");
                    break;
                }
                Ok(None) if started.elapsed() >= Duration::from_secs(3) => return Ok(()),
                Ok(None) => std::thread::sleep(Duration::from_millis(25)),
                Err(e) => {
                    why = format!("{program}: {e}");
                    break;
                }
            }
        }
    }
    Err(why)
}

/// The consent's deadline.
pub fn login_timeout() -> Duration {
    std::env::var("MYLE_LOGIN_TIMEOUT").ok().and_then(|s| s.trim().parse::<u64>().ok()).map_or(LOGIN_TIMEOUT, Duration::from_secs)
}

/// The loopback listener of one login.
pub struct Listener {
    listener: TcpListener,
    port: u16,
}

impl Listener {
    /// On 127.0.0.1 only, on a port the system picks.
    pub fn bind() -> Result<Self, Failure> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .map_err(|e| Failure::local("cli.login-failed", format!("cannot listen on 127.0.0.1: {e}")))?;
        let port = listener.local_addr().map_err(|e| Failure::local("cli.login-failed", e.to_string()))?.port();
        listener.set_nonblocking(true).map_err(|e| Failure::local("cli.login-failed", e.to_string()))?;
        Ok(Self { listener, port })
    }

    /// `http://127.0.0.1:<port>/callback`, sent as is in the request and again at the exchange.
    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.port)
    }

    /// Serves requests until one reaches `/callback` with `state`; returns its code. A request with another state (not
    /// our authorization, maybe a page probing the port), another path or another `Host` is answered and the listener
    /// keeps waiting; the first right one ends it (the listener closes with `self`).
    pub fn wait(self, state: &str, timeout: Duration, out: &Output) -> Result<String, Failure> {
        let deadline = Instant::now() + timeout;
        let host = format!("127.0.0.1:{}", self.port);
        loop {
            if Instant::now() >= deadline {
                return Err(Failure::local(
                    "cli.login-timeout",
                    format!("No answer from the browser within {} minutes: run `myle login` again", timeout.as_secs().div_ceil(60)),
                ));
            }
            let (mut stream, peer) = match self.listener.accept() {
                Ok(c) => c,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                    continue;
                }
                Err(e) => return Err(Failure::local("cli.login-failed", format!("the listener failed: {e}"))),
            };
            if !peer.ip().is_loopback() {
                continue;
            }
            let Some(request) = read_request(&mut stream) else {
                let _ = respond(&mut stream, 400, Theme::System, "Requête illisible", "Relancez « myle login » dans le terminal.");
                continue;
            };
            if request.host.as_deref().is_some_and(|h| !h.eq_ignore_ascii_case(&host)) {
                let _ = respond(&mut stream, 400, Theme::System, "Adresse inattendue", "Cette adresse ne sert qu'au retour de connexion.");
                continue;
            }
            if request.path != "/callback" {
                let _ = respond(&mut stream, 404, Theme::System, "Introuvable", "Cette adresse ne sert qu'au retour de connexion.");
                continue;
            }
            let theme = Theme::of(&request.query);
            match check_callback(&request.query, state) {
                Err(Callback::StateMismatch) => {
                    out.debug("a callback with another state was refused");
                    let _ = respond(&mut stream, 400, theme, "Connexion refusée", "Cette réponse ne vient pas de votre « myle login ».");
                    continue;
                }
                Err(Callback::Failed(failure)) => {
                    let _ = respond(&mut stream, 400, theme, "Connexion refusée", "Rien n'a été autorisé. Vous pouvez fermer cet onglet.");
                    return Err(failure);
                }
                Ok(code) => {
                    let _ = respond(
                        &mut stream,
                        200,
                        theme,
                        "Vous êtes connecté",
                        "Vous pouvez fermer cet onglet et revenir au terminal.",
                    );
                    return Ok(code);
                }
            }
        }
    }
}

struct Request {
    path: String,
    query: String,
    host: Option<String>,
}

/// The first line and the `Host` of a request: bounded to 16 KiB and 5 s.
fn read_request(stream: &mut TcpStream) -> Option<Request> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(READ_TIMEOUT)).ok()?;
    let started = Instant::now();
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        if buf.len() > MAX_REQUEST || started.elapsed() > READ_TIMEOUT {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let text = std::str::from_utf8(&buf).ok()?;
    let mut lines = text.lines();
    let mut first = lines.next()?.split(' ');
    let target = match (first.next(), first.next()) {
        (Some("GET"), Some(target)) => target,
        _ => return None,
    };
    let host = lines.find_map(|l| l.split_once(':').filter(|(n, _)| n.trim().eq_ignore_ascii_case("host")).map(|(_, v)| v.trim().to_string()));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Some(Request { path: path.to_string(), query: query.to_string(), host })
}

/// The look of the page on the way back: Myle's own setting, which the consent page adds to the redirect
/// (`color_scheme=dark|light`) since only it can read it; else (an older Myle) the system's.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    fn of(query: &str) -> Self {
        match url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == "color_scheme").as_ref().map(|(_, v)| v.as_ref()) {
            Some("dark") => Theme::Dark,
            Some("light") => Theme::Light,
            _ => Theme::System,
        }
    }

    fn css(self) -> String {
        const LIGHT: &str = "--bg:#f5f5f4;--card:#fff;--fg:#1c1917;--muted:#57534e;--line:#e7e5e4";
        const DARK: &str = "--bg:#1c1917;--card:#292524;--fg:#fafaf9;--muted:#a8a29e;--line:#44403c";
        match self {
            Theme::Light => format!(":root{{color-scheme:light;{LIGHT}}}"),
            Theme::Dark => format!(":root{{color-scheme:dark;{DARK}}}"),
            Theme::System => {
                format!(":root{{color-scheme:light dark;{LIGHT}}}\n@media (prefers-color-scheme:dark){{:root{{{DARK}}}}}")
            }
        }
    }
}

enum Callback {
    StateMismatch,
    Failed(Failure),
}

/// The state first (a redirect that is not ours says nothing we should believe), then an RFC 6749 §4.1.2.1 `error`,
/// then the code.
fn check_callback(query: &str, state: &str) -> Result<String, Callback> {
    let mut params = std::collections::HashMap::new();
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        params.entry(k.into_owned()).or_insert_with(|| v.into_owned());
    }
    if params.get("state").map(String::as_str) != Some(state) {
        return Err(Callback::StateMismatch);
    }
    if let Some(error) = params.get("error") {
        return Err(Callback::Failed(consent_error(error, params.get("error_description").map(String::as_str))));
    }
    params.remove("code").filter(|c| !c.is_empty()).ok_or_else(|| Callback::Failed(Failure::local("cli.login-failed", "the browser came back without a code")))
}

fn consent_error(error: &str, description: Option<&str>) -> Failure {
    if error == "access_denied" {
        return Failure::local("cli.login-cancelled", "The login was cancelled on the consent page: nothing was authorized");
    }
    // Only the RFC's token characters are repeated: what the browser sent is not ours to print.
    let clean = |s: &str| s.chars().filter(|c| c.is_ascii_graphic() || *c == ' ').take(200).collect::<String>();
    let description = description.map(|d| format!(": {}", clean(d))).unwrap_or_default();
    Failure::local("cli.login-failed", format!("the consent page answered {}{description}", clean(error)))
}

/// Answers with the page the browser shows on the way back: Myle Desktop's (`desktop/core/src/loopback.rs`), the
/// Pousse logo, a title and a sentence, light and dark, in French like the consent page. No script, nothing fetched,
/// never the code.
fn respond(stream: &mut TcpStream, status: u16, theme: Theme, title: &str, message: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        404 => "Not Found",
        _ => "Bad Request",
    };
    let body = page(status == 200, theme, title, message);
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; \
         form-action 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()
}

fn page(ok: bool, theme: Theme, title: &str, message: &str) -> String {
    let badge = if ok {
        r##"<circle cx="12" cy="12" r="11" fill="#4d7c0f"/><path d="M7 12.5l3.2 3.2L17 9" stroke="#fff" stroke-width="2.4" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"##
    } else {
        r##"<circle cx="12" cy="12" r="11" fill="#b91c1c"/><path d="M8.5 8.5l7 7M15.5 8.5l-7 7" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>"##
    };
    let theme = theme.css();
    let title = escape(title);
    let message = escape(message);
    format!(
        r##"<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="referrer" content="no-referrer"><link rel="icon" href="data:,"><title>{title} · Myle CLI</title><style>
{theme}
*{{box-sizing:border-box}}body{{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--bg);color:var(--fg);font:16px/1.5 Inter,system-ui,-apple-system,"Segoe UI",sans-serif;padding:16px}}
main{{background:var(--card);border:1px solid var(--line);border-radius:20px;padding:40px 36px;max-width:420px;width:100%;text-align:center;box-shadow:0 10px 30px rgba(0,0,0,.06)}}
.logo{{position:relative;width:72px;height:72px;margin:0 auto 20px}}.logo>svg:first-child{{width:72px;height:72px;display:block}}
.badge{{position:absolute;right:-6px;bottom:-6px;width:28px;height:28px;border-radius:50%;background:var(--card);padding:2px}}
h1{{font-size:22px;margin:0 0 8px;font-weight:700}}p{{margin:0;color:var(--muted)}}
</style></head><body><main>
<div class="logo"><svg viewBox="0 0 64 64" aria-hidden="true"><rect x="2" y="2" width="60" height="60" rx="14" fill="#365314"/><g transform="translate(9.6 9.6) scale(0.7)"><path d="M32 58V30" stroke="#fff" stroke-width="6" stroke-linecap="round" fill="none"/><path d="M32 41C32 31 25 24 14 24C14 34 21 41 32 41Z" fill="#fff"/><path d="M32 32C32 19 41 10 54 10C54 23 45 32 32 32Z" fill="#a3e635"/></g></svg><svg class="badge" viewBox="0 0 24 24" aria-hidden="true">{badge}</svg></div>
<h1>{title}</h1><p>{message}</p>
</main></body></html>"##
    )
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Without a browser here: the code the web page shows, pasted as `<code>#<state>` (without echo on a terminal).
pub fn read_manual_code(state: &str) -> Result<String, Failure> {
    let stdin = std::io::stdin();
    let line = if stdin.is_terminal() {
        rpassword::prompt_password("Paste the code shown by Myle: ").map_err(|e| Failure::local("cli.input", e.to_string()))?
    } else {
        let mut line = String::new();
        stdin.lock().read_line(&mut line).map_err(|e| Failure::local("cli.input", e.to_string()))?;
        line
    };
    let line = line.trim();
    if line.is_empty() {
        return Err(Failure::local("cli.login-cancelled", "No code was pasted: nothing was authorized"));
    }
    let Some((code, pasted_state)) = line.rsplit_once('#').filter(|(c, s)| !c.is_empty() && !s.is_empty()) else {
        return Err(Failure::local("cli.login-invalid-code", "This is not a code of Myle's page (expected <code>#<state>): run `myle login` again"));
    };
    if pasted_state != state {
        return Err(Failure::local(
            "cli.login-state-mismatch",
            "This code belongs to another `myle login` (its state differs): paste the code of this one, or run `myle login` again",
        ));
    }
    Ok(code.to_string())
}

/// A token answer (RFC 6749 §5.1).
pub struct TokenAnswer {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: Option<String>,
}

/// Why a token call failed.
#[derive(Debug)]
pub enum TokenError {
    /// RFC 6749 §5.2: the server refused (`invalid_grant`…).
    Refused { error: String, description: String },
    /// No answer about the grant: the network, a 408, a 429, a 5xx. Nothing was spent.
    Unavailable(String),
}

impl std::fmt::Display for TokenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenError::Refused { error, description } => write!(f, "{error}: {description}"),
            TokenError::Unavailable(why) => f.write_str(why),
        }
    }
}

/// How a token call ended, for the debug log: the status or the error code, never a token.
pub fn outcome(answer: &Result<TokenAnswer, TokenError>) -> String {
    match answer {
        Ok(_) => "200".into(),
        Err(TokenError::Refused { error, .. }) => format!("refused ({error})"),
        Err(TokenError::Unavailable(why)) => why.clone(),
    }
}

/// The headers that name this client and this machine to Myle.
fn client_headers(request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    let mut request = request.header("Myle-Client", format!("cli/{}", env!("CARGO_PKG_VERSION")));
    let platform = match std::env::consts::OS {
        "macos" => Some("macos"),
        "windows" => Some("windows"),
        "linux" => Some("linux"),
        _ => None,
    };
    if let Some(platform) = platform {
        request = request.header("X-MyleApp-Platform", platform);
    }
    request
}

/// The machine's name, as « Applications connectées » shows it (the API trims and bounds it again).
pub fn device_name() -> Option<String> {
    let name = hostname::get().ok()?.to_string_lossy().chars().filter(|c| !c.is_control()).take(80).collect::<String>();
    Some(name.trim().to_string()).filter(|n| !n.is_empty())
}

/// `POST <token endpoint>`, form-encoded.
pub async fn token_request(http: &reqwest::Client, endpoint: &str, form: &[(&str, &str)]) -> Result<TokenAnswer, TokenError> {
    token_call(http, endpoint, form, None).await
}

async fn token_call(http: &reqwest::Client, endpoint: &str, form: &[(&str, &str)], device: Option<&str>) -> Result<TokenAnswer, TokenError> {
    let body = url::form_urlencoded::Serializer::new(String::new()).extend_pairs(form).finish();
    let mut request = client_headers(http.post(endpoint)).header("Content-Type", "application/x-www-form-urlencoded").body(body);
    if let Some(name) = device.and_then(|n| reqwest::header::HeaderValue::from_bytes(n.as_bytes()).ok()) {
        request = request.header("Myle-Device-Name", name);
    }
    let answer = request.send().await.map_err(|e| TokenError::Unavailable(format!("no answer: {}", without_url(&e))))?;
    let status = answer.status().as_u16();
    let bytes = answer.bytes().await.map_err(|e| TokenError::Unavailable(format!("no answer: {}", without_url(&e))))?;
    if status == 200 {
        let v: Value = serde_json::from_slice(&bytes).map_err(|_| TokenError::Unavailable("an unreadable token answer".into()))?;
        let access_token = v.get("access_token").and_then(Value::as_str).filter(|s| !s.is_empty());
        return match access_token {
            Some(access) => Ok(TokenAnswer {
                access_token: access.to_string(),
                expires_in: v.get("expires_in").and_then(Value::as_u64).unwrap_or(1800),
                refresh_token: v.get("refresh_token").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string),
            }),
            None => Err(TokenError::Unavailable("a token answer without access_token".into())),
        };
    }
    if status >= 500 || status == 408 || status == 429 {
        return Err(TokenError::Unavailable(format!("HTTP {status}")));
    }
    let v: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    match v.get("error").and_then(Value::as_str) {
        Some(error) => Err(TokenError::Refused {
            error: error.to_string(),
            description: v.get("error_description").and_then(Value::as_str).unwrap_or_default().to_string(),
        }),
        None => Err(TokenError::Unavailable(format!("HTTP {status}"))),
    }
}

/// A reqwest error without the URL it carries (a form never goes in a URL, but a query might one day).
fn without_url(e: &reqwest::Error) -> String {
    let mut text = e.to_string();
    if let Some(url) = e.url() {
        text = text.replace(url.as_str(), "the token endpoint");
    }
    text
}

/// The code against tokens: the request's very `redirect_uri`, the verifier, the machine's name.
pub async fn exchange(http: &reqwest::Client, endpoints: &Endpoints, code: &str, redirect_uri: &str, pkce: &Pkce) -> Result<TokenAnswer, Failure> {
    let form = [
        ("grant_type", "authorization_code"),
        ("client_id", CLIENT_ID),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("code_verifier", pkce.verifier.as_str()),
    ];
    let answer = token_call(http, &endpoints.token, &form, device_name().as_deref()).await;
    match answer {
        Ok(a) if a.refresh_token.is_some() => Ok(a),
        Ok(_) => Err(Failure::local("cli.login-failed", "the server gave no refresh token")),
        Err(TokenError::Refused { error, description }) => Err(Failure::local(
            "cli.login-failed",
            format!("Myle refused the code ({error}{}): run `myle login` again", if description.is_empty() { String::new() } else { format!(": {description}") }),
        )),
        Err(TokenError::Unavailable(why)) => Err(Failure::local("cli.login-failed", format!("Myle could not take the code now ({why}): run `myle login` again"))),
    }
}

/// `POST <revocation endpoint>` with the refresh token: the whole connection ends on Myle's side (RFC 7009).
pub async fn revoke(http: &reqwest::Client, endpoint: &str, refresh_token: &str) -> Result<(), String> {
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs([("token", refresh_token), ("token_type_hint", "refresh_token"), ("client_id", CLIENT_ID)])
        .finish();
    let request = client_headers(http.post(endpoint))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .timeout(crate::credentials::REVOKE_TIMEOUT)
        .body(body);
    let answer = request.send().await.map_err(|e| without_url(&e))?;
    match answer.status().as_u16() {
        200 => Ok(()),
        status => Err(format!("HTTP {status}")),
    }
}

/// A new `state`: 256 random bits.
pub fn new_state() -> Result<String, Failure> {
    random(32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn meta(issuer: &str, authorize: &str, token: &str) -> Value {
        json!({"issuer": issuer, "authorization_endpoint": authorize, "token_endpoint": token,
               "revocation_endpoint": format!("{issuer}/oauth/revoke"), "scopes_supported": ["api", "desktop"]})
    }

    #[test]
    fn the_production_metadata_pass() {
        let m = meta("https://api.myleapp.fr", "https://app.myleapp.fr/oauth/authorize", "https://api.myleapp.fr/oauth/token");
        let e = check_metadata("https://api.myleapp.fr", &m).unwrap();
        assert_eq!(e.token, "https://api.myleapp.fr/oauth/token");
        assert_eq!(manual_redirect_uri(&e), "https://app.myleapp.fr/oauth/cli");
        assert!(offers_api_scope(&m));
        assert!(!offers_api_scope(&json!({"scopes_supported": ["desktop"]})));
        assert!(!offers_api_scope(&json!({})));
    }

    #[test]
    fn endpoints_that_receive_a_secret_stay_on_the_api() {
        let api = "https://api.myleapp.fr";
        let refused = [
            meta("https://evil.example", "https://app.myleapp.fr/oauth/authorize", "https://api.myleapp.fr/oauth/token"),
            meta(api, "https://app.myleapp.fr/oauth/authorize", "https://evil.example/oauth/token"),
            meta(api, "https://app.myleapp.fr/oauth/authorize", "http://api.myleapp.fr/oauth/token"),
            meta(api, "https://app.myleapp.fr/oauth/authorize", "https://api.myleapp.fr:8443/oauth/token"),
            meta(api, "https://evil.example/oauth/authorize", "https://api.myleapp.fr/oauth/token"),
            meta(api, "https://myleapp.fr.evil.example/oauth/authorize", "https://api.myleapp.fr/oauth/token"),
            meta(api, "http://app.myleapp.fr/oauth/authorize", "https://api.myleapp.fr/oauth/token"),
            meta(api, "https://user@app.myleapp.fr/oauth/authorize", "https://api.myleapp.fr/oauth/token"),
        ];
        for m in refused {
            assert!(check_metadata(api, &m).is_err(), "{m}");
        }
        let mut other_revocation = meta(api, "https://app.myleapp.fr/oauth/authorize", "https://api.myleapp.fr/oauth/token");
        other_revocation["revocation_endpoint"] = json!("https://evil.example/oauth/revoke");
        assert!(check_metadata(api, &other_revocation).is_err());
        // A dev API on the loopback, the consent page on another local port.
        let local = meta("http://127.0.0.1:9000", "http://localhost:5173/oauth/authorize", "http://127.0.0.1:9000/oauth/token");
        assert!(check_metadata("http://127.0.0.1:9000", &local).is_ok());
        assert!(check_metadata("http://api.myleapp.fr", &meta("http://api.myleapp.fr", "", "")).is_err());
    }

    #[test]
    fn pkce_is_s256_of_43_characters() {
        // RFC 7636 appendix B.
        assert_eq!(challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        let p = Pkce::new().unwrap();
        assert_eq!(p.verifier.len(), 43);
        assert_ne!(Pkce::new().unwrap().verifier, p.verifier);
        assert_eq!(new_state().unwrap().len(), 43);
    }

    #[test]
    fn the_state_is_checked_before_the_code_and_the_error() {
        assert!(matches!(check_callback("code=c&state=other", "s"), Err(Callback::StateMismatch)));
        assert!(matches!(check_callback("error=access_denied&state=other", "s"), Err(Callback::StateMismatch)));
        assert!(matches!(check_callback("code=c", "s"), Err(Callback::StateMismatch)));
        assert!(matches!(check_callback("error=access_denied&state=s", "s"),
            Err(Callback::Failed(Failure::Local { ref code, .. })) if code == "cli.login-cancelled"));
        // Myle's theme, a closed list: anything else (or nothing) is the system's.
        assert_eq!(Theme::of("code=c&state=s&color_scheme=dark"), Theme::Dark);
        assert_eq!(Theme::of("code=c&state=s&color_scheme=light"), Theme::Light);
        assert_eq!(Theme::of("code=c&state=s"), Theme::System);
        assert_eq!(Theme::of("color_scheme=%3C%2Fstyle%3E"), Theme::System);
        assert!(!page(true, Theme::Dark, "t", "m").contains("@media"));
        assert!(page(true, Theme::System, "t", "m").contains("@media (prefers-color-scheme:dark)"));
        assert_eq!(check_callback("code=c%2B1&state=s", "s").ok().as_deref(), Some("c+1"));
        assert!(matches!(check_callback("state=s", "s"), Err(Callback::Failed(_))));
    }

    #[test]
    fn the_url_is_one_argument_of_a_program_never_a_shell() {
        let url = "https://app.myleapp.fr/oauth/authorize?a=1&b=2&c=%22";
        for (program, args) in browser_commands(url) {
            let name = program.rsplit(['/', '\\']).next().unwrap().to_ascii_lowercase();
            assert!(!["sh", "bash", "cmd", "cmd.exe", "powershell", "powershell.exe"].contains(&name.as_str()), "{program}");
            assert_eq!(args.iter().filter(|a| a.as_str() == url).count(), 1, "{program} {args:?}");
        }
    }
}
