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
  use morandi_proto::{
    FieldRequest, Leaf, Owned, SourceField,
    coerce::{Build, Input, Literal, Refusal},
    json::{Error as JsonError, Json},
    session::{FieldCx, Resolution, Resolve, ResolveToken, Space},
  };
  use morandi_compiler::schema::Schema;
  use morandi_parser::graphql::Syntactic;

  use crate::{
    Action, App, Authorized, ClassConfig, Handler, LimitKind, Principal, RequestContext,
    SchemaClass, Ticket, WriteLeaf,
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
  }

  impl WriteLeaf for WsSpace {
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
      _: &mut FieldCx<'_, Bytes, WsSpace, RequestContext<WsApp>>,
      _: &SourceField<'_, 'static, Bytes, Val, Owned<Bytes>>,
    ) -> Resolution<()> {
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

  fn open_ws(schemas: Arc<SchemaSet>, class: SchemaClass) -> Connection<WsApp> {
    let options = Options::new().with_response_bytes_max(NonZeroU32::new(131_072).unwrap());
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
    let mut conn = open_ws(Arc::clone(&schemas), class);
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
    let mut conn = open_ws(Arc::clone(&schemas), class);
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
    let mut conn = open_ws(schemas, class);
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
}
