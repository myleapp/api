// Copied by sdk/generator from sdk/generator/templates/rust/src/transport.rs: edit the template.

//! The HTTP layer every resource calls: authentication, `Myle-API-Version`, `Myle-Client`, `Idempotency-Key`,
//! `If-Match`, retries with backoff (honoring `Retry-After`), timeouts, error answers turned into [`Error`], the
//! one-time `Deprecation` / `Sunset` notice, and raw requests. On `reqwest` (rustls).

use std::collections::HashSet;
use std::fmt;
use std::future::Future;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{Method, Url};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::api_error::{ErrorMeta, TransportError};
use crate::{Error, Myle, Result, API_VERSION, VERSION};

/// The API's address.
pub const DEFAULT_BASE_URL: &str = "https://api.myleapp.fr";
/// How long one attempt may take, body included, unless the client or the call says otherwise.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);
/// How many times a call is retried when retrying is safe.
pub const DEFAULT_MAX_RETRIES: u32 = 2;
/// A `Retry-After` longer than this is not waited for: the error is returned, with its `retry_after`.
pub const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

/// What [`ClientBuilder::on_deprecation`] calls, once per operation, when an operation is answered with an older
/// behavior.
pub type DeprecationHook = Arc<dyn Fn(&DeprecationNotice) + Send + Sync>;

/// What the deprecation hook receives when an operation is answered with an older behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DeprecationNotice {
    /// The operation (`listArticles`), or `request` for a raw request.
    pub operation_id: String,
    /// `GET`, `POST`…
    pub method: String,
    /// The path template: `/organizations/{id}/articles`.
    pub path: String,
    /// The `Myle-API-Version` the client sent.
    pub api_version: String,
    /// The `Deprecation` header (RFC 9745, `@<unix seconds>`).
    pub deprecation: Option<String>,
    /// The `Sunset` header (RFC 8594): when the behavior stops being served, if set.
    pub sunset: Option<String>,
    /// The changelog page of the change (`Link: <…>; rel="deprecation"`).
    pub link: Option<String>,
}

fn default_deprecation(notice: &DeprecationNotice) {
    let sunset = notice.sunset.as_deref().map(|s| format!(" and served until {s}")).unwrap_or_default();
    let link = notice.link.as_deref().map(|l| format!(": {l}")).unwrap_or_else(|| ".".into());
    eprintln!(
        "warning: Myle API: {} {} ({}) answered with the behavior of Myle-API-Version {}, which is deprecated{sunset}. \
         Move to a newer api_version{link}",
        notice.method, notice.path, notice.operation_id, notice.api_version
    );
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn is_date(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// The future a [`TokenProvider`] returns (boxed: `async fn` in a trait cannot sit behind a `dyn`).
pub type TokenFuture<'a> = Pin<Box<dyn Future<Output = std::result::Result<String, TokenError>> + Send + 'a>>;

/// Why a [`TokenProvider`] could not give a token.
pub type TokenError = Box<dyn std::error::Error + Send + Sync>;

/// A source of access tokens that can be renewed, for a client whose credential expires (an OAuth session) instead
/// of a static API key. Set with [`ClientBuilder::token_provider`].
///
/// The client asks [`token`](Self::token) before each call. When the API answers `401`, it calls
/// [`refresh`](Self::refresh) once with the token that was refused, and repeats the call once with the new one (same
/// `Idempotency-Key`); a second `401` is the call's error. Both methods return a boxed future, so no `async-trait`
/// is needed:
///
/// ```
/// use myle::{TokenError, TokenFuture, TokenProvider};
///
/// struct Session;
///
/// impl TokenProvider for Session {
///     fn token(&self) -> TokenFuture<'_> {
///         Box::pin(async { Ok("current-access-token".to_string()) })
///     }
///     fn refresh<'a>(&'a self, _rejected: &'a str) -> TokenFuture<'a> {
///         Box::pin(async { Ok("new-access-token".to_string()) })
///     }
/// }
/// ```
///
/// `refresh` receives the refused token so that concurrent calls refused together renew once: an implementation
/// that already holds a newer token returns it instead of renewing again.
pub trait TokenProvider: Send + Sync {
    /// The access token to send now.
    fn token(&self) -> TokenFuture<'_>;

    /// A new access token, after the API refused `rejected`.
    fn refresh<'a>(&'a self, rejected: &'a str) -> TokenFuture<'a>;
}

/// How a client authenticates.
enum Auth {
    None,
    Key(String),
    Provider(Arc<dyn TokenProvider>),
}

/// Configures a [`Myle`] client: `Myle::builder().api_key("…").max_retries(3).build()?`.
#[must_use]
pub struct ClientBuilder {
    api_key: Option<String>,
    token_provider: Option<Arc<dyn TokenProvider>>,
    api_version: String,
    base_url: Option<String>,
    max_retries: u32,
    timeout: Option<Duration>,
    accept_language: Option<String>,
    headers: Vec<(String, String)>,
    myle_client: String,
    on_deprecation: Option<DeprecationHook>,
    http: Option<reqwest::Client>,
}

impl fmt::Debug for ClientBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientBuilder")
            .field("api_key", &self.api_key.as_ref().map(|_| "…"))
            .field("token_provider", &self.token_provider.as_ref().map(|_| "…"))
            .field("api_version", &self.api_version)
            .field("base_url", &self.base_url)
            .field("max_retries", &self.max_retries)
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            api_key: None,
            token_provider: None,
            api_version: API_VERSION.to_string(),
            base_url: None,
            max_retries: DEFAULT_MAX_RETRIES,
            timeout: Some(DEFAULT_TIMEOUT),
            accept_language: None,
            headers: Vec::new(),
            myle_client: format!("sdk-rust/{VERSION}"),
            on_deprecation: Some(Arc::new(default_deprecation)),
            http: None,
        }
    }
}

impl ClientBuilder {
    /// The API key (an organization or a user key, opaque). Default: the `MYLE_API_KEY` environment variable.
    pub fn api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    /// A renewable token instead of an API key, for a credential that expires: see [`TokenProvider`]. On a `401`, the
    /// client renews the token once and repeats the call once. Exclusive of [`api_key`](Self::api_key): setting both
    /// makes [`build`](Self::build) fail, and `MYLE_API_KEY` is then not read.
    pub fn token_provider(mut self, provider: impl TokenProvider + 'static) -> Self {
        self.token_provider = Some(Arc::new(provider));
        self
    }

    /// The `Myle-API-Version` to send (`YYYY-MM-DD`). Default: [`API_VERSION`], the date this SDK was built against.
    pub fn api_version(mut self, api_version: impl Into<String>) -> Self {
        self.api_version = api_version.into();
        self
    }

    /// The API's address. Default: the `MYLE_BASE_URL` environment variable, else [`DEFAULT_BASE_URL`].
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = Some(base_url.into());
        self
    }

    /// How many times to retry network errors, 429 and 5xx (when repeating is safe). Default: 2.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// How long one attempt may take, body included. Default: 60 s.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// No time limit on attempts.
    pub fn no_timeout(mut self) -> Self {
        self.timeout = None;
        self
    }

    /// The language of error messages, `fr` or `en`. Default: English.
    pub fn accept_language(mut self, language: impl Into<String>) -> Self {
        self.accept_language = Some(language.into());
        self
    }

    /// A fixed header sent with every call: `traceparent`, an app's own `X-MyleApp-*` headers… Any valid name and
    /// value; called again with the same name, the last value wins. A call's own `.header(…)` overrides it, and the
    /// SDK's own headers (`Authorization`, `Myle-API-Version`, `Myle-Client`…) can be replaced this way too.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// The `Myle-Client` header, `<platform>/<version> (<build>)`. Default: `sdk-rust/<this SDK's version>`; a
    /// program built on the SDK replaces it with its own name.
    pub fn myle_client(mut self, value: impl Into<String>) -> Self {
        self.myle_client = value.into();
        self
    }

    /// Called once per operation answered with a deprecated behavior. Default: a warning on stderr.
    pub fn on_deprecation(mut self, hook: impl Fn(&DeprecationNotice) + Send + Sync + 'static) -> Self {
        self.on_deprecation = Some(Arc::new(hook));
        self
    }

    /// No deprecation notice at all.
    pub fn no_deprecation_notice(mut self) -> Self {
        self.on_deprecation = None;
        self
    }

    /// The `reqwest` client to send with (proxies, certificates, a connection pool shared with the rest of the
    /// program…). Its own timeout, if any, applies too, as does [`timeout`](Self::timeout) per attempt. Headers set
    /// with [`header`](Self::header) are added by the SDK on each request, not stored in this client.
    pub fn http_client(mut self, client: reqwest::Client) -> Self {
        self.http = Some(client);
        self
    }

    /// The client.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidRequest`] when `api_version` is not a date, a header is malformed, or both an API key and a
    /// token provider are set.
    pub fn build(self) -> Result<Myle> {
        if !is_date(&self.api_version) {
            return Err(Error::InvalidRequest(format!(
                "api_version must be a date, YYYY-MM-DD: {}",
                self.api_version
            )));
        }
        if self.api_key.is_some() && self.token_provider.is_some() {
            return Err(Error::InvalidRequest(
                "api_key and token_provider are exclusive: set only one.".into(),
            ));
        }
        let auth = match (self.api_key, self.token_provider) {
            (_, Some(provider)) => Auth::Provider(provider),
            (Some(key), None) => Auth::Key(key),
            (None, None) => env("MYLE_API_KEY").map_or(Auth::None, Auth::Key),
        };
        let mut headers = HeaderMap::new();
        headers.insert(reqwest::header::ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(HeaderName::from_static("myle-api-version"), header_value(&self.api_version)?);
        headers.insert(HeaderName::from_static("myle-client"), header_value(&self.myle_client)?);
        for (name, value) in &self.headers {
            headers.insert(header_name(name)?, header_value(value)?);
        }
        let http = match self.http {
            Some(http) => http,
            None => reqwest::Client::builder()
                .build()
                .map_err(|e| Error::InvalidRequest(format!("the HTTP client cannot start: {e}")))?,
        };
        let base_url = self
            .base_url
            .or_else(|| env("MYLE_BASE_URL"))
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string())
            .trim_end_matches('/')
            .to_string();
        Ok(Myle::from_core(Core {
            inner: Arc::new(Inner {
                auth,
                api_version: self.api_version,
                base_url,
                max_retries: self.max_retries,
                timeout: self.timeout,
                accept_language: self.accept_language,
                headers,
                on_deprecation: self.on_deprecation,
                http,
                warned: Mutex::new(HashSet::new()),
            }),
        }))
    }
}

fn header_name(name: &str) -> Result<HeaderName> {
    HeaderName::from_bytes(name.as_bytes()).map_err(|_| Error::InvalidRequest(format!("not a header name: {name:?}")))
}

fn header_value(value: &str) -> Result<HeaderValue> {
    HeaderValue::from_str(value).map_err(|_| Error::InvalidRequest(format!("not a header value: {value:?}")))
}

/// The options every call takes, set on its request builder (`.timeout(…)`, `.max_retries(…)`, `.header(…)`,
/// `.accept_language(…)`).
#[derive(Debug, Clone, Default)]
pub struct RequestOptions {
    /// How long one attempt may take; the client's by default.
    pub timeout: Option<Duration>,
    /// How many times to retry; the client's by default.
    pub max_retries: Option<u32>,
    /// More headers for this call (`traceparent`…); they replace the client's of the same name.
    pub headers: Vec<(String, String)>,
    /// The language of the error message of this call: `fr` or `en`.
    pub accept_language: Option<String>,
}

/// The options methods every request builder has, given where its `RequestOptions` are (`request_options!(options)`).
macro_rules! request_options {
    ($($options:ident).+) => {
        /// How long one attempt of this call may take (the client's by default).
        pub fn timeout(mut self, timeout: std::time::Duration) -> Self {
            self.$($options).+.timeout = Some(timeout);
            self
        }

        /// How many times to retry this call when retrying is safe (the client's by default).
        pub fn max_retries(mut self, max_retries: u32) -> Self {
            self.$($options).+.max_retries = Some(max_retries);
            self
        }

        /// One more header for this call (`traceparent`…).
        pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
            self.$($options).+.headers.push((name.into(), value.into()));
            self
        }

        /// The language of this call's error message: `fr` or `en`.
        pub fn accept_language(mut self, language: impl Into<String>) -> Self {
            self.$($options).+.accept_language = Some(language.into());
            self
        }
    };
}
pub(crate) use request_options;

/// A string enum of the API: the values this SDK knows, plus `Unknown` for a value added since (enums are open:
/// tolerate it). Serialized as the API spells it. (A small document may have no enum.)
#[allow(unused_macros)]
macro_rules! string_enum {
    ($(#[$meta:meta])* $name:ident { $($(#[$vmeta:meta])* $variant:ident = $value:literal,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        #[non_exhaustive]
        pub enum $name {
            $($(#[$vmeta])* $variant,)*
            /// A value this SDK does not know yet.
            Unknown(String),
        }

        impl $name {
            /// The value as the API spells it.
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $value,)*
                    Self::Unknown(value) => value,
                }
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                match value {
                    $($value => Self::$variant,)*
                    other => Self::Unknown(other.to_string()),
                }
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self::from(value.as_str())
            }
        }

        impl std::str::FromStr for $name {
            type Err = std::convert::Infallible;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Ok(Self::from(value))
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                Ok(Self::from(String::deserialize(deserializer)?))
            }
        }
    };
}
#[allow(unused_imports)]
pub(crate) use string_enum;

/// What the HTTP response of a call said, besides its body.
#[derive(Debug, Clone)]
pub struct ResponseInfo {
    /// The HTTP status.
    pub status: u16,
    /// The response headers.
    pub headers: HeaderMap,
}

impl ResponseInfo {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }

    /// `Myle-Request-Id`: the request's id in Myle's logs, what support asks for.
    pub fn request_id(&self) -> Option<&str> {
        self.header("myle-request-id")
    }

    /// `Myle-Idempotent-Replayed: true`: the answer replays an earlier call with the same idempotency key.
    pub fn idempotent_replayed(&self) -> bool {
        self.header("myle-idempotent-replayed") == Some("true")
    }

    /// The `ETag`: the version of the returned resource, for `if_match`.
    pub fn etag(&self) -> Option<&str> {
        self.header("etag")
    }
}

/// A resource as a call returned it: dereferences to the resource, and carries its [`etag`](Response::etag) (for
/// `if_match`) and the HTTP response it came in.
#[derive(Debug, Clone)]
pub struct Response<T> {
    resource: T,
    response_info: ResponseInfo,
}

impl<T> Response<T> {
    /// The `ETag` of this version of the resource, for `if_match`; `None` when the API sent none.
    pub fn etag(&self) -> Option<&str> {
        self.response_info.etag()
    }

    /// The HTTP response this resource came in.
    pub fn info(&self) -> &ResponseInfo {
        &self.response_info
    }

    /// The resource, without its response.
    pub fn into_inner(self) -> T {
        self.resource
    }
}

impl<T> Deref for Response<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.resource
    }
}

impl<T: Serialize> Serialize for Response<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.resource.serialize(serializer)
    }
}

/// The version you read, for `if_match`: the resource as a call returned it (`&article`), or its etag.
pub trait IfMatch {
    /// The `If-Match` value; `None` sends no header.
    fn if_match_value(&self) -> Option<String>;
}

impl IfMatch for &str {
    fn if_match_value(&self) -> Option<String> {
        Some((*self).to_string())
    }
}

impl IfMatch for String {
    fn if_match_value(&self) -> Option<String> {
        Some(self.clone())
    }
}

impl IfMatch for &String {
    fn if_match_value(&self) -> Option<String> {
        Some((*self).clone())
    }
}

impl<T> IfMatch for &Response<T> {
    fn if_match_value(&self) -> Option<String> {
        self.etag().map(str::to_string)
    }
}

/// A value as JSON, for a request body (the SDK's own types always serialize). (Unused by a document without one.)
#[allow(dead_code)]
pub(crate) fn json<T: Serialize>(value: T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// `/organizations/{id}/articles` with each id percent-encoded.
pub(crate) fn path(template: &str, ids: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (name, value) in ids {
        out = out.replace(&format!("{{{name}}}"), &encode(value));
    }
    out
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// What a resource method asks the client to send.
#[derive(Debug, Clone)]
pub(crate) struct Request {
    pub operation_id: &'static str,
    pub method: Method,
    pub path_template: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub body: Option<Value>,
    /// The body as bytes, sent as they are (a `multipart/form-data` upload, see `upload.rs`, which also sets the
    /// `Content-Type` header, boundary included, through `options.headers`); `body` is then `None`.
    pub raw_body: Option<Vec<u8>>,
    pub content_type: Option<&'static str>,
    /// The `Accept` header: `application/json` unless the call asks for a file (`application/pdf`).
    pub accept: Option<&'static str>,
    pub idempotent: bool,
    pub retry_safe: bool,
    pub authenticated: bool,
    pub idempotency_key: Option<String>,
    pub if_match: Option<String>,
    pub options: RequestOptions,
}

impl Request {
    pub(crate) fn new(operation_id: &'static str, method: Method, path_template: &str, path: String) -> Self {
        Self {
            operation_id,
            method,
            path_template: path_template.to_string(),
            path,
            query: Vec::new(),
            body: None,
            raw_body: None,
            content_type: None,
            accept: None,
            idempotent: false,
            retry_safe: false,
            authenticated: true,
            idempotency_key: None,
            if_match: None,
            options: RequestOptions::default(),
        }
    }
}

/// An HTTP answer as received: status, headers and body bytes.
#[derive(Debug, Clone)]
pub struct RawResponse {
    /// The status and headers.
    pub info: ResponseInfo,
    /// The body.
    pub body: Vec<u8>,
}

impl RawResponse {
    /// The body as JSON (`null` for an empty body).
    ///
    /// # Errors
    ///
    /// [`Error::Decode`] when the body is not JSON.
    pub fn json(&self) -> Result<Value> {
        if self.body.is_empty() {
            return Ok(Value::Null);
        }
        decode(&self.body)
    }
}

/// A file a call answered (`invoices().download_pdf(…)`): its bytes, its name and its media type, never parsed.
///
/// ```no_run
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let myle = myle::Myle::from_env();
/// let invoices = myle.organization("organization_…").invoices();
/// let pdf = invoices.download_pdf("invoice_…").send().await?;
/// pdf.save(pdf.file_name.as_deref().unwrap_or("invoice.pdf"))?;
/// # Ok(()) }
/// ```
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FileDownload {
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// Its name, from `Content-Disposition` (`F-2026-0001.pdf`); `None` when the API sent none.
    pub file_name: Option<String>,
    /// Its media type, from `Content-Type` (`application/pdf`).
    pub content_type: String,
    /// The HTTP response it came in.
    pub info: ResponseInfo,
}

impl FileDownload {
    pub(crate) fn from_raw(raw: RawResponse, accept: Option<&str>) -> Self {
        let header = |name: &str| raw.info.headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        Self {
            file_name: header("content-disposition").as_deref().and_then(file_name_of),
            content_type: header("content-type").or_else(|| accept.map(str::to_string)).unwrap_or_else(|| "application/octet-stream".into()),
            bytes: raw.body,
            info: raw.info,
        }
    }

    /// Writes the bytes to `path`, replacing the file.
    ///
    /// # Errors
    ///
    /// The I/O error of the write.
    pub fn save(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::write(path, &self.bytes)
    }
}

/// The file name of a `Content-Disposition` header (RFC 6266): `filename*=UTF-8''…` when sent, else `filename`; only
/// the last path segment is kept, so it never names another directory.
pub(crate) fn file_name_of(header: &str) -> Option<String> {
    let params: Vec<(String, String)> = split_params(header)
        .into_iter()
        .filter_map(|p| p.split_once('=').map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())))
        .collect();
    let extended = params.iter().find(|(k, _)| k == "filename*").and_then(|(_, v)| {
        let (charset, rest) = v.split_once('\'')?;
        let (_, encoded) = rest.split_once('\'')?;
        let bytes = percent_decode(encoded)?;
        if charset.eq_ignore_ascii_case("utf-8") || charset.is_empty() {
            String::from_utf8(bytes).ok()
        } else {
            Some(bytes.iter().map(|&b| b as char).collect()) // ISO-8859-1
        }
    });
    let name = extended.or_else(|| {
        params.iter().find(|(k, _)| k == "filename").map(|(_, v)| match v.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
            Some(quoted) => {
                let mut out = String::new();
                let mut chars = quoted.chars();
                while let Some(c) = chars.next() {
                    out.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
                }
                out
            }
            None => v.clone(),
        })
    })?;
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default().trim().to_string();
    (!base.is_empty() && base != "." && base != "..").then_some(base)
}

/// The `;`-separated parts of a header, a quoted string kept whole.
fn split_params(header: &str) -> Vec<String> {
    let (mut parts, mut current, mut quoted, mut escaped) = (Vec::new(), String::new(), false, false);
    for c in header.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => {
                parts.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    parts.push(current);
    parts
}

fn percent_decode(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(out)
}

pub(crate) fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|e| Error::Decode {
        message: e.to_string(),
        body: String::from_utf8_lossy(&body[..body.len().min(2000)]).into_owned(),
    })
}

struct Inner {
    auth: Auth,
    api_version: String,
    base_url: String,
    max_retries: u32,
    timeout: Option<Duration>,
    accept_language: Option<String>,
    headers: HeaderMap,
    on_deprecation: Option<DeprecationHook>,
    http: reqwest::Client,
    warned: Mutex<HashSet<String>>,
}

/// The shared HTTP core of a client and its resources (cheap to clone).
#[derive(Clone)]
pub(crate) struct Core {
    inner: Arc<Inner>,
}

impl fmt::Debug for Core {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never the key itself.
        f.debug_struct("Myle")
            .field("auth", &match &self.inner.auth {
                Auth::None => "none",
                Auth::Key(_) => "api key",
                Auth::Provider(_) => "token provider",
            })
            .field("api_version", &self.inner.api_version)
            .field("base_url", &self.inner.base_url)
            .finish_non_exhaustive()
    }
}

/// Exponential backoff with jitter: about 0.5 s, 1 s, 2 s… up to 8 s, each shortened by up to a quarter.
fn backoff(attempt: u32) -> Duration {
    let base = (0.5 * 2f64.powi(attempt.min(10) as i32)).min(8.0);
    // The jitter's randomness: the low bits of a fresh v4 UUID (no other random source needed).
    let random = (uuid::Uuid::new_v4().as_u128() % 10_000) as f64 / 10_000.0;
    Duration::from_secs_f64(base * (1.0 - random * 0.25))
}

impl Core {
    pub(crate) fn api_version(&self) -> &str {
        &self.inner.api_version
    }

    fn headers(&self, r: &Request) -> Result<HeaderMap> {
        let inner = &*self.inner;
        let mut headers = inner.headers.clone();
        if let Some(language) = r.options.accept_language.as_ref().or(inner.accept_language.as_ref()) {
            headers.insert(reqwest::header::ACCEPT_LANGUAGE, header_value(language)?);
        }
        if r.body.is_some() {
            let content_type = r.content_type.unwrap_or("application/json");
            headers.insert(reqwest::header::CONTENT_TYPE, HeaderValue::from_static(content_type));
        }
        if r.idempotent {
            // One key per call, chosen before the first attempt: every retry sends the same one.
            let key = r.idempotency_key.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            headers.insert(HeaderName::from_static("idempotency-key"), header_value(&key)?);
        }
        if let Some(etag) = &r.if_match {
            headers.insert(reqwest::header::IF_MATCH, header_value(etag)?);
        }
        if let Some(accept) = r.accept {
            headers.insert(reqwest::header::ACCEPT, HeaderValue::from_static(accept));
        }
        for (name, value) in &r.options.headers {
            headers.insert(header_name(name)?, header_value(value)?);
        }
        Ok(headers)
    }

    /// The `Authorization` value for a key or a token.
    fn bearer(credential: &str) -> Result<HeaderValue> {
        let mut value = header_value(&format!("Bearer {credential}"))
            .map_err(|_| Error::InvalidRequest("the API key or token holds characters a header cannot".into()))?;
        value.set_sensitive(true);
        Ok(value)
    }

    fn url(&self, r: &Request) -> Result<Url> {
        let joined = format!("{}{}", self.inner.base_url, r.path);
        let mut url = Url::parse(&joined).map_err(|e| Error::InvalidRequest(format!("not a URL, {joined}: {e}")))?;
        if !r.query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in &r.query {
                pairs.append_pair(key, value);
            }
        }
        Ok(url)
    }

    fn retryable(r: &Request, error: &ErrorMeta) -> bool {
        error.status == 429 // refused before anything ran
            || error.code == "core.idempotency-key-in-use" // the first call with this key still runs
            || (r.retry_safe && (error.status >= 500 || error.status == 408))
    }

    fn notice(&self, r: &Request, headers: &HeaderMap) {
        let get = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_string);
        let (deprecation, sunset) = (get("deprecation"), get("sunset"));
        let Some(hook) = &self.inner.on_deprecation else { return };
        if deprecation.is_none() && sunset.is_none() {
            return;
        }
        {
            let mut warned = self.inner.warned.lock().unwrap_or_else(|e| e.into_inner());
            if !warned.insert(r.operation_id.to_string()) {
                return;
            }
        }
        let link = headers.get_all("link").iter().filter_map(|v| v.to_str().ok()).find_map(deprecation_link);
        hook(&DeprecationNotice {
            operation_id: r.operation_id.to_string(),
            method: r.method.to_string(),
            path: r.path_template.clone(),
            api_version: self.inner.api_version.clone(),
            deprecation,
            sunset,
            link,
        });
    }

    /// Sends a request, retrying when safe; an error answer becomes its [`Error`].
    pub(crate) async fn execute(&self, r: &Request) -> Result<RawResponse> {
        let inner = &*self.inner;
        // The credential of the attempt: a key, or the provider's current token (renewed at most once, on a 401).
        let mut credential = match &inner.auth {
            Auth::None if r.authenticated => {
                return Err(Error::InvalidRequest(
                    "No API key: pass one to Myle::new, or set the MYLE_API_KEY environment variable.".into(),
                ));
            }
            Auth::None => None,
            Auth::Key(key) => Some(key.clone()),
            Auth::Provider(provider) => {
                Some(provider.token().await.map_err(|e| Error::InvalidRequest(format!("the token provider failed: {e}")))?)
            }
        };
        let mut refreshed = false;
        let url = self.url(r)?;
        // Built once, with the Idempotency-Key: every attempt, renewed token included, sends the same one.
        let base_headers = self.headers(r)?;
        let body = r.raw_body.clone().or_else(|| r.body.as_ref().map(|b| serde_json::to_vec(b).unwrap_or_default()));
        let max_retries = r.options.max_retries.unwrap_or(inner.max_retries);
        let timeout = r.options.timeout.or(inner.timeout);
        let mut attempt = 0u32;
        loop {
            let retries_left = attempt < max_retries;
            let mut headers = base_headers.clone();
            if let Some(credential) = &credential {
                headers.insert(reqwest::header::AUTHORIZATION, Self::bearer(credential)?);
            }
            let mut builder = inner.http.request(r.method.clone(), url.clone()).headers(headers);
            if let Some(timeout) = timeout {
                builder = builder.timeout(timeout);
            }
            if let Some(body) = &body {
                builder = builder.body(body.clone());
            }
            let sent = async {
                let response = builder.send().await?;
                let status = response.status().as_u16();
                let headers = response.headers().clone();
                let bytes = response.bytes().await?;
                Ok::<_, reqwest::Error>((status, headers, bytes))
            }
            .await;
            let (status, headers, bytes) = match sent {
                Ok(answer) => answer,
                Err(e) => {
                    if r.retry_safe && retries_left {
                        tokio::time::sleep(backoff(attempt)).await;
                        attempt += 1;
                        continue;
                    }
                    let what = format!("{} {}", r.method, r.path_template);
                    return Err(if e.is_timeout() {
                        let limit = timeout.map(|t| format!(" within {} s", t.as_secs_f64())).unwrap_or_default();
                        Error::Timeout(Box::new(TransportError::new(format!("No answer to {what}{limit}"), e)))
                    } else {
                        Error::Connection(Box::new(TransportError::new(format!("The request to {what} failed: {e}"), e)))
                    });
                }
            };
            self.notice(r, &headers);
            let info = ResponseInfo { status, headers };
            if (200..300).contains(&status) {
                return Ok(RawResponse { info, body: bytes.to_vec() });
            }
            let error = ErrorMeta::from_response(info, &bytes);
            if status == 401
                && !refreshed
                && let (Auth::Provider(provider), Some(rejected)) = (&inner.auth, credential.as_deref())
            {
                // Refused before anything ran, so repeating is safe; it does not use up a retry.
                refreshed = true;
                let renewed = provider
                    .refresh(rejected)
                    .await
                    .map_err(|e| Error::InvalidRequest(format!("the token provider could not refresh: {e}")))?;
                credential = Some(renewed);
                continue;
            }
            let wait = error.retry_after;
            if Self::retryable(r, &error) && retries_left && wait.is_none_or(|w| w <= MAX_RETRY_AFTER) {
                tokio::time::sleep(wait.unwrap_or_else(|| backoff(attempt))).await;
                attempt += 1;
                continue;
            }
            return Err(Error::from_meta(error));
        }
    }

    /// A call answering one resource.
    pub(crate) async fn resource<T: DeserializeOwned>(&self, r: &Request) -> Result<Response<T>> {
        let raw = self.execute(r).await?;
        Ok(Response { resource: decode(&raw.body)?, response_info: raw.info })
    }

    /// A call answering a file: its bytes as received, its name (`Content-Disposition`) and media type.
    /// (Unused by a document without one.)
    #[allow(dead_code)]
    pub(crate) async fn file(&self, r: &Request) -> Result<FileDownload> {
        let raw = self.execute(r).await?;
        Ok(FileDownload::from_raw(raw, r.accept))
    }

    /// A call answering nothing (`204`). (Unused by a document without one.)
    #[allow(dead_code)]
    pub(crate) async fn empty(&self, r: &Request) -> Result<ResponseInfo> {
        Ok(self.execute(r).await?.info)
    }
}

fn deprecation_link(value: &str) -> Option<String> {
    value.split(',').find_map(|part| {
        let (target, params) = part.split_once(';')?;
        let rel = params.split(';').any(|p| {
            let p = p.trim().to_ascii_lowercase();
            p == "rel=\"deprecation\"" || p == "rel=deprecation"
        });
        let target = target.trim();
        (rel && target.starts_with('<') && target.ends_with('>')).then(|| target[1..target.len() - 1].to_string())
    })
}

/// A request to any path of the API, with the client's authentication, headers, idempotency and retries: what the
/// resources do, for an operation this SDK does not know yet (and the `myle get` / `myle post` commands).
///
/// ```no_run
/// # async fn example() -> Result<(), myle::Error> {
/// let myle = myle::Myle::from_env();
/// let answer = myle
///     .request(myle::Method::GET, "/organizations/organization_…/articles")
///     .query("limit", "3")
///     .send()
///     .await?;
/// println!("{}", answer.json()?);
/// # Ok(()) }
/// ```
#[derive(Debug, Clone)]
#[must_use = "a request does nothing until you `.send().await` it"]
pub struct RawRequest {
    core: Core,
    request: Request,
}

impl RawRequest {
    pub(crate) fn new(core: Core, method: Method, path: String) -> Self {
        let path = if path.starts_with('/') { path } else { format!("/{path}") };
        let template = path.split('?').next().unwrap_or_default().to_string();
        let mut request = Request::new("request", method.clone(), &template, path);
        // POST takes an Idempotency-Key everywhere in the API: one is generated, which makes the call retry-safe.
        request.idempotent = method == Method::POST;
        request.retry_safe = matches!(method, Method::GET | Method::PUT | Method::DELETE | Method::POST);
        if method == Method::PATCH {
            request.content_type = Some("application/merge-patch+json");
        }
        Self { core, request }
    }

    /// Names the operation, for the deprecation notice (`listArticles`), and its path template.
    pub fn operation(mut self, operation_id: &'static str, path_template: &str) -> Self {
        self.request.operation_id = operation_id;
        self.request.path_template = path_template.to_string();
        self
    }

    /// A query parameter (repeat it for a list).
    pub fn query(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.request.query.push((name.into(), value.into()));
        self
    }

    /// The JSON body.
    pub fn json(mut self, body: Value) -> Self {
        self.request.body = Some(body);
        self
    }

    /// The body as bytes, sent as they are (a `multipart/form-data` upload the caller encoded): set the `Content-Type`
    /// header, boundary included, with `.header("Content-Type", …)`. The same bytes go out on every retry.
    pub fn raw_body(mut self, body: Vec<u8>) -> Self {
        self.request.raw_body = Some(body);
        self
    }

    /// The body's content type: `application/json`, or `application/merge-patch+json` for a `PATCH`.
    pub fn content_type(mut self, content_type: &'static str) -> Self {
        self.request.content_type = Some(content_type);
        self
    }

    /// Whether to send an `Idempotency-Key` (by default for a `POST`).
    pub fn idempotent(mut self, idempotent: bool) -> Self {
        self.request.idempotent = idempotent;
        self.request.retry_safe = idempotent || matches!(self.request.method, Method::GET | Method::PUT | Method::DELETE);
        self
    }

    /// The `Idempotency-Key` to send, instead of a generated one.
    pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
        self.request.idempotent = true;
        self.request.retry_safe = true;
        self.request.idempotency_key = Some(key.into());
        self
    }

    /// `If-Match`: the call fails with 412 if the resource changed since this version.
    pub fn if_match(mut self, version: impl IfMatch) -> Self {
        self.request.if_match = version.if_match_value();
        self
    }

    /// Whether the call needs the API key (yes by default; public operations do not).
    pub fn authenticated(mut self, authenticated: bool) -> Self {
        self.request.authenticated = authenticated;
        self
    }

    request_options!(request.options);

    /// Sends it; any 2xx answer is returned as it is.
    ///
    /// # Errors
    ///
    /// The [`Error`] of an error answer (after the retries), a connection failure or a timeout.
    pub async fn send(self) -> Result<RawResponse> {
        self.core.execute(&self.request).await
    }
}

/// Sets a query parameter, replacing an earlier value of the same name.
pub(crate) fn set_query(query: &mut Vec<(String, String)>, name: &str, value: String) {
    query.retain(|(n, _)| n != name);
    query.push((name.to_string(), value));
}

/// Fails before sending when a required body member (wire name, Rust name) was not set. (Unused by a document
/// without one.)
#[allow(dead_code)]
pub(crate) fn require_body(operation_id: &str, body: &serde_json::Map<String, Value>, members: &[(&str, &str)]) -> Result<()> {
    match members.iter().find(|(wire, _)| !body.contains_key(*wire)) {
        Some((_, name)) => Err(Error::InvalidRequest(format!("{operation_id}: `{name}` is required"))),
        None => Ok(()),
    }
}

/// Fails before sending when a required query parameter (wire name, Rust name) was not set (no operation of the
/// document has one today).
#[allow(dead_code)]
pub(crate) fn require_query(operation_id: &str, query: &[(String, String)], members: &[(&str, &str)]) -> Result<()> {
    match members.iter().find(|(wire, _)| !query.iter().any(|(n, _)| n == wire)) {
        Some((_, name)) => Err(Error::InvalidRequest(format!("{operation_id}: `{name}` is required"))),
        None => Ok(()),
    }
}
