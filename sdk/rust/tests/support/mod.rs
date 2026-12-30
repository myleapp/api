// Copied by sdk/generator from sdk/generator/templates/rust/tests/support/mod.rs: edit the template.

//! A local mock of the Myle API for the tests: an HTTP/1.1 server on 127.0.0.1 (standard library only, a thread
//! per connection) that records what it receives and answers with a handler — by default the success fixture of
//! the operation whose path template matches (`tests/fixtures/examples.json`, generated from the document's
//! examples). No network, no running API.
#![allow(dead_code)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::Value;

/// The fixtures: every operation with its request, success answer and declared errors.
pub fn fixtures() -> &'static Value {
    static FIXTURES: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    FIXTURES.get_or_init(|| {
        serde_json::from_str(include_str!("../fixtures/examples.json")).expect("tests/fixtures/examples.json")
    })
}

/// The fixture of one operation.
pub fn operation(id: &str) -> &'static Value {
    fixtures()["operations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap_or_else(|| panic!("no fixture for {id}"))
}

/// The fixture of one file method (`getInvoicePdf`): the bytes it is answered, base64.
pub fn file(id: &str) -> &'static Value {
    fixtures()["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap_or_else(|| panic!("no file fixture for {id}"))
}

/// Standard base64 (the fixtures' file bodies), padding optional.
pub fn base64_decode(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {c}"),
    };
    let digits: Vec<u8> = text.bytes().filter(|c| *c != b'=').map(value).collect();
    let mut out = Vec::new();
    for chunk in digits.chunks(4) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, d)| n | (u32::from(*d) << (18 - 6 * i)));
        out.extend(n.to_be_bytes()[1..chunk.len()].iter());
    }
    out
}

/// The concrete path of an operation's fixture: its template with the fixture's path parameters.
pub fn concrete_path(op: &Value) -> String {
    let mut path = op["path"].as_str().unwrap().to_string();
    for (name, value) in op["request"]["pathParams"].as_object().unwrap() {
        path = path.replace(&format!("{{{name}}}"), value.as_str().unwrap());
    }
    path
}

/// One request as the mock received it.
#[derive(Debug, Clone)]
pub struct Received {
    pub method: String,
    /// The path, percent-encoded as sent, without the query.
    pub path: String,
    /// The query string, as sent (no `?`).
    pub query: String,
    /// Header names in lowercase.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Received {
    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers.iter().find(|(n, _)| *n == name).map(|(_, v)| v.as_str())
    }

    pub fn json(&self) -> Value {
        if self.body.is_empty() { Value::Null } else { serde_json::from_slice(&self.body).expect("a JSON body") }
    }

    /// The query parameters, decoded, in order.
    pub fn query_pairs(&self) -> Vec<(String, String)> {
        self.query
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let (k, v) = p.split_once('=').unwrap_or((p, ""));
                (decode(k), decode(v))
            })
            .collect()
    }
}

fn decode(s: &str) -> String {
    let bytes = s.replace('+', " ").into_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"), 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What the mock answers.
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Wait this long before answering (timeouts).
    pub delay: Option<Duration>,
    /// Close the connection without answering (connection errors).
    pub drop: bool,
}

impl Reply {
    pub fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: serde_json::to_vec(body).unwrap(),
            delay: None,
            drop: false,
        }
    }

    /// Bytes, with their media type (a file answer).
    pub fn bytes(status: u16, content_type: &str, body: Vec<u8>) -> Self {
        Self { status, headers: vec![("Content-Type".into(), content_type.into())], body, delay: None, drop: false }
    }

    pub fn empty(status: u16) -> Self {
        Self { status, headers: Vec::new(), body: Vec::new(), delay: None, drop: false }
    }

    pub fn dropped() -> Self {
        Self { drop: true, ..Self::empty(500) }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn delayed(mut self, delay: Duration) -> Self {
        self.delay = Some(delay);
        self
    }

    /// The error envelope of a code.
    pub fn error(status: u16, code: &str, context: Value) -> Self {
        let body = serde_json::json!({
            "code": code,
            "context": context,
            "error": format!("The error {code}."),
            "request_id": fixtures()["requestId"],
        });
        Self::json(status, &body)
    }
}

type Handler = Box<dyn FnMut(&Received, usize) -> Reply + Send>;

struct State {
    received: Vec<Received>,
    handler: Handler,
}

/// The mock server; it stops with the last clone of it: hundreds of tests in one process would otherwise keep as many
/// listening sockets, and run out of file descriptors (`ulimit -n` is often 1024).
#[derive(Clone)]
pub struct MockServer {
    pub base_url: String,
    state: Arc<Mutex<State>>,
    _listening: Arc<Listening>,
}

/// Closes the listening socket when dropped: the flag, then a connection that wakes the accepting thread.
struct Listening {
    address: std::net::SocketAddr,
    stopped: Arc<AtomicBool>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.address);
    }
}

/// The success fixture of the operation whose path template and method match the request (literal segments win
/// over parameters: `/articles/tags` before `/articles/{articleId}`).
pub fn fixture_reply(r: &Received) -> Reply {
    for f in fixtures()["files"].as_array().unwrap() {
        if f["method"] == r.method.as_str() && concrete_path(f) == r.path && r.header("accept") == f["accept"].as_str() {
            let success = &f["success"];
            let mut reply = Reply::empty(success["status"].as_u64().unwrap() as u16);
            reply.body = base64_decode(success["base64"].as_str().unwrap());
            for (name, value) in success["headers"].as_object().unwrap() {
                reply = reply.header(name, value.as_str().unwrap());
            }
            return reply.header("Myle-Request-Id", fixtures()["requestId"].as_str().unwrap());
        }
    }
    let segments: Vec<&str> = r.path.split('/').filter(|s| !s.is_empty()).collect();
    let mut best: Option<(usize, &Value)> = None;
    for op in fixtures()["operations"].as_array().unwrap() {
        if op["method"] != r.method.as_str() {
            continue;
        }
        let template: Vec<&str> = op["path"].as_str().unwrap().split('/').filter(|s| !s.is_empty()).collect();
        if template.len() != segments.len() {
            continue;
        }
        let mut literal = 0;
        let matches = template.iter().zip(&segments).all(|(t, s)| {
            if t.starts_with('{') {
                true
            } else {
                literal += 1;
                t == s
            }
        });
        if matches && best.is_none_or(|(n, _)| literal > n) {
            best = Some((literal, op));
        }
    }
    let Some((_, op)) = best else {
        return Reply::error(404, "core.not-found", serde_json::json!({"kind": "route", "name": r.path}));
    };
    let success = &op["success"];
    let mut reply = match success.get("body") {
        Some(body) => Reply::json(success["status"].as_u64().unwrap() as u16, body),
        None => Reply::empty(success["status"].as_u64().unwrap() as u16),
    };
    for (name, value) in success["headers"].as_object().unwrap() {
        reply = reply.header(name, value.as_str().unwrap());
    }
    reply.header("Myle-Request-Id", fixtures()["requestId"].as_str().unwrap())
}

impl MockServer {
    /// A server answering every request with its operation's success fixture.
    pub fn start() -> Self {
        Self::with(|r, _| fixture_reply(r))
    }

    /// A server answering with `handler(request, index of the request)`.
    pub fn with(handler: impl FnMut(&Received, usize) -> Reply + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind 127.0.0.1");
        let address = listener.local_addr().unwrap();
        let base_url = format!("http://{address}");
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let state = Arc::new(Mutex::new(State { received: Vec::new(), handler: Box::new(handler) }));
        let shared = state.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let shared = shared.clone();
                thread::spawn(move || serve(stream, &shared));
            }
        });
        Self { base_url, state, _listening: Arc::new(Listening { address, stopped }) }
    }

    /// Replaces the handler.
    pub fn on(&self, handler: impl FnMut(&Received, usize) -> Reply + Send + 'static) {
        self.state.lock().unwrap().handler = Box::new(handler);
    }

    /// What it received so far.
    pub fn received(&self) -> Vec<Received> {
        self.state.lock().unwrap().received.clone()
    }

    pub fn clear(&self) {
        self.state.lock().unwrap().received.clear();
    }
}

fn serve(mut stream: TcpStream, state: &Arc<Mutex<State>>) {
    let Ok(clone) = stream.try_clone() else { return };
    let mut reader = BufReader::new(clone);
    let mut line = String::new();
    if reader.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or_default().to_string();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((name, value)) = h.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let length: usize = headers.iter().find(|(n, _)| n == "content-length").and_then(|(_, v)| v.parse().ok()).unwrap_or(0);
    let mut body = vec![0; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }
    let (path, query) = target.split_once('?').map_or((target.clone(), String::new()), |(p, q)| (p.into(), q.into()));
    let received = Received { method, path, query, headers, body };
    let reply = {
        let mut st = state.lock().unwrap();
        st.received.push(received.clone());
        let index = st.received.len() - 1;
        (st.handler)(&received, index)
    };
    if let Some(delay) = reply.delay {
        thread::sleep(delay);
    }
    if reply.drop {
        let _ = stream.shutdown(std::net::Shutdown::Both);
        return;
    }
    let mut head = format!("HTTP/1.1 {} Mock\r\nContent-Length: {}\r\nConnection: close\r\n", reply.status, reply.body.len());
    for (name, value) in &reply.headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply.body);
    let _ = stream.flush();
}
