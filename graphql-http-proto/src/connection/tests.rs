use core::time::Duration;
use std::sync::Arc;

use super::{Connection, Transmit, TransportState};
use crate::{Event, Instant, Now, Options, SchemaSet, StaleKind, app::tests::MockApp};

const NOW: Now = Now {
  mono: Instant::from_duration(Duration::ZERO),
  unix: 1_700_000_000,
};

fn fresh() -> Connection<MockApp> {
  Connection::new(Arc::new(Options::new()), Arc::new(SchemaSet::new()), NOW)
}

/// The connection refused one report of octets, and was cut over it.
fn assert_cut(connection: &mut Connection<MockApp>) {
  assert_eq!(
    connection.poll_event(),
    Some(Event::Stale {
      what: StaleKind::Contract
    })
  );
  assert_eq!(connection.poll_event(), None);
  assert_eq!(connection.transport(), TransportState::Closed);
  assert_eq!(connection.transmit(), Transmit::Empty);
  assert_eq!(connection.poll_timeout(), None);
  assert!(connection.read_buffer().is_none());
  assert!(connection.is_finished());
}

#[test]
#[cfg_attr(
  feature = "assert-contracts",
  should_panic(expected = "the driver reported what the connection never offered")
)]
fn a_drivers_mistake_is_not_taken_from_a_splice() {
  let mut connection = fresh();
  connection.handle_spliced(NOW, 1);
  assert_cut(&mut connection);
}

#[test]
#[cfg_attr(
  feature = "assert-contracts",
  should_panic(expected = "the driver reported what the connection never offered")
)]
fn a_drivers_mistake_is_not_taken_from_a_read() {
  let mut connection = fresh();
  let offered = connection.read_buffer().unwrap().len();
  connection.handle_read(NOW, offered + 1);
  assert_cut(&mut connection);
}

#[test]
#[cfg_attr(
  feature = "assert-contracts",
  should_panic(expected = "the driver reported what the connection never offered")
)]
fn a_call_takes_the_buffer_back() {
  let mut connection = fresh();
  connection.read_buffer().unwrap()[..3].copy_from_slice(b"GET");
  connection.handle_timeout(NOW);
  connection.handle_read(NOW, 3);
  assert_cut(&mut connection);
}

#[test]
#[cfg_attr(
  feature = "assert-contracts",
  should_panic(expected = "the driver reported what the connection never offered")
)]
fn a_drivers_mistake_is_not_taken_from_a_write() {
  let mut connection = fresh();
  connection.handle_transmitted(NOW, 1);
  assert_cut(&mut connection);
}

#[test]
fn octets_that_cross_a_cut_are_no_mistake() {
  let mut connection = fresh();
  connection.handle_reset(NOW);
  connection.handle_read(NOW, 1);
  connection.handle_transmitted(NOW, 1);
  connection.handle_spliced(NOW, 1);
  assert_eq!(connection.poll_event(), None);
  assert!(connection.is_finished());
}

#[test]
fn nothing_reported_is_no_mistake() {
  let mut connection = fresh();
  connection.handle_read(NOW, 0);
  connection.handle_transmitted(NOW, 0);
  connection.handle_spliced(NOW, 0);
  assert_eq!(connection.poll_event(), None);
  assert!(connection.poll_action().is_none());
}

#[test]
fn a_level_never_goes_back() {
  let mut connection = fresh();
  connection.raise(TransportState::CloseAfterFlush);
  connection.raise(TransportState::Lingering);
  assert_eq!(connection.transport(), TransportState::CloseAfterFlush);
  connection.raise(TransportState::Abort);
  connection.raise(TransportState::Closed);
  assert_eq!(connection.transport(), TransportState::Abort);
}

#[test]
fn ws_discarded_and_silent_outputs_do_not_retain_oversized_scratch() {
  use core::{
    fmt,
    num::NonZeroU32,
    sync::atomic::{AtomicUsize, Ordering},
  };
  use std::string::String;

  use bytes_1::Bytes;
  use morandi_compiler::schema::Schema;
  use morandi_parser::graphql::Syntactic;
  use morandi_proto::{
    FieldRequest, Leaf, Owned, SourceField,
    coerce::{Build, Input, Literal, Refusal},
    json::{Error as JsonError, Json},
    session::{FieldCx, Resolution, Resolve, ResolveToken, SourceCx, Space},
  };

  use crate::{
    Action, App, Authorized, ClassConfig, Handler, LimitKind, Principal, RequestContext,
    SchemaClass, Ticket,
  };

  enum WsApp {}

  impl App for WsApp {
    type Value = Val;
    type Space = WsSpace;
    type Principal = User;
    type Peer = ();
  }

  #[derive(Clone)]
  struct User(SchemaClass);

  impl Principal for User {
    fn class(&self) -> SchemaClass {
      self.0
    }

    fn share_key(&self) -> &[u8] {
      b"user"
    }
  }

  #[derive(Clone)]
  enum Val {
    Null,
    Text(String),
    BadFloat,
  }

  struct WsSpace {
    writes: Arc<AtomicUsize>,
  }

  impl Build for WsSpace {
    type Value = Val;

    fn null(&mut self) -> Val {
      Val::Null
    }
    fn int(&mut self, _: i32) -> Val {
      Val::Null
    }
    fn float(&mut self, _: f64) -> Val {
      Val::Null
    }
    fn string(&mut self, v: &str) -> Val {
      Val::Text(v.to_owned())
    }
    fn boolean(&mut self, _: bool) -> Val {
      Val::Null
    }
    fn enum_value(&mut self, v: &str) -> Val {
      Val::Text(v.to_owned())
    }
    fn list(&mut self, _: Vec<Val>) -> Val {
      Val::Null
    }
    fn object(&mut self, _: Vec<(&str, Val)>) -> Val {
      Val::Null
    }
    fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<Val, Refusal> {
      Err(Refusal::new("unsupported"))
    }
    fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<Val, Refusal> {
      Err(Refusal::new("unsupported"))
    }
  }

  impl Space for WsSpace {
    fn is_null(&self, value: &Val) -> bool {
      matches!(value, Val::Null)
    }
    fn as_bool(&self, _: &Val) -> Option<bool> {
      None
    }
    fn as_str<'a>(&'a self, value: &'a Val) -> Option<&'a str> {
      match value {
        Val::Text(s) => Some(s),
        _ => None,
      }
    }
    fn list_len(&self, _: &Val) -> Option<usize> {
      None
    }
    fn list_item(&mut self, _: &Val, _: usize) -> Val {
      Val::Null
    }
    fn type_name<'a>(&'a self, _: &'a Val) -> Option<&'a str> {
      None
    }
    fn coerce_leaf(&mut self, value: Val, _: Leaf<'_>) -> Option<Val> {
      Some(value)
    }

    fn write_leaf<W: fmt::Write>(&self, value: &Val, json: &mut Json<W>) -> Result<(), JsonError> {
      self.writes.fetch_add(1, Ordering::Relaxed);
      match value {
        Val::Null => json.null(),
        Val::Text(s) => json.string(s),
        Val::BadFloat => json.double(f64::NAN),
      }
    }
  }

  struct TestHandler {
    a_len: usize,
    b_len: usize,
    bad_b: bool,
    pending_token: Option<ResolveToken>,
    writes: Arc<AtomicUsize>,
  }

  impl Resolve<'static, Bytes, WsSpace, RequestContext<WsApp>, Owned<Bytes>> for TestHandler {
    fn field(
      &mut self,
      cx: &mut FieldCx<'_, Bytes, WsSpace, RequestContext<WsApp>>,
      field: &FieldRequest<'_, 'static, Bytes, Val, Owned<Bytes>>,
    ) -> Resolution<Val> {
      match field.name() {
        "a" => Resolution::Value(Val::Text("x".repeat(self.a_len))),
        "b" if self.bad_b => Resolution::Value(Val::BadFloat),
        "b" => Resolution::Value(Val::Text("y".repeat(self.b_len))),
        "write" => {
          self.pending_token = Some(cx.token());
          Resolution::Pending
        }
        _ => Resolution::Value(Val::Null),
      }
    }

    fn source(
      &mut self,
      _: &mut SourceCx<'_, Bytes, WsSpace, RequestContext<WsApp>>,
      _: &SourceField<'_, 'static, Bytes, Val, Owned<Bytes>>,
    ) -> Resolution<(), Val> {
      Resolution::Pending
    }
  }

  impl Handler<WsApp> for TestHandler {
    fn begin(&mut self, _: &RequestContext<WsApp>) -> (WsSpace, Val) {
      (
        WsSpace {
          writes: Arc::clone(&self.writes),
        },
        Val::Null,
      )
    }
  }

  fn ws_masked_text(text: &str) -> Vec<u8> {
    const MASK: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];
    let payload = text.as_bytes();
    let mut out = vec![0x81];
    match payload.len() {
      len @ 0..=125 => out.push(0x80 | u8::try_from(len).unwrap()),
      len @ 126..=65_535 => {
        out.push(0x80 | 126);
        out.extend_from_slice(&u16::try_from(len).unwrap().to_be_bytes());
      }
      len => {
        out.push(0x80 | 127);
        out.extend_from_slice(&u64::try_from(len).unwrap().to_be_bytes());
      }
    }
    out.extend_from_slice(&MASK);
    for (i, &b) in payload.iter().enumerate() {
      out.push(b ^ MASK[i % 4]);
    }
    out
  }

  fn feed(conn: &mut Connection<WsApp>, mut bytes: &[u8]) {
    while !bytes.is_empty() {
      let buf = conn.read_buffer().unwrap();
      let n = buf.len().min(bytes.len());
      buf[..n].copy_from_slice(&bytes[..n]);
      bytes = &bytes[n..];
      conn.handle_read(NOW, n);
    }
  }

  fn drain(conn: &mut Connection<WsApp>) {
    while let Transmit::Bytes(chunk) = conn.transmit() {
      let n = chunk.len();
      conn.handle_transmitted(NOW, n);
    }
  }

  fn open_ws(schemas: Arc<SchemaSet>, class: SchemaClass, max_bytes: u32) -> Connection<WsApp> {
    let options = Options::new().with_response_bytes_max(NonZeroU32::new(max_bytes).unwrap());
    let mut conn = Connection::new(Arc::new(options), schemas, NOW);
    let upgrade = "GET /graphql HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\
                   Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                   Sec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: graphql-transport-ws\r\n\r\n";
    feed(&mut conn, upgrade.as_bytes());
    drain(&mut conn);
    feed(&mut conn, &ws_masked_text(r#"{"type":"connection_init"}"#));
    let mut ticket: Option<Ticket> = None;
    while let Some(action) = conn.poll_action() {
      if let Action::Authenticate { ticket: t, .. } = action {
        ticket = Some(t);
      }
    }
    conn.handle_authenticated(NOW, ticket.unwrap(), Ok(Authorized::new(User(class))));
    drain(&mut conn);
    conn
  }

  let sdl = "type Query { a: String b: String } type Mutation { write: String }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let mut set = SchemaSet::new();
  let class = set.insert(ClassConfig::new(schema));
  let schemas = Arc::new(set);

  // 1. Written::TooLarge shrinks oversized scratch back to KEPT (16 KiB).
  {
    let mut conn = open_ws(Arc::clone(&schemas), class, 131_072);
    feed(
      &mut conn,
      &ws_masked_text(r#"{"id":"1","type":"subscribe","payload":{"query":"{ a b }"}}"#),
    );
    let mut handler = TestHandler {
      a_len: 100_000,
      b_len: 40_000,
      bad_b: false,
      pending_token: None,
      writes: Arc::new(AtomicUsize::new(0)),
    };
    while conn.wants_poll() {
      conn.poll_resolve(NOW, &mut handler, 8);
    }
    drain(&mut conn);
    let mut saw_limit = false;
    while let Some(event) = conn.poll_event() {
      if event
        == (Event::LimitHit {
          limit: LimitKind::ResponseBytes,
        })
      {
        saw_limit = true;
      }
    }
    assert!(saw_limit);
    assert!(
      conn.scratch.capacity() < 32_768,
      "scratch retained {} bytes after TooLarge",
      conn.scratch.capacity()
    );
  }

  // 2. Written::Unwritable shrinks oversized scratch back to KEPT (16 KiB).
  {
    let mut conn = open_ws(Arc::clone(&schemas), class, 131_072);
    feed(
      &mut conn,
      &ws_masked_text(r#"{"id":"1","type":"subscribe","payload":{"query":"{ a b }"}}"#),
    );
    let mut handler = TestHandler {
      a_len: 100_000,
      b_len: 0,
      bad_b: true,
      pending_token: None,
      writes: Arc::new(AtomicUsize::new(0)),
    };
    while conn.wants_poll() {
      conn.poll_resolve(NOW, &mut handler, 8);
    }
    drain(&mut conn);
    assert!(
      conn.scratch.capacity() < 32_768,
      "scratch retained {} bytes after Unwritable",
      conn.scratch.capacity()
    );
  }

  // 3. A silent WS mutation (client sent `complete`) writes nothing to scratch and hits no limit.
  {
    let writes = Arc::new(AtomicUsize::new(0));
    let mut conn = open_ws(Arc::clone(&schemas), class, 131_072);
    feed(
      &mut conn,
      &ws_masked_text(r#"{"id":"1","type":"subscribe","payload":{"query":"mutation { write }"}}"#),
    );
    let mut handler = TestHandler {
      a_len: 0,
      b_len: 0,
      bad_b: false,
      pending_token: None,
      writes: Arc::clone(&writes),
    };
    while conn.wants_poll() {
      conn.poll_resolve(NOW, &mut handler, 8);
    }
    let token = handler.pending_token.expect("mutation pending");
    // Client sends `complete`; begun mutation runs silently.
    feed(
      &mut conn,
      &ws_masked_text(r#"{"id":"1","type":"complete"}"#),
    );
    conn.handle_resolved(NOW, token, Val::Text("z".repeat(200_000)));
    while conn.wants_poll() {
      conn.poll_resolve(NOW, &mut handler, 8);
    }
    drain(&mut conn);
    assert_eq!(
      writes.load(Ordering::Relaxed),
      0,
      "silent WS mutation must not serialize output"
    );
    assert_eq!(conn.scratch.capacity(), 0);
    while let Some(event) = conn.poll_event() {
      assert_ne!(
        event,
        Event::LimitHit {
          limit: LimitKind::ResponseBytes,
        }
      );
    }
  }

  // 4. An unwritable SSE execution result writes `{"data":null,"errors":[...]}` (68 bytes) when it
  // fits `response_bytes_max`, and ends the stream unannounced at 67 bytes (even though the 56-byte
  // pre-execution message would have fit).
  for (max_bytes, expects_event) in [(68_u32, true), (67_u32, false)] {
    let options = Options::new().with_response_bytes_max(NonZeroU32::new(max_bytes).unwrap());
    let mut conn = Connection::new(Arc::new(options), Arc::clone(&schemas), NOW);
    let body = r#"{"query":"mutation { write }"}"#;
    let req = format!(
      "POST /graphql HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n\
       Accept: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}",
      body.len()
    );
    feed(&mut conn, req.as_bytes());
    let mut ticket = None;
    while let Some(action) = conn.poll_action() {
      if let Action::Authenticate { ticket: t, .. } = action {
        ticket = Some(t);
      }
    }
    conn.handle_authenticated(NOW, ticket.unwrap(), Ok(Authorized::new(User(class))));
    let mut handler = TestHandler {
      a_len: 0,
      b_len: 0,
      bad_b: false,
      pending_token: None,
      writes: Arc::new(AtomicUsize::new(0)),
    };
    while conn.wants_poll() {
      conn.poll_resolve(NOW, &mut handler, 8);
    }
    let token = handler.pending_token.expect("mutation pending");
    conn.handle_resolved(NOW, token, Val::BadFloat);
    while conn.wants_poll() {
      conn.poll_resolve(NOW, &mut handler, 8);
    }
    let mut out = Vec::new();
    while let Transmit::Bytes(chunk) = conn.transmit() {
      out.extend_from_slice(chunk);
      let n = chunk.len();
      conn.handle_transmitted(NOW, n);
    }
    let out = String::from_utf8(out).unwrap();
    let mut saw_limit = false;
    while let Some(event) = conn.poll_event() {
      if event
        == (Event::LimitHit {
          limit: LimitKind::ResponseBytes,
        })
      {
        saw_limit = true;
      }
    }
    if expects_event {
      assert!(
        out.contains(
          r#"data: {"data":null,"errors":[{"message":"response could not be written"}]}"#
        ),
        "{out}"
      );
      assert!(out.contains("event: complete\ndata:\n\n"), "{out}");
      assert!(!saw_limit);
    } else {
      assert!(!out.contains("event: next"), "{out}");
      assert!(!out.contains("event: complete"), "{out}");
      assert_eq!(conn.transport(), TransportState::CloseAfterFlush);
      assert!(saw_limit);
    }
  }

  // 5. An unwritable WebSocket mutation sends `next` with `{"data":null,"errors":[...]}`
  // (68 bytes) followed by `complete` when it fits `response_bytes_max`, and closes 4500 with
  // `LimitKind::ResponseBytes` at 67 bytes (where the 56-byte pre-execution message would fit).
  for (max_bytes, expects_next) in [(68_u32, true), (67_u32, false)] {
    let mut conn = open_ws(Arc::clone(&schemas), class, max_bytes);
    feed(
      &mut conn,
      &ws_masked_text(r#"{"id":"m","type":"subscribe","payload":{"query":"mutation { write }"}}"#),
    );
    let mut handler = TestHandler {
      a_len: 0,
      b_len: 0,
      bad_b: false,
      pending_token: None,
      writes: Arc::new(AtomicUsize::new(0)),
    };
    while conn.wants_poll() {
      conn.poll_resolve(NOW, &mut handler, 8);
    }
    let token = handler.pending_token.expect("mutation pending");
    conn.handle_resolved(NOW, token, Val::BadFloat);
    while conn.wants_poll() {
      conn.poll_resolve(NOW, &mut handler, 8);
    }
    let mut out = Vec::new();
    while let Transmit::Bytes(chunk) = conn.transmit() {
      out.extend_from_slice(chunk);
      let n = chunk.len();
      conn.handle_transmitted(NOW, n);
    }
    let out_lossy = String::from_utf8_lossy(&out);
    let mut saw_limit = false;
    let mut closed_code = None;
    while let Some(event) = conn.poll_event() {
      match event {
        Event::LimitHit {
          limit: LimitKind::ResponseBytes,
        } => saw_limit = true,
        Event::WsClosed { code } => closed_code = Some(code),
        _ => {}
      }
    }
    if expects_next {
      assert!(
        out_lossy.contains(
          r#"{"id":"m","type":"next","payload":{"data":null,"errors":[{"message":"response could not be written"}]}}"#
        ),
        "{out_lossy}"
      );
      assert!(
        out_lossy.contains(r#"{"id":"m","type":"complete"}"#),
        "{out_lossy}"
      );
      assert!(!saw_limit);
      assert_eq!(closed_code, None);
    } else {
      assert!(!out_lossy.contains(r#""type":"next""#), "{out_lossy}");
      assert!(!out_lossy.contains(r#""type":"complete""#), "{out_lossy}");
      assert!(saw_limit);
      assert_eq!(closed_code, Some(4_500));
    }
  }
}

#[test]
fn batch_ws_complete_forward_and_outlive_avoid_quadratic_scans() {
  use core::{fmt, num::NonZeroU32};
  use std::sync::Arc;

  use bytes_1::Bytes;
  use morandi_compiler::schema::Schema;
  use morandi_parser::graphql::Syntactic;
  use morandi_proto::{
    FieldRequest, Leaf, Owned, SourceField,
    coerce::{Build, Input, Literal, Refusal},
    json::{Error as JsonError, Json},
    session::{FieldCx, Resolution, Resolve, SourceCx, Space},
  };

  use crate::{
    Action, App, Authorized, ClassConfig, Connection, Handler, Options, Principal, RequestContext,
    SchemaClass, SchemaSet, Ticket, Transmit,
  };

  #[derive(Clone)]
  struct User(SchemaClass);
  impl Principal for User {
    fn class(&self) -> SchemaClass {
      self.0
    }

    fn share_key(&self) -> &[u8] {
      b"user"
    }
  }
  struct BatchSpace;
  impl Build for BatchSpace {
    type Value = ();

    fn null(&mut self) {}
    fn int(&mut self, _: i32) {}
    fn float(&mut self, _: f64) {}
    fn string(&mut self, _: &str) {}
    fn boolean(&mut self, _: bool) {}
    fn enum_value(&mut self, _: &str) {}
    fn list(&mut self, _: Vec<()>) {}
    fn object(&mut self, _: Vec<(&str, ())>) {}
    fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<(), Refusal> {
      Err(Refusal::new("unsupported"))
    }
    fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<(), Refusal> {
      Err(Refusal::new("unsupported"))
    }
  }
  impl Space for BatchSpace {
    fn is_null(&self, _: &()) -> bool {
      true
    }
    fn as_bool(&self, _: &()) -> Option<bool> {
      None
    }
    fn as_str<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }
    fn list_len(&self, _: &()) -> Option<usize> {
      None
    }
    fn list_item(&mut self, _: &(), _: usize) {}
    fn type_name<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }
    fn coerce_leaf(&mut self, _: (), _: Leaf<'_>) -> Option<()> {
      Some(())
    }

    fn write_leaf<W: fmt::Write>(&self, _: &(), json: &mut Json<W>) -> Result<(), JsonError> {
      json.null()
    }
  }
  enum BatchApp {}
  impl App for BatchApp {
    type Principal = User;
    type Value = ();
    type Space = BatchSpace;
    type Peer = ();
  }
  struct PendingHandler;
  impl Resolve<'static, Bytes, BatchSpace, RequestContext<BatchApp>, Owned<Bytes>>
    for PendingHandler
  {
    fn field(
      &mut self,
      _: &mut FieldCx<'_, Bytes, BatchSpace, RequestContext<BatchApp>>,
      _: &FieldRequest<'_, 'static, Bytes, (), Owned<Bytes>>,
    ) -> Resolution<()> {
      Resolution::Pending
    }

    fn source(
      &mut self,
      _: &mut SourceCx<'_, Bytes, BatchSpace, RequestContext<BatchApp>>,
      _: &SourceField<'_, 'static, Bytes, (), Owned<Bytes>>,
    ) -> Resolution<(), ()> {
      Resolution::Pending
    }
  }
  impl Handler<BatchApp> for PendingHandler {
    fn begin(&mut self, _: &RequestContext<BatchApp>) -> (BatchSpace, ()) {
      (BatchSpace, ())
    }
  }

  fn ws_masked_text(text: &str) -> Vec<u8> {
    const MASK: [u8; 4] = [0x12, 0x34, 0x56, 0x78];
    let payload = text.as_bytes();
    let mut out = vec![0x81];
    match payload.len() {
      len @ 0..=125 => out.push(0x80 | u8::try_from(len).unwrap()),
      len @ 126..=65_535 => {
        out.push(0x80 | 126);
        out.extend_from_slice(&u16::try_from(len).unwrap().to_be_bytes());
      }
      len => {
        out.push(0x80 | 127);
        out.extend_from_slice(&u64::try_from(len).unwrap().to_be_bytes());
      }
    }
    out.extend_from_slice(&MASK);
    for (i, &b) in payload.iter().enumerate() {
      out.push(b ^ MASK[i % 4]);
    }
    out
  }

  fn feed(conn: &mut Connection<BatchApp>, mut bytes: &[u8]) {
    while !bytes.is_empty() {
      let buf = conn.read_buffer().unwrap();
      let n = buf.len().min(bytes.len());
      buf[..n].copy_from_slice(&bytes[..n]);
      bytes = &bytes[n..];
      conn.handle_read(NOW, n);
    }
  }

  fn drain(conn: &mut Connection<BatchApp>) {
    while let Transmit::Bytes(chunk) = conn.transmit() {
      let n = chunk.len();
      conn.handle_transmitted(NOW, n);
    }
  }

  const N: usize = 128;
  let sdl = "type Query { a: String } type Mutation { write: String }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let mut set = SchemaSet::new();
  let class = set
    .insert(ClassConfig::new(schema).with_subscriptions_per_socket(NonZeroU32::new(256).unwrap()));
  let schemas = Arc::new(set);

  let mut conn = Connection::new(Arc::new(Options::new()), schemas, NOW);
  let upgrade = "GET /graphql HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: graphql-transport-ws\r\n\r\n";
  feed(&mut conn, upgrade.as_bytes());
  drain(&mut conn);
  feed(&mut conn, &ws_masked_text(r#"{"type":"connection_init"}"#));
  let mut ticket: Option<Ticket> = None;
  while let Some(action) = conn.poll_action() {
    if let Action::Authenticate { ticket: t, .. } = action {
      ticket = Some(t);
    }
  }
  conn.handle_authenticated(NOW, ticket.unwrap(), Ok(Authorized::new(User(class))));
  drain(&mut conn);

  // 1. Batch subscribe + complete before `poll_resolve` compacts `socket.ready` logarithmically.
  let mut batch = Vec::new();
  for i in 0..N {
    batch.extend_from_slice(&ws_masked_text(&format!(
      r#"{{"id":"q{i}","type":"subscribe","payload":{{"query":"{{ a }}"}}}}"#
    )));
  }
  for i in 0..N {
    batch.extend_from_slice(&ws_masked_text(&format!(
      r#"{{"id":"q{i}","type":"complete"}}"#
    )));
  }
  feed(&mut conn, &batch);
  let socket = conn.phase.socket().expect("socket open");
  assert_eq!(socket.ready_scans, 3);
  assert!(!socket.has_ready_operation());
  assert_eq!(socket.ready_len(), 0);

  // 2. Ending a batch of outliving mutations filters `actions` in one pass.
  let mut mutations = Vec::new();
  for i in 0..N {
    mutations.extend_from_slice(&ws_masked_text(&format!(
      r#"{{"id":"m{i}","type":"subscribe","payload":{{"query":"mutation {{ write }}"}}}}"#
    )));
  }
  feed(&mut conn, &mutations);
  let mut handler = PendingHandler;
  while conn.wants_poll() {
    conn.poll_resolve(NOW, &mut handler, 64);
  }
  // Client reset spares all N begun mutations into `Outliving`.
  conn.handle_reset(NOW);
  assert_eq!(conn.outliving.as_ref().map(|o| o.count()), Some(N));
  conn.forward_action_scans = 0;
  conn.shutdown(NOW, core::time::Duration::ZERO);
  assert!(conn.is_finished());
  assert_eq!(conn.forward_action_scans, 1);
  let mut ended = 0_usize;
  while let Some(action) = conn.poll_action() {
    if matches!(action, Action::OpEnded { .. }) {
      ended += 1;
    }
  }
  assert_eq!(ended, N);
}

#[test]
fn pre_ack_deferred_pings_avoid_quadratic_reparsing() {
  use core::num::NonZeroU32;
  use std::sync::Arc;

  use morandi_compiler::schema::Schema;
  use morandi_parser::graphql::Syntactic;

  use crate::{Action, ClassConfig, Connection, Options, SchemaClass, SchemaSet, Transmit};

  #[derive(Clone)]
  struct User(SchemaClass);
  impl crate::Principal for User {
    fn class(&self) -> SchemaClass {
      self.0
    }
    fn share_key(&self) -> &[u8] {
      b"user"
    }
  }
  struct Space;
  impl morandi_proto::coerce::Build for Space {
    type Value = ();
    fn null(&mut self) {}
    fn int(&mut self, _: i32) {}
    fn float(&mut self, _: f64) {}
    fn string(&mut self, _: &str) {}
    fn boolean(&mut self, _: bool) {}
    fn enum_value(&mut self, _: &str) {}
    fn list(&mut self, _: Vec<()>) {}
    fn object(&mut self, _: Vec<(&str, ())>) {}
    fn custom_scalar(
      &mut self,
      _: &str,
      _: &impl morandi_proto::coerce::Input,
    ) -> Result<(), morandi_proto::coerce::Refusal> {
      Err(morandi_proto::coerce::Refusal::new("unsupported"))
    }
    fn custom_scalar_literal(
      &mut self,
      _: &str,
      _: &impl morandi_proto::coerce::Literal,
    ) -> Result<(), morandi_proto::coerce::Refusal> {
      Err(morandi_proto::coerce::Refusal::new("unsupported"))
    }
  }
  impl morandi_proto::session::Space for Space {
    fn is_null(&self, _: &()) -> bool {
      true
    }
    fn as_bool(&self, _: &()) -> Option<bool> {
      None
    }
    fn as_str<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }
    fn list_len(&self, _: &()) -> Option<usize> {
      None
    }
    fn list_item(&mut self, _: &(), _: usize) {}
    fn type_name<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }
    fn coerce_leaf(&mut self, _: (), _: morandi_proto::Leaf<'_>) -> Option<()> {
      Some(())
    }

    fn write_leaf<W: core::fmt::Write>(
      &self,
      _: &(),
      json: &mut morandi_proto::json::Json<W>,
    ) -> Result<(), morandi_proto::json::Error> {
      json.null()
    }
  }
  enum MiniApp {}
  impl crate::App for MiniApp {
    type Principal = User;
    type Value = ();
    type Space = Space;
    type Peer = ();
  }

  fn ws_masked_text(text: &str) -> Vec<u8> {
    const MASK: [u8; 4] = [0x21, 0x43, 0x65, 0x87];
    let payload = text.as_bytes();
    let mut out = vec![0x81];
    out.push(0x80 | u8::try_from(payload.len()).unwrap());
    out.extend_from_slice(&MASK);
    for (i, &b) in payload.iter().enumerate() {
      out.push(b ^ MASK[i % 4]);
    }
    out
  }

  let sdl = "type Query { a: String }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let mut set = SchemaSet::new();
  let _ = set.insert(ClassConfig::new(schema));
  let options = Options::new().with_transmit_high_water(NonZeroU32::MIN);
  let mut conn: Connection<MiniApp> = Connection::new(Arc::new(options), Arc::new(set), NOW);
  let upgrade = "GET /graphql HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: graphql-transport-ws\r\n\r\n";
  let buf = conn.read_buffer().unwrap();
  buf[..upgrade.len()].copy_from_slice(upgrade.as_bytes());
  conn.handle_read(NOW, upgrade.len());
  while let Transmit::Bytes(chunk) = conn.transmit() {
    let n = chunk.len();
    conn.handle_transmitted(NOW, n);
  }

  // Feed 64 pings followed by 64 pongs and `connection_init` under backpressure.
  let mut input = Vec::new();
  for _ in 0..64 {
    input.extend_from_slice(&ws_masked_text(r#"{"type":"ping"}"#));
  }
  for _ in 0..64 {
    input.extend_from_slice(&ws_masked_text(r#"{"type":"pong"}"#));
  }
  input.extend_from_slice(&ws_masked_text(r#"{"type":"connection_init"}"#));
  let mut slice = input.as_slice();
  while !slice.is_empty() {
    let buf = conn.read_buffer().unwrap();
    let n = buf.len().min(slice.len());
    buf[..n].copy_from_slice(&slice[..n]);
    slice = &slice[n..];
    conn.handle_read(NOW, n);
  }
  // A second turn while pings stay blocked must not reparse any queued ping.
  conn.handle_timeout(NOW);
  let mut saw_init = false;
  while let Some(action) = conn.poll_action() {
    if matches!(action, Action::Authenticate { .. }) {
      saw_init = true;
    }
  }
  assert!(saw_init);
  let socket = conn.phase.socket().expect("socket open");
  assert_eq!(socket.message_parses, 129);
}

#[test]
fn sse_unwritable_fallback_over_limit_emits_response_bytes_limit_hit() {
  use core::{fmt, num::NonZeroU32};
  use std::sync::Arc;

  use bytes_1::Bytes;
  use morandi_compiler::schema::Schema;
  use morandi_parser::graphql::Syntactic;
  use morandi_proto::{
    FieldRequest, Leaf, Owned, SourceField,
    coerce::{Build, Input, Literal, Refusal},
    json::{Error as JsonError, Json},
    session::{FieldCx, Resolution, Resolve, SourceCx, Space},
  };

  use crate::{
    Action, App, Authorized, ClassConfig, Connection, Event, Handler, LimitKind, Options,
    Principal, RequestContext, SchemaClass, SchemaSet, Ticket, Transmit,
  };

  #[derive(Clone)]
  struct User(SchemaClass);
  impl Principal for User {
    fn class(&self) -> SchemaClass {
      self.0
    }
    fn share_key(&self) -> &[u8] {
      b"user"
    }
  }
  struct NanSpace;
  impl Build for NanSpace {
    type Value = ();
    fn null(&mut self) {}
    fn int(&mut self, _: i32) {}
    fn float(&mut self, _: f64) {}
    fn string(&mut self, _: &str) {}
    fn boolean(&mut self, _: bool) {}
    fn enum_value(&mut self, _: &str) {}
    fn list(&mut self, _: Vec<()>) {}
    fn object(&mut self, _: Vec<(&str, ())>) {}
    fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<(), Refusal> {
      Err(Refusal::new("unsupported"))
    }
    fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<(), Refusal> {
      Err(Refusal::new("unsupported"))
    }
  }
  impl Space for NanSpace {
    fn is_null(&self, _: &()) -> bool {
      false
    }
    fn as_bool(&self, _: &()) -> Option<bool> {
      None
    }
    fn as_str<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }
    fn list_len(&self, _: &()) -> Option<usize> {
      None
    }
    fn list_item(&mut self, _: &(), _: usize) {}
    fn type_name<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }
    fn coerce_leaf(&mut self, _: (), _: Leaf<'_>) -> Option<()> {
      Some(())
    }

    fn write_leaf<W: fmt::Write>(&self, _: &(), json: &mut Json<W>) -> Result<(), JsonError> {
      json.double(f64::NAN)
    }
  }
  enum NanApp {}
  impl App for NanApp {
    type Principal = User;
    type Value = ();
    type Space = NanSpace;
    type Peer = ();
  }
  struct NanHandler;
  impl Resolve<'static, Bytes, NanSpace, RequestContext<NanApp>, Owned<Bytes>> for NanHandler {
    fn field(
      &mut self,
      _: &mut FieldCx<'_, Bytes, NanSpace, RequestContext<NanApp>>,
      _: &FieldRequest<'_, 'static, Bytes, (), Owned<Bytes>>,
    ) -> Resolution<()> {
      Resolution::Value(())
    }
    fn source(
      &mut self,
      _: &mut SourceCx<'_, Bytes, NanSpace, RequestContext<NanApp>>,
      _: &SourceField<'_, 'static, Bytes, (), Owned<Bytes>>,
    ) -> Resolution<(), ()> {
      Resolution::Pending
    }
  }
  impl Handler<NanApp> for NanHandler {
    fn begin(&mut self, _: &RequestContext<NanApp>) -> (NanSpace, ()) {
      (NanSpace, ())
    }
  }

  let sdl = "type Query { a: Float }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let mut set = SchemaSet::new();
  let class = set.insert(ClassConfig::new(schema));
  let options = Options::new().with_response_bytes_max(NonZeroU32::new(16).unwrap());
  let mut conn: Connection<NanApp> = Connection::new(Arc::new(options), Arc::new(set), NOW);
  let body = r#"{"query":"{ a }"}"#;
  let req = format!(
    "POST /graphql HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n\
     Accept: text/event-stream\r\nContent-Length: {}\r\n\r\n{body}",
    body.len()
  );
  let buf = conn.read_buffer().unwrap();
  buf[..req.len()].copy_from_slice(req.as_bytes());
  conn.handle_read(NOW, req.len());
  let mut ticket: Option<Ticket> = None;
  while let Some(action) = conn.poll_action() {
    if let Action::Authenticate { ticket: t, .. } = action {
      ticket = Some(t);
    }
  }
  conn.handle_authenticated(NOW, ticket.unwrap(), Ok(Authorized::new(User(class))));
  let mut handler = NanHandler;
  while conn.wants_poll() {
    conn.poll_resolve(NOW, &mut handler, 8);
  }
  while let Transmit::Bytes(chunk) = conn.transmit() {
    let n = chunk.len();
    conn.handle_transmitted(NOW, n);
  }
  let mut saw_limit = false;
  while let Some(event) = conn.poll_event() {
    if event
      == (Event::LimitHit {
        limit: LimitKind::ResponseBytes,
      })
    {
      saw_limit = true;
    }
  }
  assert!(saw_limit);
}

#[test]
fn complete_in_later_read_under_backpressure_cancels_before_source_opens() {
  use core::{fmt, num::NonZeroU32};
  use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
  };

  use bytes_1::Bytes;
  use morandi_compiler::schema::Schema;
  use morandi_parser::graphql::Syntactic;
  use morandi_proto::{
    FieldRequest, Leaf, Owned, SourceField,
    coerce::{Build, Input, Literal, Refusal},
    json::{Error as JsonError, Json},
    session::{FieldCx, Resolution, Resolve, SourceCx, Space},
  };

  use crate::{
    Action, App, Authorized, ClassConfig, Connection, EndReason, Handler, Options, Principal,
    RequestContext, SchemaClass, SchemaSet, Ticket, Transmit,
  };

  #[derive(Clone)]
  struct User(SchemaClass);
  impl Principal for User {
    fn class(&self) -> SchemaClass {
      self.0
    }
    fn share_key(&self) -> &[u8] {
      b"user"
    }
  }
  struct SubSpace;
  impl Build for SubSpace {
    type Value = ();
    fn null(&mut self) {}
    fn int(&mut self, _: i32) {}
    fn float(&mut self, _: f64) {}
    fn string(&mut self, _: &str) {}
    fn boolean(&mut self, _: bool) {}
    fn enum_value(&mut self, _: &str) {}
    fn list(&mut self, _: Vec<()>) {}
    fn object(&mut self, _: Vec<(&str, ())>) {}
    fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<(), Refusal> {
      Err(Refusal::new("unsupported"))
    }
    fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<(), Refusal> {
      Err(Refusal::new("unsupported"))
    }
  }
  impl Space for SubSpace {
    fn is_null(&self, _: &()) -> bool {
      false
    }
    fn as_bool(&self, _: &()) -> Option<bool> {
      None
    }
    fn as_str<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }
    fn list_len(&self, _: &()) -> Option<usize> {
      None
    }
    fn list_item(&mut self, _: &(), _: usize) {}
    fn type_name<'a>(&'a self, _: &'a ()) -> Option<&'a str> {
      None
    }
    fn coerce_leaf(&mut self, _: (), _: Leaf<'_>) -> Option<()> {
      Some(())
    }

    fn write_leaf<W: fmt::Write>(&self, _: &(), json: &mut Json<W>) -> Result<(), JsonError> {
      json.null()
    }
  }
  enum SubApp {}
  impl App for SubApp {
    type Principal = User;
    type Value = ();
    type Space = SubSpace;
    type Peer = ();
  }
  struct SubHandler {
    sources: Arc<AtomicUsize>,
  }
  impl Resolve<'static, Bytes, SubSpace, RequestContext<SubApp>, Owned<Bytes>> for SubHandler {
    fn field(
      &mut self,
      _: &mut FieldCx<'_, Bytes, SubSpace, RequestContext<SubApp>>,
      _: &FieldRequest<'_, 'static, Bytes, (), Owned<Bytes>>,
    ) -> Resolution<()> {
      Resolution::Value(())
    }
    fn source(
      &mut self,
      _: &mut SourceCx<'_, Bytes, SubSpace, RequestContext<SubApp>>,
      _: &SourceField<'_, 'static, Bytes, (), Owned<Bytes>>,
    ) -> Resolution<(), ()> {
      self.sources.fetch_add(1, Ordering::Relaxed);
      Resolution::Pending
    }
  }
  impl Handler<SubApp> for SubHandler {
    fn begin(&mut self, _: &RequestContext<SubApp>) -> (SubSpace, ()) {
      (SubSpace, ())
    }
  }
  fn ws_masked_text(text: &str) -> Vec<u8> {
    const MASK: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];
    let payload = text.as_bytes();
    let mut out = vec![0x81, 0x80 | u8::try_from(payload.len()).unwrap()];
    out.extend_from_slice(&MASK);
    for (i, &b) in payload.iter().enumerate() {
      out.push(b ^ MASK[i % 4]);
    }
    out
  }
  fn feed(conn: &mut Connection<SubApp>, bytes: &[u8]) {
    let buf = conn.read_buffer().unwrap();
    buf[..bytes.len()].copy_from_slice(bytes);
    conn.handle_read(NOW, bytes.len());
  }
  fn drain(conn: &mut Connection<SubApp>) {
    while let Transmit::Bytes(chunk) = conn.transmit() {
      let n = chunk.len();
      conn.handle_transmitted(NOW, n);
    }
  }

  let sdl = "type Query { a: String } type Subscription { ticks: Int }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let mut set = SchemaSet::new();
  let class = set.insert(ClassConfig::new(schema));
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_rate_window(Duration::ZERO);
  let mut conn: Connection<SubApp> = Connection::new(Arc::new(options), Arc::new(set), NOW);
  let upgrade = "GET /graphql HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: graphql-transport-ws\r\n\r\n";
  feed(&mut conn, upgrade.as_bytes());
  drain(&mut conn);
  feed(&mut conn, &ws_masked_text(r#"{"type":"connection_init"}"#));
  let mut ticket: Option<Ticket> = None;
  while let Some(action) = conn.poll_action() {
    if let Action::Authenticate { ticket: t, .. } = action {
      ticket = Some(t);
    }
  }
  conn.handle_authenticated(NOW, ticket.unwrap(), Ok(Authorized::new(User(class))));
  drain(&mut conn);

  // 1. Subscribe `s` and open it with budget 0 so its source is not asked yet.
  let sources = Arc::new(AtomicUsize::new(0));
  let mut handler = SubHandler {
    sources: Arc::clone(&sources),
  };
  feed(
    &mut conn,
    &ws_masked_text(
      r#"{"id":"s","type":"subscribe","payload":{"query":"subscription { ticks }"}}"#,
    ),
  );
  conn.poll_resolve(NOW, &mut handler, 0);
  assert_eq!(sources.load(Ordering::Relaxed), 0);

  // 2. A GraphQL ping fills `tx` above high-water; a second ping queues behind it.
  feed(&mut conn, &ws_masked_text(r#"{"type":"ping"}"#));
  feed(&mut conn, &ws_masked_text(r#"{"type":"ping"}"#));
  // 3. `complete` arrives in a separate read while output stays blocked.
  feed(
    &mut conn,
    &ws_masked_text(r#"{"id":"s","type":"complete"}"#),
  );

  // 4. `poll_resolve` must not invoke `Resolve::source`; `s` was already cancelled.
  conn.poll_resolve(NOW, &mut handler, 1);
  assert_eq!(sources.load(Ordering::Relaxed), 0);
  let mut cancelled = false;
  while let Some(action) = conn.poll_action() {
    if matches!(
      action,
      Action::OpEnded {
        reason: EndReason::Cancelled,
        ..
      }
    ) {
      cancelled = true;
    }
  }
  assert!(cancelled);

  // 5. Behind a waiting `subscribe`, reading stops and a later `complete` does not overtake it.
  drain(&mut conn);
  feed(
    &mut conn,
    &ws_masked_text(
      r#"{"id":"s2","type":"subscribe","payload":{"query":"subscription { ticks }"}}"#,
    ),
  );
  conn.poll_resolve(NOW, &mut handler, 0);
  feed(&mut conn, &ws_masked_text(r#"{"type":"ping"}"#));
  // Waiting `subscribe` stops reading; `complete` for `s2` behind it must wait too.
  feed(
    &mut conn,
    &ws_masked_text(r#"{"id":"s3","type":"subscribe","payload":{"query":"{ a }"}}"#),
  );
  feed(
    &mut conn,
    &ws_masked_text(r#"{"id":"s2","type":"complete"}"#),
  );
  let mut ended_early = false;
  while let Some(action) = conn.poll_action() {
    if matches!(action, Action::OpEnded { .. }) {
      ended_early = true;
    }
  }
  assert!(!ended_early);
}
