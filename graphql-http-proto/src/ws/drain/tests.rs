use core::time::Duration;
use std::sync::Arc;

use ::fulmar::proto::{h1::Item, websocket::negotiation::Negotiated};
use bytes_1::Bytes;
use morandi_proto::session::{OperationKind, SessionLimits};

use crate::{
  Instant, Options, RequestHead,
  app::tests::MockApp,
  binding::Ops,
  fulmar::build::Protos,
  http::exchange::Running,
  ws::socket::{FallbackForm, Socket, SocketOp, SocketStage},
};

fn socket() -> Socket<MockApp> {
  let protos = Protos::new(&Options::new());
  let mut h1 = protos.h1();
  let mut items = h1.handle(b"GET /graphql HTTP/1.1\r\nHost: x\r\n\r\n");
  let Some(Item::Head { view, .. }) = items.next().unwrap() else {
    panic!("no head");
  };
  let now = Instant::from_duration(Duration::ZERO);
  Socket::new(
    protos.ws(&Negotiated::none(), now),
    protos.ws_assembler(),
    Arc::new(RequestHead::keep(&view)),
    None,
    None,
    0,
  )
}

/// A socket on which one operation of `kind` runs.
fn running(kind: OperationKind) -> Socket<MockApp> {
  let mut ops = Ops::<MockApp>::new(SessionLimits::new(1));
  let op = ops.reserve(None).unwrap();
  let run = Running {
    op,
    kind,
    source: Bytes::new(),
  };
  let mut socket = socket();
  let record = SocketOp::new("1".into(), SocketStage::Running(run));
  socket.ops.insert(op, record);
  socket
}

#[test]
fn only_a_mutation_is_owed() {
  assert!(!socket().owes(0));
  assert!(running(OperationKind::Mutation).owes(0));
  // Whatever of theirs is queued, nobody waits for it.
  assert!(!running(OperationKind::Subscription).owes(0));
  assert!(!running(OperationKind::Query).owes(0));
}

#[test]
fn fallback_form_decides_before_begun_subscription_and_answered() {
  for (kind, answered, replaces_result, want) in [
    (
      OperationKind::Query,
      false,
      false,
      FallbackForm::BegunExecution,
    ),
    (
      OperationKind::Query,
      false,
      true,
      FallbackForm::BegunExecution,
    ),
    (OperationKind::Query, true, false, FallbackForm::Answered),
    (
      OperationKind::Mutation,
      false,
      false,
      FallbackForm::BegunExecution,
    ),
    (
      OperationKind::Mutation,
      false,
      true,
      FallbackForm::BegunExecution,
    ),
    (OperationKind::Mutation, true, false, FallbackForm::Answered),
    (
      OperationKind::Subscription,
      false,
      false,
      FallbackForm::BegunSubscription,
    ),
    (
      OperationKind::Subscription,
      false,
      true,
      FallbackForm::BegunExecution,
    ),
  ] {
    let mut sock = running(kind);
    let record = sock.ops.values_mut().next().unwrap();
    if answered {
      record.mark_answered();
    }
    let got = record.fallback_form(replaces_result);
    assert_eq!(
      got, want,
      "{kind:?} answered={answered} replaces_result={replaces_result}"
    );
  }
  // `mark_answered` does not mark subscriptions, which can emit multiple events.
  let mut sub = running(OperationKind::Subscription);
  let record = sub.ops.values_mut().next().unwrap();
  record.mark_answered();
  assert_eq!(record.fallback_form(false), FallbackForm::BegunSubscription);
}

#[test]
fn the_last_message_of_a_mutation_is_owed_until_it_is_written() {
  let mut socket = socket();
  socket.last_told = 10;
  assert!(socket.owes(9));
  assert!(!socket.owes(10));
}

#[test]
fn accept_socket_does_not_rescan_deferred_messages() {
  use core::{fmt, num::NonZeroU32};

  use morandi_compiler::schema::Schema;
  use morandi_parser::graphql::Syntactic;
  use morandi_proto::{
    Leaf,
    coerce::{Build, Input, Literal, Refusal},
    json::{Error as JsonError, Json},
    session::Space,
  };

  use crate::{
    Action, App, Authorized, ClassConfig, Connection, Now, Principal, SchemaClass, SchemaSet,
    Ticket, Transmit,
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
  struct EmptySpace;
  impl Build for EmptySpace {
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
  impl Space for EmptySpace {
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
  enum EmptyApp {}
  impl App for EmptyApp {
    type Principal = User;
    type Value = ();
    type Space = EmptySpace;
    type Peer = ();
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

  let now = Now {
    mono: Instant::from_duration(Duration::ZERO),
    unix: 1_700_000_000,
  };
  let sdl = "type Query { a: String }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let mut set = SchemaSet::new();
  let class = set.insert(ClassConfig::new(schema));
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_rate_window(Duration::ZERO);
  let mut conn: Connection<EmptyApp> = Connection::new(Arc::new(options), Arc::new(set), now);
  let upgrade = "GET /graphql HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: graphql-transport-ws\r\n\r\n";
  let buf = conn.read_buffer().unwrap();
  buf[..upgrade.len()].copy_from_slice(upgrade.as_bytes());
  conn.handle_read(now, upgrade.len());
  while let Transmit::Bytes(chunk) = conn.transmit() {
    let n = chunk.len();
    conn.handle_transmitted(now, n);
  }
  let mut input = Vec::new();
  for _ in 0..32 {
    input.extend_from_slice(&ws_masked_text(r#"{"type":"ping"}"#));
  }
  input.extend_from_slice(&ws_masked_text(r#"{"type":"connection_init"}"#));
  let buf = conn.read_buffer().unwrap();
  buf[..input.len()].copy_from_slice(&input);
  conn.handle_read(now, input.len());

  let mut ticket: Option<Ticket> = None;
  while let Some(action) = conn.poll_action() {
    if let Action::Authenticate { ticket: t, .. } = action {
      ticket = Some(t);
    }
  }
  // Deferred pings are already encoded in `deferred` (no `before_ack` field to rescan). Place a
  // sentinel `subscribe` with `before_ack = false` in `waiting` to verify `accept_socket` does not
  // perform an O(N) pass resetting `before_ack` on queued messages.
  let socket = conn.phase.socket_mut().expect("socket open");
  assert_eq!(socket.deferred.len(), 31);
  let head = Arc::clone(&socket.head);
  let sentinel = crate::ws::message::read(
    r#"{"id":"1","type":"subscribe","payload":{"query":"{ a }"}}"#,
    64,
    &head,
  );
  socket.waiting.push_back(crate::ws::socket::QueuedMessage {
    parsed: sentinel,
    before_ack: false,
    octets: 0,
  });

  conn.handle_authenticated(now, ticket.unwrap(), Ok(Authorized::new(User(class))));
  let socket = conn.phase.socket().expect("socket open");
  assert_eq!(socket.deferred.len(), 31);
  assert_eq!(socket.waiting.len(), 1);
  assert!(!socket.waiting[0].before_ack);
}

#[test]
fn deferred_pings_keep_memory_bounded_by_ceiling() {
  use core::{fmt, num::NonZeroU32};

  use morandi_compiler::schema::Schema;
  use morandi_parser::graphql::Syntactic;
  use morandi_proto::{
    Leaf,
    coerce::{Build, Input, Literal, Refusal},
    json::{Error as JsonError, Json},
    session::Space,
  };

  use crate::{
    Action, App, Authorized, ClassConfig, Connection, Now, Principal, SchemaClass, SchemaSet,
    Ticket, Transmit,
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
  struct EmptySpace;
  impl Build for EmptySpace {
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
  impl Space for EmptySpace {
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
  enum EmptyApp {}
  impl App for EmptyApp {
    type Principal = User;
    type Value = ();
    type Space = EmptySpace;
    type Peer = ();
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

  let now = Now {
    mono: Instant::from_duration(Duration::ZERO),
    unix: 1_700_000_000,
  };
  let sdl = "type Query { a: String }";
  let parsed = Syntactic::new().type_system_document(sdl, &mut ()).unwrap();
  let schema = Arc::new(Schema::build(parsed.document()).unwrap());
  let mut set = SchemaSet::new();
  let class = set.insert(ClassConfig::new(schema));
  let chunk = 16_384_u32;
  let max_message = 65_536_u32;
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_ws_feed_chunk(NonZeroU32::new(chunk).unwrap())
    .with_ws_max_message(NonZeroU32::new(max_message).unwrap())
    .with_ws_keepalive(None)
    .with_rate_window(Duration::ZERO);
  let mut conn: Connection<EmptyApp> = Connection::new(Arc::new(options), Arc::new(set), now);
  let upgrade = "GET /graphql HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: graphql-transport-ws\r\n\r\n";
  let buf = conn.read_buffer().unwrap();
  buf[..upgrade.len()].copy_from_slice(upgrade.as_bytes());
  conn.handle_read(now, upgrade.len());
  while let Transmit::Bytes(chunk) = conn.transmit() {
    let n = chunk.len();
    conn.handle_transmitted(now, n);
  }
  let init = ws_masked_text(r#"{"type":"connection_init"}"#);
  let buf = conn.read_buffer().unwrap();
  buf[..init.len()].copy_from_slice(&init);
  conn.handle_read(now, init.len());
  let mut ticket: Option<Ticket> = None;
  while let Some(action) = conn.poll_action() {
    if let Action::Authenticate { ticket: t, .. } = action {
      ticket = Some(t);
    }
  }
  conn.handle_authenticated(now, ticket.unwrap(), Ok(Authorized::new(User(class))));
  while let Transmit::Bytes(chunk) = conn.transmit() {
    let n = chunk.len();
    conn.handle_transmitted(now, n);
  }

  // Feed 6,000 minimal 15-octet pings (90,000 payload bytes > 81,920 ceiling) while output stays
  // blocked above high water.
  let ping = ws_masked_text(r#"{"type":"ping"}"#);
  let total = ping.repeat(6_000);
  let mut rest = total.as_slice();
  while !rest.is_empty() {
    let Some(buf) = conn.read_buffer() else {
      break;
    };
    let n = buf.len().min(rest.len());
    buf[..n].copy_from_slice(&rest[..n]);
    rest = &rest[n..];
    conn.handle_read(now, n);
  }

  let socket = conn.phase.socket().expect("socket open");
  let deferred_count = socket.deferred.len();
  assert!(
    deferred_count > 4_000,
    "expected >4,000 deferred pings, got {deferred_count}"
  );
  let ceiling = usize::try_from(chunk).unwrap() + usize::try_from(max_message).unwrap();
  let storage = socket.deferred.storage_bytes();
  assert!(
    storage <= ceiling.saturating_mul(3),
    "deferred ping storage ({storage} bytes for {deferred_count} pings) exceeded 3x ceiling ({ceiling})"
  );

  // Draining all queued and buffered pings emits every `{"type":"pong"}` and releases the
  // deferred buffer back to zero capacity.
  let mut drained_frames = Vec::new();
  loop {
    let mut progress = false;
    while let Transmit::Bytes(bytes) = conn.transmit() {
      drained_frames.extend_from_slice(bytes);
      let n = bytes.len();
      conn.handle_transmitted(now, n);
      progress = true;
    }
    while !rest.is_empty() {
      let Some(buf) = conn.read_buffer() else {
        break;
      };
      let n = buf.len().min(rest.len());
      buf[..n].copy_from_slice(&rest[..n]);
      rest = &rest[n..];
      conn.handle_read(now, n);
      progress = true;
    }
    if !progress {
      break;
    }
  }
  let pong_frame = [0x81_u8, 15]
    .into_iter()
    .chain(*b"{\"type\":\"pong\"}")
    .collect::<Vec<u8>>();
  assert_eq!(drained_frames.len(), pong_frame.len() * 6_000);
  assert!(
    drained_frames
      .chunks_exact(pong_frame.len())
      .all(|chunk| chunk == pong_frame.as_slice())
  );
  let socket = conn.phase.socket().expect("socket open");
  assert_eq!(socket.deferred.len(), 0);
  assert_eq!(socket.deferred.storage_bytes(), 0);

  // Deferred pings with object, null, and omitted payloads round-trip FIFO.
  let mut payload_batch = ws_masked_text(r#"{"type":"ping","payload":{"n":1}}"#);
  payload_batch.extend_from_slice(&ws_masked_text(r#"{"type":"ping","payload":{"n":2}}"#));
  payload_batch.extend_from_slice(&ws_masked_text(r#"{"type":"ping","payload":null}"#));
  payload_batch.extend_from_slice(&ws_masked_text(r#"{"type":"ping"}"#));
  let buf = conn.read_buffer().unwrap();
  buf[..payload_batch.len()].copy_from_slice(&payload_batch);
  conn.handle_read(now, payload_batch.len());
  assert_eq!(conn.phase.socket().expect("socket open").deferred.len(), 3);
  let mut out = Vec::new();
  while let Transmit::Bytes(bytes) = conn.transmit() {
    out.extend_from_slice(bytes);
    let n = bytes.len();
    conn.handle_transmitted(now, n);
  }
  let mut expected = Vec::new();
  for text in [
    r#"{"type":"pong","payload":{"n":1}}"#,
    r#"{"type":"pong","payload":{"n":2}}"#,
    r#"{"type":"pong"}"#,
    r#"{"type":"pong"}"#,
  ] {
    expected.push(0x81);
    expected.push(u8::try_from(text.len()).unwrap());
    expected.extend_from_slice(text.as_bytes());
  }
  assert_eq!(out, expected);

  // A subscribed operation still in `SocketStage::Ready` (before `poll_resolve` opens it) is
  // before execution and classifies as `FallbackForm::BeforeExecution`.
  let sub = ws_masked_text(r#"{"id":"r","type":"subscribe","payload":{"query":"{ a }"}}"#);
  let buf = conn.read_buffer().unwrap();
  buf[..sub.len()].copy_from_slice(&sub);
  conn.handle_read(now, sub.len());
  let record = conn
    .phase
    .socket()
    .expect("socket open")
    .ops
    .values()
    .next()
    .expect("ready op queued");
  assert!(matches!(record.stage, SocketStage::Ready { .. }));
  assert_eq!(record.fallback_form(false), FallbackForm::BeforeExecution);
}
