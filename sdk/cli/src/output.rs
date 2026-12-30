// Copied by sdk/generator from sdk/generator/templates/cli/src/output.rs: edit the template.

//! What the CLI prints. Answers: JSON on stdout, as Stripe prints it — pretty and colored on a terminal, compact
//! in a pipe; `--format jsonl` prints a list's items one per line. Errors: the API's error object on stderr (with
//! `retry_after` when the API sent `Retry-After`). Logs (`--log-level`): stderr, never a token; with an explicit
//! `--format json|jsonl` they are off unless `--log-level` is given, and then JSON lines, so that stderr only ever
//! holds JSON.

use std::io::{IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};

use clap::ValueEnum;
use serde_json::{json, Value};

use crate::invoke::Failure;

/// `--format`'s values: json, jsonl, then the file formats of the commands that answer files (`pdf`, `facturx`).
pub fn format_parser() -> clap::builder::PossibleValuesParser {
    let mut values = vec!["json", "jsonl"];
    values.extend(crate::commands::FILE_FORMATS.iter().copied());
    clap::builder::PossibleValuesParser::new(values)
}

/// How answers print (`--format json|jsonl`; a file format of `--format` prints JSON for anything but its file).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// JSON: pretty on a terminal, compact in a pipe
    Json,
    /// JSON Lines: one JSON value per line, a list's items one by one
    Jsonl,
}

/// `--color`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Color {
    On,
    Off,
    Auto,
}

/// `--log-level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

/// How to print.
pub struct Output {
    pub format: Format,
    /// `--format json|jsonl` was given: a script reads the output (`-i` prints `{status, headers, body}`, logs are
    /// off or JSON lines).
    pub format_explicit: bool,
    pretty: bool,
    color: bool,
    err_pretty: bool,
    err_color: bool,
    level: Level,
    json_logs: bool,
    error_headers: AtomicBool,
    wrote: AtomicBool,
}

/// What the logs need, `Copy` so that a callback can hold it (the deprecation notice).
#[derive(Debug, Clone, Copy)]
pub struct Logger {
    level: Level,
    color: bool,
    json: bool,
}

impl Logger {
    fn log(&self, level: Level, tag: &str, message: &str) {
        if level < self.level {
            return;
        }
        if self.json {
            let name = match level {
                Level::Debug => "debug",
                Level::Info => "info",
                Level::Warn => "warn",
                Level::Error => "error",
            };
            eprintln!("{}", json!({ "level": name, "message": message }));
            return;
        }
        let tag = if self.color && !tag.is_empty() {
            let code = match level {
                Level::Debug => "2",
                Level::Info => "36",
                Level::Warn => "33",
                Level::Error => "31",
            };
            format!("\x1b[{code}m{tag}\x1b[0m")
        } else {
            tag.to_string()
        };
        eprintln!("{tag}{message}");
    }

    pub fn warn(&self, message: &str) {
        self.log(Level::Warn, "warning: ", message);
    }

    pub fn debug(&self, message: &str) {
        self.log(Level::Debug, "[debug] ", message);
    }
}

impl Output {
    /// `level`: `--log-level` when given. Without it, `info`, or `error` when `--format json|jsonl` was given.
    pub fn new(format: Format, format_explicit: bool, color: Color, level: Option<Level>) -> Self {
        let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
        let decide = |tty: bool| match color {
            Color::On => true,
            Color::Off => false,
            Color::Auto => tty && !no_color,
        };
        let (out_tty, err_tty) = (std::io::stdout().is_terminal(), std::io::stderr().is_terminal());
        Self {
            format,
            format_explicit,
            pretty: out_tty,
            color: decide(out_tty),
            err_pretty: err_tty,
            err_color: decide(err_tty),
            level: level.unwrap_or(if format_explicit { Level::Error } else { Level::Info }),
            json_logs: format_explicit,
            error_headers: AtomicBool::new(false),
            wrote: AtomicBool::new(false),
        }
    }

    /// The logs' settings, for a callback.
    pub fn logger(&self) -> Logger {
        Logger { level: self.level, color: self.err_color, json: self.json_logs }
    }

    /// `-i`: an error answer is printed with its status and headers too.
    pub fn show_error_headers(&self, show: bool) {
        self.error_headers.store(show, Ordering::Relaxed);
    }

    fn write_out(&self, text: &str) {
        let mut stdout = std::io::stdout().lock();
        let _ = stdout.write_all(text.as_bytes());
        let _ = stdout.flush();
        self.wrote.store(true, Ordering::Relaxed);
    }

    /// A value: JSON (pretty on a terminal), or one line in `jsonl`.
    pub fn value(&self, value: &Value) {
        self.write_out(&self.render(value));
    }

    /// A value as [`value`](Output::value) prints it, newline included.
    pub fn render(&self, value: &Value) -> String {
        let pretty = self.pretty && self.format == Format::Json;
        render(value, pretty, self.color) + "\n"
    }

    /// The items of a list, one per line (`jsonl`).
    pub fn render_items(&self, items: &[Value]) -> String {
        let mut text = String::new();
        for item in items {
            text.push_str(&render(item, false, self.color));
            text.push('\n');
        }
        text
    }

    /// Plain text on stdout.
    pub fn text(&self, text: &str) {
        self.write_out(text);
    }

    /// `-i`: the status line and the headers, before the body.
    pub fn headers(&self, status: u16, headers: &[(String, String)]) {
        let mut text = format!("HTTP {status}\n");
        for (name, value) in headers {
            text.push_str(&format!("{name}: {value}\n"));
        }
        text.push('\n');
        self.write_out(&text);
    }

    pub fn debug(&self, message: &str) {
        self.logger().log(Level::Debug, "[debug] ", message);
    }

    /// What a person reads (login messages): stderr, so that stdout stays JSON.
    pub fn info(&self, message: &str) {
        self.logger().log(Level::Info, "", message);
    }

    pub fn warn(&self, message: &str) {
        self.logger().log(Level::Warn, "warning: ", message);
    }

    /// An error: the API's error object as received, else `{code, context, error, request_id}` made the same way.
    /// With `-i`, the answer's status and headers first (text), or `{status, headers, body}` with `--format json`.
    pub fn failure(&self, failure: &Failure) {
        let mut value = failure.envelope();
        if self.error_headers.load(Ordering::Relaxed)
            && let Failure::Sdk(error) | Failure::Hinted { error, .. } = failure
            && let Some(meta) = error.api_error()
        {
            let info = myle::ResponseInfo { status: meta.status, headers: meta.headers.clone() };
            if self.format_explicit && self.format == Format::Json {
                value = crate::invoke::enveloped(&info, value);
            } else {
                let mut head = format!("HTTP {}\n", meta.status);
                for (name, v) in crate::invoke::header_pairs(&info) {
                    head.push_str(&format!("{name}: {v}\n"));
                }
                eprintln!("{head}");
            }
        }
        let text = render(&value, self.err_pretty, false);
        let text = if self.err_color { format!("\x1b[31m{text}\x1b[0m") } else { text };
        let mut stderr = std::io::stderr().lock();
        let _ = writeln!(stderr, "{text}");
    }
}

impl Failure {
    /// The error as Stripe prints it: the error object, JSON; with `hint` when the CLI knows more (an organization
    /// out of a login's authorization).
    pub fn envelope(&self) -> Value {
        match self {
            Failure::Local { code, message } => json!({ "code": code, "context": {}, "error": message, "request_id": null }),
            Failure::Hinted { error, hint } => {
                let mut value = sdk_envelope(error);
                if let Some(object) = value.as_object_mut() {
                    object.insert("hint".into(), json!(hint));
                }
                value
            }
            Failure::Sdk(error) => sdk_envelope(error),
        }
    }
}

fn sdk_envelope(error: &myle::Error) -> Value {
    match error.api_error() {
        Some(meta) => {
            let mut value = if meta.body.get("code").is_some() {
                meta.body.clone()
            } else {
                json!({
                    "code": if meta.code.is_empty() { format!("http.{}", meta.status) } else { meta.code.clone() },
                    "context": meta.raw_context,
                    "error": meta.message,
                    "request_id": meta.request_id,
                })
            };
            // How long to wait before trying again (a final 429, a 503): `Retry-After`, in whole seconds.
            if let (Some(wait), Some(object)) = (meta.retry_after, value.as_object_mut()) {
                object.insert("retry_after".into(), json!(wait.as_secs_f64().ceil() as u64));
            }
            value
        }
        None => {
            let code = match error {
                myle::Error::Connection(_) => "cli.connection-failed",
                myle::Error::Timeout(_) => "cli.timeout",
                myle::Error::Decode { .. } => "cli.unreadable-answer",
                _ => "cli.invalid-request",
            };
            json!({ "code": code, "context": {}, "error": error.to_string(), "request_id": null })
        }
    }
}

/// JSON, pretty (two spaces, as `serde_json`'s) or compact, colored or not.
pub fn render(value: &Value, pretty: bool, color: bool) -> String {
    let mut out = String::new();
    write_value(value, pretty, color, 0, &mut out);
    out
}

fn paint(text: &str, code: &str, color: bool, out: &mut String) {
    if color {
        out.push_str(&format!("\x1b[{code}m{text}\x1b[0m"));
    } else {
        out.push_str(text);
    }
}

fn write_value(value: &Value, pretty: bool, color: bool, depth: usize, out: &mut String) {
    let quote = |s: &str| serde_json::to_string(s).unwrap_or_default();
    let indent = |d: usize, out: &mut String| {
        if pretty {
            out.push('\n');
            out.push_str(&"  ".repeat(d));
        }
    };
    match value {
        Value::Null => paint("null", "2", color, out),
        Value::Bool(b) => paint(&b.to_string(), "33", color, out),
        Value::Number(n) => paint(&n.to_string(), "33", color, out),
        Value::String(s) => paint(&quote(s), "32", color, out),
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent(depth + 1, out);
                write_value(item, pretty, color, depth + 1, out);
            }
            indent(depth, out);
            out.push(']');
        }
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (key, item)) in map.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                indent(depth + 1, out);
                paint(&quote(key), "34", color, out);
                out.push_str(if pretty { ": " } else { ":" });
                write_value(item, pretty, color, depth + 1, out);
            }
            indent(depth, out);
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pretty_and_compact_are_serde_json_s() {
        let v = json!({"b": [1, {"x": null}], "a": "é\"", "e": {}, "f": []});
        assert_eq!(render(&v, true, false), serde_json::to_string_pretty(&v).unwrap());
        assert_eq!(render(&v, false, false), serde_json::to_string(&v).unwrap());
        assert!(render(&v, false, true).contains("\x1b[34m\"b\"\x1b[0m"));
    }
}
