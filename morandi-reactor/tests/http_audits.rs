//! Loopback (`127.0.0.1:0`) end-to-end protocol audit tests for GraphQL over HTTP,
//! `graphql-transport-ws`, and distinct-mode GraphQL over SSE, each run on tokio and on smol.

use std::{
  future::Future,
  net::{SocketAddr, TcpListener as StdTcpListener},
  sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering},
  },
  thread,
  time::Duration,
};

use futures_channel::oneshot;
use futures_util::{
  future::{pending, ready},
  stream::{iter, unfold},
};
use morandi_compiler::schema::Schema;
use morandi_parser::graphql::{Syntactic, ast::InputValue};
use morandi_reactor::{
  Answer, App, AsyncHandler, AuthInput, AuthRequest, Authorized, BoxFuture, Bytes, Denial, FieldCx,
  FieldError, FieldRequest, Options, Owned, RequestContext, Server, SourceAnswer, SourceCx,
  SourceField, Uploads,
  graphql_http_proto::{self, ClassConfig, Principal, SchemaClass, SchemaSet},
  morandi_proto::{
    ArgumentSourceRef, Leaf,
    coerce::{Build, Input, Literal, Refusal},
    json::{self, Value as JsonValue},
    session::Space,
  },
  shutdown,
};
use tokio::{
  io::{AsyncReadExt as _, AsyncWriteExt as _},
  net::TcpStream,
  time::{sleep, timeout},
};

const SDL: &str = "\
  type Query { \
    hello: String \
    echo(text: String!): String \
    slow: String \
    failField: String \
    sources: Int \
  } \
  type Mutation { \
    write(v: Int!): Int \
  } \
  type Subscription { \
    ticks(n: Int!): Int \
    hold: Int \
  }";

const LONG: Duration = Duration::from_secs(15);

enum AuditApp {}

impl App for AuditApp {
  type Value = Value;
  type Space = Store;
  type Principal = Visitor;
  type Peer = SocketAddr;
}

#[derive(Clone, Debug)]
enum Value {
  Null,
  Int(i32),
  Text(String),
}

struct Store;

impl Build for Store {
  type Value = Value;

  fn null(&mut self) -> Value {
    Value::Null
  }

  fn int(&mut self, v: i32) -> Value {
    Value::Int(v)
  }

  fn float(&mut self, _: f64) -> Value {
    Value::Null
  }

  fn string(&mut self, v: &str) -> Value {
    Value::Text(v.to_owned())
  }

  fn boolean(&mut self, _: bool) -> Value {
    Value::Null
  }

  fn enum_value(&mut self, v: &str) -> Value {
    Value::Text(v.to_owned())
  }

  fn list(&mut self, _: Vec<Value>) -> Value {
    Value::Null
  }

  fn object(&mut self, _: Vec<(&str, Value)>) -> Value {
    Value::Null
  }

  fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<Value, Refusal> {
    Err(Refusal::new("no custom scalar"))
  }

  fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<Value, Refusal> {
    Err(Refusal::new("no custom scalar"))
  }
}

impl Space for Store {
  fn is_null(&self, value: &Value) -> bool {
    matches!(value, Value::Null)
  }

  fn as_bool(&self, _: &Value) -> Option<bool> {
    None
  }

  fn as_str<'a>(&'a self, value: &'a Value) -> Option<&'a str> {
    match value {
      Value::Text(s) => Some(s),
      _ => None,
    }
  }

  fn list_len(&self, _: &Value) -> Option<usize> {
    None
  }

  fn list_item(&mut self, _: &Value, _: usize) -> Value {
    Value::Null
  }

  fn type_name<'a>(&'a self, _: &'a Value) -> Option<&'a str> {
    None
  }

  fn coerce_leaf(&mut self, value: Value, _: Leaf<'_>) -> Option<Value> {
    Some(value)
  }

  fn write_leaf<W: std::fmt::Write>(
    &self,
    value: &Value,
    json: &mut json::Json<W>,
  ) -> Result<(), json::Error> {
    match value {
      Value::Null => json.null(),
      Value::Int(v) => json.int_leaf(i64::from(*v)),
      Value::Text(s) => json.string(s),
    }
  }
}

#[derive(Clone)]
struct Visitor {
  class: SchemaClass,
}

impl Principal for Visitor {
  fn class(&self) -> SchemaClass {
    self.class
  }

  fn share_key(&self) -> &[u8] {
    b"audit"
  }
}

struct Alive(Arc<AtomicU32>);

impl Alive {
  fn new(counter: &Arc<AtomicU32>) -> Self {
    counter.fetch_add(1, Ordering::SeqCst);
    Self(Arc::clone(counter))
  }
}

impl Drop for Alive {
  fn drop(&mut self) {
    self.0.fetch_sub(1, Ordering::SeqCst);
  }
}

#[derive(Clone)]
struct AuditHandler {
  class: SchemaClass,
  sources: Arc<AtomicU32>,
  slow_dropped: Arc<AtomicU32>,
  slow_tx: Arc<Mutex<Option<oneshot::Sender<String>>>>,
}

impl AuditHandler {
  fn new(class: SchemaClass) -> Self {
    Self {
      class,
      sources: Arc::new(AtomicU32::new(0)),
      slow_dropped: Arc::new(AtomicU32::new(0)),
      slow_tx: Arc::new(Mutex::new(None)),
    }
  }

  fn active_sources(&self) -> u32 {
    self.sources.load(Ordering::SeqCst)
  }

  fn slow_is_waiting(&self) -> bool {
    self.slow_tx.lock().unwrap().is_some()
  }

  fn slow_dropped_count(&self) -> u32 {
    self.slow_dropped.load(Ordering::SeqCst)
  }

  fn answer_slow(&self, value: &str) {
    if let Some(tx) = self.slow_tx.lock().unwrap().take() {
      let _ = tx.send(value.to_owned());
    }
  }
}

fn int_arg(field: &FieldRequest<'_, 'static, Bytes, Value, Owned<Bytes>>, name: &str) -> i32 {
  let arg = field
    .arguments()
    .iter()
    .find(|a| a.name() == name)
    .expect("argument present");
  match arg.source() {
    ArgumentSourceRef::Literal(lit) => match &*lit {
      InputValue::Int(n) => core::str::from_utf8(n.source()).unwrap().parse().unwrap(),
      other => panic!("expected Int literal, got {other:?}"),
    },
    ArgumentSourceRef::Variable(var) => match var.value() {
      Value::Int(n) => *n,
      other => panic!("expected Int variable, got {other:?}"),
    },
    _ => panic!("unexpected argument source"),
  }
}

fn string_arg(field: &FieldRequest<'_, 'static, Bytes, Value, Owned<Bytes>>, name: &str) -> String {
  let arg = field
    .arguments()
    .iter()
    .find(|a| a.name() == name)
    .expect("argument present");
  match arg.source() {
    ArgumentSourceRef::Literal(lit) => match &*lit {
      InputValue::String(s) => core::str::from_utf8(s.source())
        .unwrap()
        .trim_matches('"')
        .to_owned(),
      other => panic!("expected String literal, got {other:?}"),
    },
    ArgumentSourceRef::Variable(var) => match var.value() {
      Value::Text(s) => s.clone(),
      other => panic!("expected String variable, got {other:?}"),
    },
    _ => panic!("unexpected argument source"),
  }
}

fn source_int_arg(field: &SourceField<'_, 'static, Bytes, Value, Owned<Bytes>>, name: &str) -> i32 {
  let arg = field
    .arguments()
    .iter()
    .find(|a| a.name() == name)
    .expect("source argument present");
  match arg.source() {
    ArgumentSourceRef::Literal(lit) => match &*lit {
      InputValue::Int(n) => core::str::from_utf8(n.source()).unwrap().parse().unwrap(),
      other => panic!("expected Int literal, got {other:?}"),
    },
    ArgumentSourceRef::Variable(var) => match var.value() {
      Value::Int(n) => *n,
      other => panic!("expected Int variable, got {other:?}"),
    },
    _ => panic!("unexpected source argument"),
  }
}

struct DropCounter(Arc<AtomicU32>);

impl Drop for DropCounter {
  fn drop(&mut self) {
    self.0.fetch_add(1, Ordering::SeqCst);
  }
}

impl AsyncHandler<AuditApp> for AuditHandler {
  fn begin(&self, _: &RequestContext<AuditApp>, _: &Uploads) -> (Store, Value) {
    (Store, Value::Null)
  }

  fn field(
    &self,
    _: &mut FieldCx<'_, Bytes, Store, RequestContext<AuditApp>>,
    field: &FieldRequest<'_, 'static, Bytes, Value, Owned<Bytes>>,
  ) -> Answer<Value> {
    match field.name() {
      "hello" => Answer::Now(Ok(Value::Text("world".to_owned()))),
      "echo" => Answer::Now(Ok(Value::Text(string_arg(field, "text")))),
      "failField" => Answer::Now(Err(FieldError::new("field boom"))),
      "sources" => Answer::Now(Ok(Value::Int(
        i32::try_from(self.active_sources()).unwrap(),
      ))),
      "write" => Answer::Now(Ok(Value::Int(int_arg(field, "v")))),
      "ticks" | "hold" => Answer::Now(Ok(field.parent_value().clone())),
      "slow" => {
        let (tx, rx) = oneshot::channel();
        *self.slow_tx.lock().unwrap() = Some(tx);
        let dropped = Arc::clone(&self.slow_dropped);
        Answer::Later(Box::pin(async move {
          let _guard = DropCounter(dropped);
          match rx.await {
            Ok(text) => Ok(Value::Text(text)),
            Err(_) => Ok(Value::Null),
          }
        }))
      }
      other => panic!("unexpected field {other}"),
    }
  }

  fn source(
    &self,
    _: &mut SourceCx<'_, Bytes, Store, RequestContext<AuditApp>>,
    field: &SourceField<'_, 'static, Bytes, Value, Owned<Bytes>>,
  ) -> SourceAnswer<Value> {
    match field.name() {
      "ticks" => {
        let count = source_int_arg(field, "n");
        let items: Vec<Result<Value, FieldError<Value>>> =
          (1..=count).map(|i| Ok(Value::Int(i))).collect();
        SourceAnswer::Now(Ok(Box::pin(iter(items))))
      }
      "hold" => {
        let alive = Alive::new(&self.sources);
        let stream = unfold((0_i32, alive), |(step, alive)| async move {
          if step == 0 {
            Some((Ok(Value::Int(1)), (1, alive)))
          } else {
            let _: () = pending().await;
            unreachable!()
          }
        });
        SourceAnswer::Now(Ok(Box::pin(stream)))
      }
      other => panic!("unexpected source {other}"),
    }
  }

  fn authenticate(
    &self,
    request: AuthRequest,
  ) -> BoxFuture<'static, Result<Authorized<Visitor>, Denial>> {
    let denied = match request.input {
      AuthInput::Http { credential, .. } => credential.as_deref() == Some(b"deny"),
      AuthInput::WsInit {
        credential,
        payload,
        ..
      } => {
        let in_payload = match payload.get() {
          Some(JsonValue::Object(mut members)) => members.any(|(name, value)| {
            name == "authorization" && matches!(value, JsonValue::String("deny"))
          }),
          _ => false,
        };
        credential.as_deref() == Some(b"deny") || in_payload
      }
      _ => true,
    };
    if denied {
      Box::pin(ready(Err(Denial::Forbidden)))
    } else {
      Box::pin(ready(Ok(Authorized::new(Visitor { class: self.class }))))
    }
  }
}

#[derive(Clone, Copy)]
enum On {
  Tokio,
  Smol,
}

macro_rules! on_each {
  ($($row:ident),+ $(,)?) => {
    mod on_tokio {
      $(#[test] fn $row() { super::$row(super::On::Tokio); })+
    }
    mod on_smol {
      $(#[test] fn $row() { super::$row(super::On::Smol); })+
    }
  };
}

on_each! {
  http_audit_post_and_get_negotiation_and_utf8,
  http_audit_status_codes_methods_and_auth,
  ws_audit_handshake_auth_timeout_and_protocol_closes,
  ws_audit_ping_multiplexing_cancel_duplicate_and_validation,
  sse_audit_distinct_queries_subscriptions_and_disconnect_cancel,
  sse_audit_validation_errors_auth_denial_and_get_mutation,
}

fn serves<F, Fut>(on: On, options: Options, clients: F)
where
  F: FnOnce(SocketAddr, AuditHandler) -> Fut,
  Fut: Future<Output = ()>,
{
  let parsed = Syntactic::new().type_system_document(SDL, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let mut set = SchemaSet::new();
  let class = set.insert(ClassConfig::new(schema));
  let schemas = Arc::new(set);
  let handler = AuditHandler::new(class);

  let listener = StdTcpListener::bind("127.0.0.1:0").unwrap();
  listener.set_nonblocking(true).unwrap();
  let addr = listener.local_addr().unwrap();
  let resolved = options.resolve().unwrap();
  let server = Server::<AuditApp, AuditHandler>::new(resolved, schemas, handler.clone());
  let memory = server.memory();
  let (trigger, stop) = shutdown();
  let server_thread = thread::spawn(move || match on {
    On::Tokio => {
      let runtime = tokio::runtime::Runtime::new().unwrap();
      runtime.block_on(async {
        let listener = tokio::net::TcpListener::from_std(listener).unwrap();
        let listener = morandi_reactor::agnostic_net::tokio::TcpListener::from(listener);
        server.serve(listener, stop).await
      })
    }
    On::Smol => smol::block_on(async {
      let listener = smol::net::TcpListener::try_from(listener).unwrap();
      let listener = morandi_reactor::agnostic_net::smol::TcpListener::from(listener);
      server.serve(listener, stop).await
    }),
  });

  let client_rt = tokio::runtime::Builder::new_current_thread()
    .enable_all()
    .build()
    .unwrap();
  client_rt.block_on(clients(addr, handler));

  trigger.trigger(Duration::from_secs(2));
  server_thread.join().unwrap().unwrap();
  assert_eq!((memory.used(), memory.waiting()), (0, 0));
}

async fn within<T>(label: &str, fut: impl Future<Output = T>) -> T {
  timeout(LONG, fut)
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for {label}"))
}

async fn until(label: &str, pred: impl Fn() -> bool) {
  within(label, async {
    while !pred() {
      sleep(Duration::from_millis(5)).await;
    }
  })
  .await;
}

struct HttpResponse {
  status: u16,
  headers: Vec<(String, String)>,
  body: String,
}

impl HttpResponse {
  fn header(&self, name: &str) -> Option<&str> {
    self
      .headers
      .iter()
      .find(|(k, _)| k.eq_ignore_ascii_case(name))
      .map(|(_, v)| v.as_str())
  }
}

async fn send_http(addr: SocketAddr, raw_request: &str) -> HttpResponse {
  let mut stream = within("tcp connect", TcpStream::connect(addr))
    .await
    .unwrap();
  stream.write_all(raw_request.as_bytes()).await.unwrap();
  stream.flush().await.unwrap();
  read_http_response(&mut stream).await
}

async fn read_http_head(stream: &mut TcpStream) -> (u16, Vec<(String, String)>, Vec<u8>) {
  let mut buf = Vec::new();
  let head_end = within("http head", async {
    let mut chunk = [0_u8; 1024];
    loop {
      if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return pos;
      }
      let n = stream.read(&mut chunk).await.unwrap();
      assert!(
        n > 0,
        "unexpected EOF reading HTTP head: {:?}",
        String::from_utf8_lossy(&buf)
      );
      buf.extend_from_slice(&chunk[..n]);
    }
  })
  .await;

  let head_str = std::str::from_utf8(&buf[..head_end]).unwrap();
  let mut lines = head_str.split("\r\n");
  let status_line = lines.next().unwrap();
  let status: u16 = status_line
    .split_whitespace()
    .nth(1)
    .unwrap()
    .parse()
    .unwrap();
  let mut headers = Vec::new();
  for line in lines {
    if let Some((k, v)) = line.split_once(':') {
      headers.push((k.trim().to_owned(), v.trim().to_owned()));
    }
  }
  let rest = buf[head_end + 4..].to_vec();
  (status, headers, rest)
}

async fn read_http_response(stream: &mut TcpStream) -> HttpResponse {
  let (status, headers, mut rest) = read_http_head(stream).await;
  let content_length = headers
    .iter()
    .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
    .and_then(|(_, v)| v.parse::<usize>().ok());

  let body_bytes = if let Some(len) = content_length {
    within("http body", async {
      while rest.len() < len {
        let mut chunk = vec![0_u8; len - rest.len()];
        let n = stream.read(&mut chunk).await.unwrap();
        assert!(n > 0, "unexpected EOF reading Content-Length body");
        rest.extend_from_slice(&chunk[..n]);
      }
    })
    .await;
    rest.truncate(len);
    rest
  } else {
    let mut all = rest;
    within("http body eof", stream.read_to_end(&mut all))
      .await
      .unwrap();
    all
  };

  HttpResponse {
    status,
    headers,
    body: String::from_utf8(body_bytes).unwrap(),
  }
}

async fn read_chunked_sse(stream: &mut TcpStream, initial: Vec<u8>) -> String {
  let mut raw = initial;
  let mut decoded = String::new();
  within("chunked SSE stream", async {
    loop {
      while !raw.windows(2).any(|w| w == b"\r\n") {
        let mut buf = [0_u8; 512];
        let n = stream.read(&mut buf).await.unwrap();
        assert!(n > 0, "unexpected EOF in chunk size");
        raw.extend_from_slice(&buf[..n]);
      }
      let crlf = raw.windows(2).position(|w| w == b"\r\n").unwrap();
      let size =
        usize::from_str_radix(std::str::from_utf8(&raw[..crlf]).unwrap().trim(), 16).unwrap();
      raw.drain(..crlf + 2);
      while raw.len() < size + 2 {
        let mut buf = [0_u8; 512];
        let n = stream.read(&mut buf).await.unwrap();
        assert!(n > 0, "unexpected EOF in chunk payload");
        raw.extend_from_slice(&buf[..n]);
      }
      if size == 0 {
        break;
      }
      decoded.push_str(std::str::from_utf8(&raw[..size]).unwrap());
      raw.drain(..size + 2);
    }
  })
  .await;
  decoded
}

fn post_raw(headers: &[&str], body: &str) -> String {
  let mut req = format!(
    "POST /graphql HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: {}\r\n",
    body.len()
  );
  for h in headers {
    req.push_str(h);
    req.push_str("\r\n");
  }
  req.push_str("\r\n");
  req.push_str(body);
  req
}

fn get_raw(target: &str, headers: &[&str]) -> String {
  let mut req = format!("GET {target} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
  for h in headers {
    req.push_str(h);
    req.push_str("\r\n");
  }
  req.push_str("\r\n");
  req
}

/// Minimal RFC 6455 masked client connection for `graphql-transport-ws` loopback tests.
struct WsClient {
  stream: TcpStream,
  buf: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
enum WsFrame {
  Text(String),
  Close(u16, String),
}

impl WsClient {
  async fn connect(addr: SocketAddr, subprotocol: Option<&str>) -> (Self, Vec<(String, String)>) {
    let mut stream = within("ws connect", TcpStream::connect(addr))
      .await
      .unwrap();
    let mut req = String::from(
      "GET /graphql HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
       Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n",
    );
    if let Some(proto) = subprotocol {
      req.push_str(&format!("Sec-WebSocket-Protocol: {proto}\r\n"));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    stream.flush().await.unwrap();
    let (status, headers, rest) = read_http_head(&mut stream).await;
    assert_eq!(
      status, 101,
      "expected 101 Switching Protocols, got {status}"
    );
    (Self { stream, buf: rest }, headers)
  }

  async fn send_frame(&mut self, opcode: u8, payload: &[u8]) {
    let mask = [0x37_u8, 0xfa, 0x21, 0x3d];
    let mut frame = Vec::with_capacity(14 + payload.len());
    frame.push(0x80 | (opcode & 0x0f));
    let len = payload.len();
    if len < 126 {
      frame.push(0x80 | u8::try_from(len).unwrap());
    } else if len <= usize::from(u16::MAX) {
      frame.push(0x80 | 126);
      frame.extend_from_slice(&u16::try_from(len).unwrap().to_be_bytes());
    } else {
      frame.push(0x80 | 127);
      frame.extend_from_slice(&u64::try_from(len).unwrap().to_be_bytes());
    }
    frame.extend_from_slice(&mask);
    for (i, &b) in payload.iter().enumerate() {
      frame.push(b ^ mask[i & 3]);
    }
    self.stream.write_all(&frame).await.unwrap();
    self.stream.flush().await.unwrap();
  }

  async fn send_text(&mut self, text: &str) {
    self.send_frame(0x1, text.as_bytes()).await;
  }

  async fn next_frame(&mut self) -> WsFrame {
    within("ws frame", async {
      loop {
        if let Some(frame) = self.try_decode_frame() {
          return frame;
        }
        let mut chunk = [0_u8; 1024];
        let n = self.stream.read(&mut chunk).await.unwrap();
        assert!(n > 0, "unexpected EOF waiting for WebSocket frame");
        self.buf.extend_from_slice(&chunk[..n]);
      }
    })
    .await
  }

  async fn expect_no_frame_for(&mut self, wait: Duration) {
    let mut chunk = [0_u8; 64];
    if !self.buf.is_empty() {
      panic!("unexpected buffered WebSocket bytes: {:?}", self.buf);
    }
    if let Ok(Ok(n)) = timeout(wait, self.stream.read(&mut chunk)).await {
      panic!("expected no WebSocket frame, received {n} bytes");
    }
  }

  fn try_decode_frame(&mut self) -> Option<WsFrame> {
    if self.buf.len() < 2 {
      return None;
    }
    let opcode = self.buf[0] & 0x0f;
    let masked = (self.buf[1] & 0x80) != 0;
    assert!(!masked, "server frames must not be masked");
    let len7 = self.buf[1] & 0x7f;
    let (header_len, payload_len) = if len7 < 126 {
      (2, usize::from(len7))
    } else if len7 == 126 {
      if self.buf.len() < 4 {
        return None;
      }
      (
        4,
        usize::from(u16::from_be_bytes([self.buf[2], self.buf[3]])),
      )
    } else {
      if self.buf.len() < 10 {
        return None;
      }
      let len = u64::from_be_bytes(self.buf[2..10].try_into().unwrap());
      (10, usize::try_from(len).unwrap())
    };
    if self.buf.len() < header_len + payload_len {
      return None;
    }
    let payload = self.buf[header_len..header_len + payload_len].to_vec();
    self.buf.drain(..header_len + payload_len);
    match opcode {
      0x1 => Some(WsFrame::Text(String::from_utf8(payload).unwrap())),
      0x8 => {
        let code = if payload.len() >= 2 {
          u16::from_be_bytes([payload[0], payload[1]])
        } else {
          1005
        };
        let reason = if payload.len() > 2 {
          String::from_utf8_lossy(&payload[2..]).into_owned()
        } else {
          String::new()
        };
        Some(WsFrame::Close(code, reason))
      }
      other => panic!("unexpected server WebSocket opcode {other:#x}"),
    }
  }
}

fn http_audit_post_and_get_negotiation_and_utf8(on: On) {
  serves(on, Options::new(), |addr, _handler| async move {
    // POST with `Accept: application/graphql-response+json` and multi-byte UTF-8 without charset.
    let utf8_body =
      r#"{"query":"query($t:String!){echo(text:$t)}","variables":{"t":"Run🏃Swim🏊 café"}}"#;
    let res = send_http(
      addr,
      &post_raw(
        &[
          "Content-Type: application/json",
          "Accept: application/graphql-response+json",
        ],
        utf8_body,
      ),
    )
    .await;
    assert_eq!(res.status, 200);
    assert_eq!(
      res.header("content-type"),
      Some("application/graphql-response+json; charset=utf-8")
    );
    assert_eq!(res.body, r#"{"data":{"echo":"Run🏃Swim🏊 café"}}"#);

    // Explicit `charset=utf-8` and `Accept: application/json`, `*/*`, absent `Accept`, and
    // explicit preference ordering.
    for (accept_hdr, want_ct) in [
      (
        Some("Accept: application/json"),
        "application/json; charset=utf-8",
      ),
      (Some("Accept: */*"), "application/json; charset=utf-8"),
      (None, "application/json; charset=utf-8"),
      (
        Some("Accept: application/graphql-response+json, application/json;q=0.9"),
        "application/graphql-response+json; charset=utf-8",
      ),
    ] {
      let mut hdrs = vec!["Content-Type: application/json; charset=utf-8"];
      if let Some(a) = accept_hdr {
        hdrs.push(a);
      }
      let res = send_http(
        addr,
        &post_raw(&hdrs, r#"{"query":"{ hello }","extensions":{"trace":1}}"#),
      )
      .await;
      assert_eq!(res.status, 200, "{accept_hdr:?}");
      assert_eq!(res.header("content-type"), Some(want_ct), "{accept_hdr:?}");
      assert_eq!(res.body, r#"{"data":{"hello":"world"}}"#);
    }

    // Unacceptable `Accept` returns 406 without `application/graphql-response+json`.
    for accept in ["Accept: text/html", "Accept: */*;q=0"] {
      let res406 = send_http(
        addr,
        &post_raw(
          &["Content-Type: application/json", accept],
          r#"{"query":"{ hello }"}"#,
        ),
      )
      .await;
      assert_eq!(res406.status, 406, "{accept}");
      assert_ne!(
        res406.header("content-type"),
        Some("application/graphql-response+json; charset=utf-8"),
        "{accept}"
      );
    }

    // GET with URL-encoded JSON variables, operationName, extensions, and literal second `?`.
    let res_get = send_http(
      addr,
      &get_raw(
        "/graphql?query=query+Q(%24t%3AString!)%7Becho(text%3A%24t)%7D&operationName=Q&variables=%7B%22t%22%3A%22why?%22%7D&extensions=%7B%22k%22%3A1%7D",
        &["Accept: application/graphql-response+json"],
      ),
    )
    .await;
    assert_eq!(res_get.status, 200);
    assert_eq!(
      res_get.header("content-type"),
      Some("application/graphql-response+json; charset=utf-8")
    );
    assert_eq!(res_get.body, r#"{"data":{"echo":"why?"}}"#);
  });
}

fn http_audit_status_codes_methods_and_auth(on: On) {
  let options =
    Options::new().with_machine(graphql_http_proto::Options::new().with_plain_body_max(256));
  serves(on, options, |addr, _handler| async move {
    // Missing Content-Type or unsupported charset -> 415 without `application/graphql-response+json`.
    let bad_ct_headers: [&[&str]; 2] = [
      &["Accept: application/graphql-response+json"],
      &[
        "Content-Type: application/json; charset=iso-8859-1",
        "Accept: application/graphql-response+json",
      ],
    ];
    for hdrs in bad_ct_headers {
      let res = send_http(addr, &post_raw(hdrs, r#"{"query":"{ hello }"}"#)).await;
      assert_eq!(res.status, 415, "{hdrs:?}");
      assert_ne!(
        res.header("content-type"),
        Some("application/graphql-response+json; charset=utf-8"),
        "{hdrs:?}"
      );
    }

    // Invalid JSON -> 400; missing/wrong-type params -> 422; syntax error -> 400; validation -> 422;
    // variable coercion -> 422; partial execution -> 294.
    for (body, want_status, want_data) in [
      ("{ not json", 400, false),
      (r#"{"qeury":"{ hello }"}"#, 422, false),
      (r#"{"query":"{ hello }","variables":[]}"#, 422, false),
      (r#"{"query":"{"}"#, 400, false),
      (r#"{"query":"{ unknownField }"}"#, 422, false),
      (
        r#"{"query":"query($t:String!){echo(text:$t)}","variables":{"t":null}}"#,
        422,
        false,
      ),
      (r#"{"query":"{ failField }"}"#, 294, true),
    ] {
      let res = send_http(
        addr,
        &post_raw(
          &[
            "Content-Type: application/json",
            "Accept: application/graphql-response+json",
          ],
          body,
        ),
      )
      .await;
      assert_eq!(res.status, want_status, "{body} -> {}", res.body);
      assert_eq!(
        res.body.contains("\"data\""),
        want_data,
        "{body} -> {}",
        res.body
      );
      assert!(res.body.contains("\"errors\""), "{body} -> {}", res.body);
    }

    // Mutation over GET -> 405 with `Allow: POST`.
    let mut_get = send_http(
      addr,
      &get_raw(
        "/graphql?query=mutation%7Bwrite(v%3A1)%7D",
        &["Accept: application/graphql-response+json"],
      ),
    )
    .await;
    assert_eq!(mut_get.status, 405);
    assert_eq!(mut_get.header("allow"), Some("POST"));

    // Unsupported HTTP method PUT -> 405 with Allow header.
    let put = send_http(
      addr,
      "PUT /graphql HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    )
    .await;
    assert_eq!(put.status, 405);
    assert!(put.header("allow").is_some());

    // Auth denial -> 403.
    let denied = send_http(
      addr,
      &post_raw(
        &[
          "Content-Type: application/json",
          "Authorization: deny",
          "Accept: application/graphql-response+json",
        ],
        r#"{"query":"{ hello }"}"#,
      ),
    )
    .await;
    assert_eq!(denied.status, 403);

    // Declared body over `plain_body_max` -> 413.
    let too_big = send_http(
      addr,
      "POST /graphql HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\
       Content-Type: application/json\r\nContent-Length: 512\r\n\r\n",
    )
    .await;
    assert_eq!(too_big.status, 413);

    // Oversized GET URI -> 414.
    let long_target = format!("/graphql?query={}", "a".repeat(17_000));
    let too_long = send_http(
      addr,
      &get_raw(&long_target, &["Accept: application/graphql-response+json"]),
    )
    .await;
    assert_eq!(too_long.status, 414);
  });
}

fn ws_audit_handshake_auth_timeout_and_protocol_closes(on: On) {
  let options = Options::new()
    .with_machine(graphql_http_proto::Options::new().with_init_timeout(Duration::from_millis(200)));
  serves(on, options, |addr, _handler| async move {
    // Missing or wrong-case subprotocol -> no Sec-WebSocket-Protocol header + close 4406.
    for proto in [None, Some("other"), Some("GRAPHQL-TRANSPORT-WS")] {
      let (mut ws, headers) = WsClient::connect(addr, proto).await;
      assert!(
        !headers
          .iter()
          .any(|(k, _)| k.eq_ignore_ascii_case("sec-websocket-protocol")),
        "{proto:?}: {headers:?}"
      );
      let WsFrame::Close(code, _) = ws.next_frame().await else {
        panic!("expected 4406 close for {proto:?}");
      };
      assert_eq!(code, 4406, "{proto:?}");
    }

    // Missing connection_init times out with 4408.
    let (mut ws_timeout, headers) = WsClient::connect(addr, Some("graphql-transport-ws")).await;
    assert!(headers.iter().any(|(k, v)| {
      k.eq_ignore_ascii_case("sec-websocket-protocol") && v == "graphql-transport-ws"
    }));
    let WsFrame::Close(code, _) = ws_timeout.next_frame().await else {
      panic!("expected 4408 close");
    };
    assert_eq!(code, 4408);

    // Auth rejection closes 4403.
    let (mut ws_deny, _) = WsClient::connect(addr, Some("graphql-transport-ws")).await;
    ws_deny
      .send_text(r#"{"type":"connection_init","payload":{"authorization":"deny"}}"#)
      .await;
    let WsFrame::Close(code, _) = ws_deny.next_frame().await else {
      panic!("expected 4403 close");
    };
    assert_eq!(code, 4403);

    // Subscribe before connection_ack closes 4401.
    let (mut ws_unauth, _) = WsClient::connect(addr, Some("graphql-transport-ws")).await;
    ws_unauth
      .send_text(r#"{"id":"1","type":"subscribe","payload":{"query":"{ hello }"}}"#)
      .await;
    let WsFrame::Close(code, _) = ws_unauth.next_frame().await else {
      panic!("expected 4401 close");
    };
    assert_eq!(code, 4401);

    // Second connection_init closes 4429.
    let (mut ws_dup_init, _) = WsClient::connect(addr, Some("graphql-transport-ws")).await;
    ws_dup_init.send_text(r#"{"type":"connection_init"}"#).await;
    assert_eq!(
      ws_dup_init.next_frame().await,
      WsFrame::Text(r#"{"type":"connection_ack"}"#.to_owned())
    );
    ws_dup_init.send_text(r#"{"type":"connection_init"}"#).await;
    let WsFrame::Close(code, _) = ws_dup_init.next_frame().await else {
      panic!("expected 4429 close");
    };
    assert_eq!(code, 4429);

    // Invalid and server-only messages close 4400.
    for bad in [r#"{"type":"bogus"}"#, r#"{"type":"connection_ack"}"#] {
      let (mut ws_bad, _) = WsClient::connect(addr, Some("graphql-transport-ws")).await;
      ws_bad.send_text(r#"{"type":"connection_init"}"#).await;
      assert_eq!(
        ws_bad.next_frame().await,
        WsFrame::Text(r#"{"type":"connection_ack"}"#.to_owned())
      );
      ws_bad.send_text(bad).await;
      let WsFrame::Close(code, _) = ws_bad.next_frame().await else {
        panic!("expected 4400 close for {bad}");
      };
      assert_eq!(code, 4400, "{bad}");
    }
  });
}

fn ws_audit_ping_multiplexing_cancel_duplicate_and_validation(on: On) {
  serves(on, Options::new(), |addr, handler| async move {
    let (mut ws, _) = WsClient::connect(addr, Some("graphql-transport-ws")).await;

    // Ping before init echoes payload; unsolicited pong with payload is ignored.
    ws.send_text(r#"{"type":"ping","payload":{"seq":1}}"#).await;
    assert_eq!(
      ws.next_frame().await,
      WsFrame::Text(r#"{"type":"pong","payload":{"seq":1}}"#.to_owned())
    );
    ws.send_text(r#"{"type":"pong","payload":{"hb":true}}"#)
      .await;

    ws.send_text(r#"{"type":"connection_init"}"#).await;
    assert_eq!(
      ws.next_frame().await,
      WsFrame::Text(r#"{"type":"connection_ack"}"#.to_owned())
    );

    // Validation error emits `error` (no `complete`) and keeps socket alive.
    ws.send_text(r#"{"id":"err-1","type":"subscribe","payload":{"query":"{ missing }"}}"#)
      .await;
    let WsFrame::Text(err_frame) = ws.next_frame().await else {
      panic!("expected error frame");
    };
    assert!(
      err_frame.starts_with(r#"{"id":"err-1","type":"error","payload":[{"message":""#),
      "{err_frame}"
    );

    // Reusing `err-1` immediately after error succeeds, and concurrent subscriptions multiplex.
    ws.send_text(
      r#"{"id":"err-1","type":"subscribe","payload":{"query":"subscription { ticks(n: 2) }"}}"#,
    )
    .await;
    ws.send_text(
      r#"{"id":"q-1","type":"subscribe","payload":{"query":"query($t:String!){echo(text:$t)}","variables":{"t":"ok"}}}"#,
    )
    .await;
    let mut frames = Vec::new();
    for _ in 0..5 {
      let WsFrame::Text(t) = ws.next_frame().await else {
        panic!("expected text frame");
      };
      frames.push(t);
    }
    assert!(
      frames.contains(&r#"{"id":"err-1","type":"next","payload":{"data":{"ticks":1}}}"#.to_owned())
    );
    assert!(
      frames.contains(&r#"{"id":"err-1","type":"next","payload":{"data":{"ticks":2}}}"#.to_owned())
    );
    assert!(frames.contains(&r#"{"id":"err-1","type":"complete"}"#.to_owned()));
    assert!(
      frames.contains(&r#"{"id":"q-1","type":"next","payload":{"data":{"echo":"ok"}}}"#.to_owned())
    );
    assert!(frames.contains(&r#"{"id":"q-1","type":"complete"}"#.to_owned()));

    // Client `complete` cancels an active subscription source cleanly without echoing `complete`.
    ws.send_text(
      r#"{"id":"hold-1","type":"subscribe","payload":{"query":"subscription { hold }"}}"#,
    )
    .await;
    assert_eq!(
      ws.next_frame().await,
      WsFrame::Text(r#"{"id":"hold-1","type":"next","payload":{"data":{"hold":1}}}"#.to_owned())
    );
    assert_eq!(handler.active_sources(), 1);
    ws.send_text(r#"{"id":"hold-1","type":"complete"}"#).await;
    until("hold source dropped", || handler.active_sources() == 0).await;

    // Client `complete` cancels a pending single-result query without emitting `next` or `complete`.
    ws.send_text(r#"{"id":"slow-1","type":"subscribe","payload":{"query":"{ slow }"}}"#)
      .await;
    until("slow query waiting", || handler.slow_is_waiting()).await;
    ws.send_text(r#"{"id":"slow-1","type":"complete"}"#).await;
    until("slow query dropped", || handler.slow_dropped_count() >= 1).await;
    handler.answer_slow("too late");
    ws.expect_no_frame_for(Duration::from_millis(80)).await;

    // Duplicate active operation ID closes 4409 with the required reason prefix.
    ws.send_text(r#"{"id":"dup","type":"subscribe","payload":{"query":"subscription { hold }"}}"#)
      .await;
    assert_eq!(
      ws.next_frame().await,
      WsFrame::Text(r#"{"id":"dup","type":"next","payload":{"data":{"hold":1}}}"#.to_owned())
    );
    ws.send_text(r#"{"id":"dup","type":"subscribe","payload":{"query":"{ hello }"}}"#)
      .await;
    let WsFrame::Close(code, reason) = ws.next_frame().await else {
      panic!("expected 4409 close");
    };
    assert_eq!(code, 4409);
    assert_eq!(reason, "Subscriber for dup already exists");
    until("dup source dropped on close", || {
      handler.active_sources() == 0
    })
    .await;
  });
}

fn sse_audit_distinct_queries_subscriptions_and_disconnect_cancel(on: On) {
  serves(on, Options::new(), |addr, handler| async move {
    // POST single-result query over SSE: `Cache-Control: no-cache`, `event: next`, and
    // `event: complete` with empty `data:`.
    let mut s1 = TcpStream::connect(addr).await.unwrap();
    let req = post_raw(
      &[
        "Content-Type: application/json",
        "Accept: text/event-stream",
      ],
      r#"{"query":"{ hello }"}"#,
    );
    s1.write_all(req.as_bytes()).await.unwrap();
    let (status, headers, rest) = read_http_head(&mut s1).await;
    assert_eq!(status, 200);
    assert!(headers.iter().any(|(k, v)| {
      k.eq_ignore_ascii_case("content-type") && v == "text/event-stream; charset=utf-8"
    }));
    assert!(
      headers
        .iter()
        .any(|(k, v)| { k.eq_ignore_ascii_case("cache-control") && v == "no-cache" })
    );
    let body = read_chunked_sse(&mut s1, rest).await;
    assert!(
      body.contains("event: next\ndata: {\"data\":{\"hello\":\"world\"}}\n\n"),
      "{body}"
    );
    assert!(body.ends_with("event: complete\ndata:\n\n"), "{body}");

    // GET multi-event subscription over SSE.
    let mut s2 = TcpStream::connect(addr).await.unwrap();
    let req = get_raw(
      "/graphql?query=subscription%7Bticks(n%3A3)%7D",
      &["Accept: text/event-stream"],
    );
    s2.write_all(req.as_bytes()).await.unwrap();
    let (status, _, rest) = read_http_head(&mut s2).await;
    assert_eq!(status, 200);
    let body = read_chunked_sse(&mut s2, rest).await;
    assert!(
      body.contains("event: next\ndata: {\"data\":{\"ticks\":1}}\n\n"),
      "{body}"
    );
    assert!(
      body.contains("event: next\ndata: {\"data\":{\"ticks\":2}}\n\n"),
      "{body}"
    );
    assert!(
      body.contains("event: next\ndata: {\"data\":{\"ticks\":3}}\n\n"),
      "{body}"
    );
    assert!(body.ends_with("event: complete\ndata:\n\n"), "{body}");

    // Closing the SSE TCP socket mid-subscription cancels the server subscription source.
    let mut s3 = TcpStream::connect(addr).await.unwrap();
    let req = post_raw(
      &[
        "Content-Type: application/json",
        "Accept: text/event-stream",
      ],
      r#"{"query":"subscription { hold }"}"#,
    );
    s3.write_all(req.as_bytes()).await.unwrap();
    let (status, _, mut buf) = read_http_head(&mut s3).await;
    assert_eq!(status, 200);
    within("first SSE event", async {
      while !String::from_utf8_lossy(&buf).contains(r#"{"data":{"hold":1}}"#) {
        let mut chunk = [0_u8; 256];
        let n = s3.read(&mut chunk).await.unwrap();
        assert!(n > 0);
        buf.extend_from_slice(&chunk[..n]);
      }
    })
    .await;
    assert_eq!(handler.active_sources(), 1);
    drop(s3);
    until("SSE source dropped on disconnect", || {
      handler.active_sources() == 0
    })
    .await;
  });
}

fn sse_audit_validation_errors_auth_denial_and_get_mutation(on: On) {
  serves(on, Options::new(), |addr, _handler| async move {
    // Under exact `Accept: text/event-stream`, validation errors stream via `200 text/event-stream`
    // as `event: next` with `{"errors":[...]}` (no `data`) followed by `event: complete\ndata:\n\n`.
    let mut s1 = TcpStream::connect(addr).await.unwrap();
    let req = post_raw(
      &[
        "Content-Type: application/json",
        "Accept: text/event-stream",
      ],
      r#"{"query":"{ missing }"}"#,
    );
    s1.write_all(req.as_bytes()).await.unwrap();
    let (status, headers, rest) = read_http_head(&mut s1).await;
    assert_eq!(status, 200);
    assert!(headers.iter().any(|(k, v)| {
      k.eq_ignore_ascii_case("content-type") && v == "text/event-stream; charset=utf-8"
    }));
    let body = read_chunked_sse(&mut s1, rest).await;
    assert!(body.contains("event: next\ndata: {\"errors\":["), "{body}");
    assert!(!body.contains("\"data\""), "{body}");
    assert!(body.ends_with("event: complete\ndata:\n\n"), "{body}");

    // Partial execution error over SSE streams `event: next` carrying both `errors` and `data`,
    // followed by `event: complete\ndata:\n\n`.
    let mut s2 = TcpStream::connect(addr).await.unwrap();
    let req = post_raw(
      &[
        "Content-Type: application/json",
        "Accept: text/event-stream",
      ],
      r#"{"query":"{ failField }"}"#,
    );
    s2.write_all(req.as_bytes()).await.unwrap();
    let (status, _, rest) = read_http_head(&mut s2).await;
    assert_eq!(status, 200);
    let body = read_chunked_sse(&mut s2, rest).await;
    assert!(body.contains(r#""message":"field boom""#), "{body}");
    assert!(body.contains(r#""data":{"failField":null}"#), "{body}");
    assert!(body.ends_with("event: complete\ndata:\n\n"), "{body}");

    // Auth denial returns 403.
    let denied = send_http(
      addr,
      &post_raw(
        &[
          "Content-Type: application/json",
          "Accept: text/event-stream",
          "Authorization: deny",
        ],
        r#"{"query":"{ hello }"}"#,
      ),
    )
    .await;
    assert_eq!(denied.status, 403);

    // Mutation over GET with `Accept: text/event-stream` returns 405 with `Allow: POST`.
    let mut_get = send_http(
      addr,
      &get_raw(
        "/graphql?query=mutation%7Bwrite(v%3A1)%7D",
        &["Accept: text/event-stream"],
      ),
    )
    .await;
    assert_eq!(mut_get.status, 405);
    assert_eq!(mut_get.header("allow"), Some("POST"));
  });
}
