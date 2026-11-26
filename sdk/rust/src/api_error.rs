// Copied by sdk/generator from sdk/generator/templates/rust/src/api_error.rs: edit the template.

//! What every error answer of the API carries (`{code, context, error, request_id}` plus the HTTP status and
//! headers), and the network failures. The [`Error`](crate::Error) enum, one variant per error code, is in
//! `error.rs`.

use std::fmt;
use std::ops::Deref;
use std::time::{Duration, SystemTime};

use reqwest::header::HeaderMap;
use serde_json::{Map, Value};

use crate::transport::ResponseInfo;
use crate::error::StatusClass;

/// An error answer of the API, whatever its code.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ErrorMeta {
    /// The HTTP status.
    pub status: u16,
    /// The error code, stable: `core.not-found`, `products.barcode.duplicate`… (empty when the body had none).
    pub code: String,
    /// The human sentence, French or English after `Accept-Language`: show it, never parse it.
    pub message: String,
    /// The request's id in Myle's logs (`request_id`, else `Myle-Request-Id`): what support asks for.
    pub request_id: Option<String>,
    /// `Retry-After`, when the answer sent one.
    pub retry_after: Option<Duration>,
    /// The response headers.
    pub headers: HeaderMap,
    /// `context` as received (an object, `{}` when empty).
    pub raw_context: Value,
    /// The whole body as received (the error envelope, or the text of a body that is not JSON).
    pub body: Value,
}

impl ErrorMeta {
    pub(crate) fn from_response(info: ResponseInfo, bytes: &[u8]) -> Self {
        let parsed: Option<Value> = serde_json::from_slice(bytes).ok();
        let envelope = parsed.as_ref().and_then(Value::as_object);
        let text = |name: &str| envelope.and_then(|e| e.get(name)).and_then(Value::as_str).map(str::to_string);
        let raw_text = String::from_utf8_lossy(&bytes[..bytes.len().min(500)]).into_owned();
        let message = text("error").unwrap_or_else(|| raw_text.clone());
        let header_request_id = info.request_id().map(str::to_string);
        let retry_after = info.headers.get("retry-after").and_then(|v| v.to_str().ok()).and_then(parse_retry_after);
        Self {
            status: info.status,
            code: text("code").unwrap_or_default(),
            message: if message.is_empty() { format!("HTTP {}", info.status) } else { message },
            request_id: text("request_id").or(header_request_id),
            retry_after,
            raw_context: envelope
                .and_then(|e| e.get("context"))
                .filter(|c| c.is_object())
                .cloned()
                .unwrap_or_else(|| Value::Object(Map::new())),
            body: parsed.unwrap_or(Value::String(raw_text)),
            headers: info.headers,
        }
    }

    /// The class of its HTTP status: `Conflict`, `NotFound`…
    pub fn status_class(&self) -> StatusClass {
        StatusClass::from_status(self.status)
    }
}

/// `Retry-After` as a duration: a number of seconds or an HTTP date.
pub(crate) fn parse_retry_after(value: &str) -> Option<Duration> {
    if let Ok(seconds) = value.trim().parse::<f64>() {
        return Some(Duration::from_secs_f64(seconds.max(0.0)));
    }
    let when = httpdate::parse_http_date(value.trim()).ok()?;
    Some(when.duration_since(SystemTime::now()).unwrap_or(Duration::ZERO))
}

/// An error answer with its context typed by its code (`ApiError<CoreNotFoundContext>`), or kept as a JSON object
/// for the codes whose context is empty. Dereferences to [`ErrorMeta`]: `e.request_id`, `e.message`…
#[derive(Debug, Clone)]
pub struct ApiError<C = Map<String, Value>> {
    /// `context`, typed by the code.
    pub context: C,
    /// Status, code, message, request id, headers.
    pub meta: ErrorMeta,
}

impl<C> Deref for ApiError<C> {
    type Target = ErrorMeta;

    fn deref(&self) -> &ErrorMeta {
        &self.meta
    }
}

impl<C> fmt::Display for ApiError<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}: {}", self.meta.status, self.meta.code, self.meta.message)?;
        if let Some(id) = &self.meta.request_id {
            write!(f, " (request {id})")?;
        }
        Ok(())
    }
}

/// No answer: the connection failed or the time ran out.
#[derive(Debug)]
pub struct TransportError {
    message: String,
    source: reqwest::Error,
}

impl TransportError {
    pub(crate) fn new(message: String, source: reqwest::Error) -> Self {
        Self { message, source }
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for TransportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}
