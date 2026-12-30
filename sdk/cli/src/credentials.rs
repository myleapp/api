// Copied by sdk/generator from sdk/generator/templates/cli/src/credentials.rs: edit the template.

//! Where a browser login (`myle login`, [`crate::auth`]) is kept, and how it stays alive. The tokens of a project go to
//! the system keyring (Keychain, Credential Manager, the Secret Service: service « Myle CLI », entry
//! `<project>@<API host>`), or, when there is none (a container, a server without a session bus, WSL), to
//! `credentials.toml` next to the config file: mode 600 in a directory of mode 700, apart from `config.toml` so that
//! the config can be shown or shared. `MYLE_CREDENTIAL_STORE=file|keyring` (or the project's `credential_store`)
//! forces one. `config.toml` says where a project's tokens are: `auth = "oauth"`, `credentials = "keyring"|"file"`.
//!
//! The refresh token ROTATES (`api/app/auths/oauth/OAuthService.scala`): each refresh spends it, and presenting a spent
//! one again (after the server's 60 s of grace) revokes the whole connection. So a new pair is written before it is
//! used, and one refresh at a time per project across processes: `<config dir>/<project>.lock`, an OS file lock
//! (released by the system when its process dies, even killed) taken around « re-read the store, refresh, write ».
//! A process that finds the store rotated by another one adopts its tokens instead of refreshing again.
//!
//! A refresh refused with `invalid_grant` is the end of the connection (expired after 90 days unused, revoked in
//! « Applications connectées », password changed, a reuse detected): `cli.login-expired`. The network, a 429, a 5xx
//! say nothing about it: the tokens are kept, the command fails with `cli.refresh-unavailable` (or goes on with the
//! access token while it is still valid).

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::auth;
use crate::invoke::Failure;
use crate::output::Logger;

/// The keyring's service name.
pub const SERVICE: &str = "Myle CLI";
/// Refresh when the access token has less than this left (seconds).
pub const EARLY_REFRESH: u64 = 60;
const FILE_NAME: &str = "credentials.toml";

/// Seconds since the epoch.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `2026-12-29T10:30:00Z` (UTC, whole seconds).
pub fn rfc3339(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    // Civil date of a day number (Howard Hinnant's days_from_civil, inverted).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// The tokens of a connection and what goes with them. Never `Debug`-printed with its tokens.
#[derive(Clone, PartialEq)]
pub struct Tokens {
    pub refresh_token: String,
    pub access_token: Option<String>,
    /// When the access token expires, seconds since the epoch.
    pub expires_at: u64,
    pub token_endpoint: String,
    pub revocation_endpoint: Option<String>,
    /// The organizations ticked on the consent page (`GET /me` `credential.organizationIds`); `None` when the API did
    /// not say (an API older than `credential`).
    pub organization_ids: Option<Vec<String>>,
    /// The end of the connection if unused (`credential.expiresAt`), as the API wrote it.
    pub grant_expires_at: Option<String>,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tokens").field("expires_at", &self.expires_at).field("token_endpoint", &self.token_endpoint).finish_non_exhaustive()
    }
}

impl Tokens {
    fn to_json(&self) -> Value {
        json!({
            "refreshToken": self.refresh_token,
            "accessToken": self.access_token,
            "expiresAt": self.expires_at,
            "tokenEndpoint": self.token_endpoint,
            "revocationEndpoint": self.revocation_endpoint,
            "organizationIds": self.organization_ids,
            "grantExpiresAt": self.grant_expires_at,
        })
    }

    fn from_json(v: &Value) -> Option<Tokens> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
        Some(Tokens {
            refresh_token: text("refreshToken")?,
            access_token: text("accessToken"),
            expires_at: v.get("expiresAt").and_then(Value::as_u64).unwrap_or(0),
            token_endpoint: text("tokenEndpoint")?,
            revocation_endpoint: text("revocationEndpoint"),
            organization_ids: v
                .get("organizationIds")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()),
            grant_expires_at: text("grantExpiresAt"),
        })
    }

    /// The access token, if it is valid for `min_valid` seconds more.
    pub fn access_for(&self, min_valid: u64) -> Option<&str> {
        self.access_token.as_deref().filter(|_| self.expires_at >= now() + min_valid)
    }
}

/// Where tokens are kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreKind {
    Keyring,
    File,
}

impl StoreKind {
    pub fn name(self) -> &'static str {
        match self {
            StoreKind::Keyring => "keyring",
            StoreKind::File => "file",
        }
    }

    pub fn parse(text: &str) -> Option<StoreKind> {
        match text.trim().to_ascii_lowercase().as_str() {
            "keyring" => Some(StoreKind::Keyring),
            "file" => Some(StoreKind::File),
            _ => None,
        }
    }
}

/// One project's entry, in one store.
#[derive(Debug, Clone)]
pub struct Store {
    pub kind: StoreKind,
    /// The config file's directory: `credentials.toml` and the locks.
    pub dir: PathBuf,
    pub project: String,
    /// `<project>@<API host>`.
    pub entry: String,
}

/// The entry of a project for an API: `default@api.myleapp.fr`.
pub fn entry_name(project: &str, api_base: &str) -> String {
    let host = url::Url::parse(api_base)
        .ok()
        .and_then(|u| u.host_str().map(|h| match u.port() {
            Some(p) => format!("{h}:{p}"),
            None => h.to_string(),
        }))
        .unwrap_or_else(|| api_base.to_string());
    format!("{project}@{host}")
}

impl Store {
    pub fn new(kind: StoreKind, dir: &Path, project: &str, api_base: &str) -> Self {
        Self { kind, dir: dir.to_path_buf(), project: project.to_string(), entry: entry_name(project, api_base) }
    }

    pub fn file_path(dir: &Path) -> PathBuf {
        dir.join(FILE_NAME)
    }

    /// Where it is, for a person: « the system keyring », or the file's path.
    pub fn describe(&self) -> String {
        match self.kind {
            StoreKind::Keyring => "the system keyring".to_string(),
            StoreKind::File => Self::file_path(&self.dir).display().to_string(),
        }
    }

    fn keyring(&self) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, &self.entry).map_err(|e| e.to_string())
    }

    /// The tokens stored, `None` if there are none.
    pub fn load(&self) -> Result<Option<Tokens>, String> {
        let value = match self.kind {
            StoreKind::Keyring => match self.keyring()?.get_secret() {
                Ok(bytes) => serde_json::from_slice::<Value>(&bytes).map_err(|_| "the keyring entry is unreadable".to_string())?,
                Err(keyring::Error::NoEntry) => return Ok(None),
                Err(e) => return Err(e.to_string()),
            },
            StoreKind::File => match read_file(&self.dir)?.get(&self.entry) {
                Some(toml::Value::Table(t)) => toml_to_json(t),
                _ => return Ok(None),
            },
        };
        Ok(Tokens::from_json(&value))
    }

    /// Writes the tokens: they are on disk (or in the keyring) when this returns `Ok`.
    pub fn save(&self, tokens: &Tokens) -> Result<(), String> {
        match self.kind {
            StoreKind::Keyring => {
                let entry = self.keyring()?;
                let bytes = serde_json::to_vec(&tokens.to_json()).map_err(|e| e.to_string())?;
                match entry.set_secret(&bytes) {
                    Ok(()) => Ok(()),
                    // Windows' Credential Manager holds 2560 bytes: without the access token (refreshed when needed).
                    Err(keyring::Error::TooLong(..)) => {
                        let lean = Tokens { access_token: None, expires_at: 0, ..tokens.clone() };
                        let bytes = serde_json::to_vec(&lean.to_json()).map_err(|e| e.to_string())?;
                        entry.set_secret(&bytes).map_err(|e| e.to_string())
                    }
                    Err(e) => Err(e.to_string()),
                }
            }
            StoreKind::File => {
                let Value::Object(map) = tokens.to_json() else { unreachable!() };
                let table = json_to_toml(&map);
                update_file(&self.dir, |file| {
                    file.insert(self.entry.clone(), toml::Value::Table(table));
                })
            }
        }
    }

    /// Removes the entry (nothing to remove is fine).
    pub fn wipe(&self) -> Result<(), String> {
        match self.kind {
            StoreKind::Keyring => match self.keyring()?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(e.to_string()),
            },
            StoreKind::File => {
                if !Self::file_path(&self.dir).exists() {
                    return Ok(());
                }
                update_file(&self.dir, |file| {
                    file.remove(&self.entry);
                })
            }
        }
    }
}

fn read_file(dir: &Path) -> Result<toml::Table, String> {
    let path = Store::file_path(dir);
    match std::fs::read_to_string(&path) {
        Ok(text) => text.parse::<toml::Table>().map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(toml::Table::new()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Read, change, write `credentials.toml` under its own lock (two projects may refresh at once), through a temporary
/// file of mode 600 renamed over it: a process killed in the middle leaves the old file or the new one, never half.
fn update_file(dir: &Path, change: impl FnOnce(&mut toml::Table)) -> Result<(), String> {
    let _lock = lock_file(dir, &format!("{FILE_NAME}.lock"))?;
    let mut table = read_file(dir)?;
    change(&mut table);
    let text = toml::to_string(&table).map_err(|e| e.to_string())?;
    write_private(&Store::file_path(dir), text.as_bytes())
}

/// Writes a file only its owner reads (mode 600 in a directory of mode 700 on Unix; on Windows, the ACL the user's
/// profile directory gives), atomically.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let fail = |e: std::io::Error| format!("{}: {e}", path.display());
    private_dir(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let mut nonce = [0u8; 4];
    let _ = getrandom::fill(&mut nonce);
    let tmp = dir.join(format!(".{name}.{}.{:08x}", std::process::id(), u32::from_le_bytes(nonce)));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = (|| {
        use std::io::Write;
        let mut file = options.open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
        }
        std::fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written.map_err(fail)
}

/// The config directory, created with mode 700.
pub fn private_dir(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        return Ok(());
    }
    let fail = |e: std::io::Error| format!("{}: {e}", dir.display());
    std::fs::create_dir_all(dir).map_err(fail)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(fail)?;
    }
    Ok(())
}

/// An OS lock on a file of the config directory, held until dropped; the system releases it when the process dies.
pub struct Lock(#[allow(dead_code)] File);

fn lock_file(dir: &Path, name: &str) -> Result<Lock, String> {
    private_dir(dir)?;
    let path = dir.join(name);
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    file.lock().map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Lock(file))
}

/// `<config dir>/<project>.lock`: one refresh at a time for a project. A project name is the file name as it is when
/// it is made of letters, digits, `.`, `-`, `_`; any other byte is written `%XX`.
pub fn lock_project(dir: &Path, project: &str) -> Result<Lock, String> {
    let mut name = String::new();
    for b in project.bytes() {
        if b.is_ascii_alphanumeric() || b"-_".contains(&b) || (b == b'.' && !name.is_empty()) {
            name.push(b as char);
        } else {
            name.push_str(&format!("%{b:02X}"));
        }
    }
    lock_file(dir, &format!("{name}.lock"))
}

fn json_to_toml(map: &Map<String, Value>) -> toml::Table {
    let mut table = toml::Table::new();
    for (k, v) in map {
        let value = match v {
            Value::String(s) => toml::Value::String(s.clone()),
            Value::Number(n) => match n.as_i64() {
                Some(i) => toml::Value::Integer(i),
                None => continue,
            },
            Value::Array(items) => {
                toml::Value::Array(items.iter().filter_map(Value::as_str).map(|s| toml::Value::String(s.to_string())).collect())
            }
            _ => continue,
        };
        table.insert(k.clone(), value);
    }
    table
}

fn toml_to_json(table: &toml::Table) -> Value {
    let mut map = Map::new();
    for (k, v) in table {
        let value = match v {
            toml::Value::String(s) => json!(s),
            toml::Value::Integer(i) => json!(i),
            toml::Value::Array(items) => Value::Array(items.iter().filter_map(|i| i.as_str().map(|s| json!(s))).collect()),
            _ => continue,
        };
        map.insert(k.clone(), value);
    }
    Value::Object(map)
}

/// A project's connection in use: its tokens, renewed when they expire. Shared by the SDK's client through
/// [`Provider`].
pub struct Session {
    pub store: Store,
    tokens: Mutex<Tokens>,
    http: reqwest::Client,
    log: Logger,
    /// Why the last renewal failed, for the command's error (the SDK only keeps a sentence).
    failure: Mutex<Option<(String, String)>>,
}

impl Session {
    /// The connection stored for the project, `None` if there is none.
    pub fn open(store: Store, log: Logger) -> Result<Option<Arc<Session>>, Failure> {
        let tokens = store.load().map_err(|e| {
            Failure::local(
                if store.kind == StoreKind::Keyring { "cli.keyring-unavailable" } else { "cli.credentials" },
                format!("cannot read the connection from {}: {e}", store.describe()),
            )
        })?;
        let Some(tokens) = tokens else { return Ok(None) };
        Ok(Some(Arc::new(Session { store, tokens: Mutex::new(tokens), http: auth::http()?, log, failure: Mutex::new(None) })))
    }

    pub fn tokens(&self) -> Tokens {
        self.tokens.lock().expect("tokens").clone()
    }

    /// The failure a renewal recorded, once.
    pub fn take_failure(&self) -> Option<Failure> {
        self.failure.lock().ok()?.take().map(|(code, message)| Failure::local(&code, message))
    }

    fn record(&self, failure: Failure) -> myle::TokenError {
        let (code, message) = match failure {
            Failure::Local { code, message } => (code, message),
            other => ("cli.refresh".to_string(), format!("{other:?}")),
        };
        if let Ok(mut slot) = self.failure.lock() {
            *slot = Some((code, message.clone()));
        }
        message.into()
    }

    /// An access token valid for `min_valid` seconds at least (renewed if needed), with its expiry.
    pub async fn access_token(&self, min_valid: u64) -> Result<(String, u64), Failure> {
        {
            let tokens = self.tokens.lock().expect("tokens");
            if let Some(access) = tokens.access_for(min_valid) {
                return Ok((access.to_string(), tokens.expires_at));
            }
        }
        self.renew(None, min_valid).await
    }

    /// Renews the access token: after the API refused `rejected`, or because it expires within `min_valid` seconds.
    async fn renew(&self, rejected: Option<&str>, min_valid: u64) -> Result<(String, u64), Failure> {
        let usable = |t: &Tokens| t.access_for(min_valid).filter(|a| Some(*a) != rejected).map(|a| (a.to_string(), t.expires_at));
        // Another call of this process renewed it since the token was refused.
        if let Some(found) = usable(&self.tokens()) {
            return Ok(found);
        }
        let started = Instant::now();
        let _lock = lock_project(&self.store.dir, &self.store.project)
            .map_err(|e| Failure::local("cli.credentials", format!("cannot lock the connection: {e}")))?;
        self.log.debug(&format!("connection lock taken in {} ms", started.elapsed().as_millis()));
        let mut current = self.tokens();
        // Under the lock: another process may have renewed it (and spent the token this one holds).
        match self.store.load() {
            Ok(Some(stored)) => {
                if stored.refresh_token != current.refresh_token {
                    self.log.debug("the connection was renewed by another process: using its tokens");
                    *self.tokens.lock().expect("tokens") = stored.clone();
                    current = stored;
                }
                if let Some(found) = usable(&current) {
                    return Ok(found);
                }
            }
            Ok(None) => {
                return Err(Failure::local(
                    "cli.not-logged-in",
                    format!("the connection is no longer in {} (myle logout?): run `myle login`", self.store.describe()),
                ));
            }
            Err(e) => self.log.warn(&format!("cannot re-read the connection from {} ({e})", self.store.describe())),
        }
        self.log.debug(&format!("POST {} (refresh_token)", current.token_endpoint));
        let started = Instant::now();
        let answer = auth::token_request(
            &self.http,
            &current.token_endpoint,
            &[("grant_type", "refresh_token"), ("client_id", auth::CLIENT_ID), ("refresh_token", &current.refresh_token)],
        )
        .await;
        self.log.debug(&format!("← {} in {} ms", auth::outcome(&answer), started.elapsed().as_millis()));
        match answer {
            Ok(fresh) => {
                let renewed = Tokens {
                    refresh_token: fresh.refresh_token.unwrap_or_else(|| current.refresh_token.clone()),
                    access_token: Some(fresh.access_token),
                    expires_at: now() + fresh.expires_in,
                    ..current
                };
                // Written before it is used: the old refresh token is spent from now on.
                self.store.save(&renewed).map_err(|e| {
                    Failure::local(
                        "cli.credentials",
                        format!("the renewed connection could not be saved in {} ({e}): run `myle login` again", self.store.describe()),
                    )
                })?;
                let found = (renewed.access_token.clone().unwrap_or_default(), renewed.expires_at);
                *self.tokens.lock().expect("tokens") = renewed;
                Ok(found)
            }
            Err(auth::TokenError::Refused { error, .. }) if error == "invalid_grant" || error == "invalid_client" => Err(Failure::local(
                "cli.login-expired",
                "Your Myle connection has expired or was revoked: run `myle login` again".to_string(),
            )),
            Err(auth::TokenError::Refused { error, description }) => {
                Err(Failure::local("cli.login-expired", format!("Myle refused to renew the connection ({error}: {description}): run `myle login` again")))
            }
            Err(e) => {
                // Nothing was spent: the tokens stay, and the access token serves while it is valid.
                if let Some(access) = current.access_token.as_deref().filter(|a| Some(*a) != rejected && current.expires_at > now() + 5) {
                    self.log.warn(&format!("the connection could not be renewed now ({e}): going on with the current token"));
                    return Ok((access.to_string(), current.expires_at));
                }
                Err(Failure::local(
                    "cli.refresh-unavailable",
                    format!("Myle could not renew the connection now ({e}); you are still logged in: try again later"),
                ))
            }
        }
    }
}

/// The SDK's token source for a project's connection: the current access token, renewed 60 s before it expires, and
/// once after a `401`.
pub struct Provider(pub Arc<Session>);

impl myle::TokenProvider for Provider {
    fn token(&self) -> myle::TokenFuture<'_> {
        Box::pin(async move { self.0.access_token(EARLY_REFRESH).await.map(|(a, _)| a).map_err(|f| self.0.record(f)) })
    }

    fn refresh<'a>(&'a self, rejected: &'a str) -> myle::TokenFuture<'a> {
        Box::pin(async move { self.0.renew(Some(rejected), EARLY_REFRESH).await.map(|(a, _)| a).map_err(|f| self.0.record(f)) })
    }
}

/// How long to wait at most for the revocation at logout.
pub const REVOKE_TIMEOUT: Duration = Duration::from_secs(10);

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> Tokens {
        Tokens {
            refresh_token: "r1".into(),
            access_token: Some("a1".into()),
            expires_at: 1_800_000_000,
            token_endpoint: "https://api.myleapp.fr/oauth/token".into(),
            revocation_endpoint: Some("https://api.myleapp.fr/oauth/revoke".into()),
            organization_ids: Some(vec!["organization_1".into()]),
            grant_expires_at: Some("2027-03-29T09:00:00Z".into()),
        }
    }

    #[test]
    fn rfc3339_is_utc_whole_seconds() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(1_798_536_600), "2026-12-29T09:30:00Z");
    }

    #[test]
    fn the_file_store_round_trips_two_projects_with_mode_600() {
        let dir = tempfile::tempdir().unwrap();
        let a = Store::new(StoreKind::File, dir.path(), "default", "https://api.myleapp.fr");
        let b = Store::new(StoreKind::File, dir.path(), "work", "http://127.0.0.1:9000");
        assert_eq!(b.entry, "work@127.0.0.1:9000");
        a.save(&tokens()).unwrap();
        b.save(&Tokens { organization_ids: None, ..tokens() }).unwrap();
        assert!(a.load().unwrap() == Some(tokens()));
        assert_eq!(b.load().unwrap().unwrap().organization_ids, None);
        a.wipe().unwrap();
        assert!(a.load().unwrap().is_none() && b.load().unwrap().is_some());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(Store::file_path(dir.path())).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        // No temporary file left behind.
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(names.iter().all(|n| !n.to_string_lossy().starts_with('.')), "{names:?}");
    }

    #[test]
    fn a_project_lock_waits_for_the_holder_and_names_are_safe() {
        let dir = tempfile::tempdir().unwrap();
        let held = lock_project(dir.path(), "../x y").unwrap();
        assert!(dir.path().join("%2E.%2Fx%20y.lock").exists());
        let path = dir.path().join("%2E.%2Fx%20y.lock");
        let other = OpenOptions::new().write(true).open(&path).unwrap();
        assert!(matches!(other.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
        drop(held);
        other.try_lock().unwrap();
    }

    #[test]
    fn tokens_never_show_in_debug() {
        let shown = format!("{:?}", tokens());
        assert!(!shown.contains("r1") && !shown.contains("a1"), "{shown}");
    }
}
