//! An open WebSocket: what the client sent is read in order, and what the server says is queued.

use core::{mem, time::Duration};
use std::{
  boxed::Box,
  collections::{BTreeMap, VecDeque},
  sync::Arc,
  vec::Vec,
};

use ::fulmar::proto::websocket::connection::Event as Frame;
use bytes_1::Bytes;
use morandi_proto::{
  json::Tape,
  session::{OpId, OperationKind},
};

use crate::{
  App, Connection, EndReason, Instant, RequestHead, Ticket, TransportState,
  binding::{BoundHandle, Pending, Prepared, Term},
  connection::{
    outlive::Spared,
    phase::{Opened, Phase},
    waits::Bound,
  },
  fulmar::{
    build::Proto,
    respond::RespondError,
    ws_message::{Assembled, WsAssembler},
  },
  http::{encode, exchange::Running, op::unopened},
  time::WsInstant,
  ws::{
    close::Code,
    message::{self, ClientMessage},
  },
};

/// The longest frame websocket-proto writes by itself: a control frame's header and its payload.
const FRAME_MAX: usize = 127;

/// The RFC 6455 opcode for a Close control frame.
const CLOSE_OPCODE: u8 = 0x8;

/// Tracks RFC 6455 wire frame boundaries across `feed` slices so a partial data-frame header fed
/// before `connection_ack` stays classified as pre-acknowledgement before `MessageStart`.
#[derive(Clone, Copy, Debug)]
pub(super) enum FrameWire {
  Header { buf: [u8; 10], seen: u8 },
  Payload { remaining: u64, control: bool },
}

impl FrameWire {
  pub(super) const fn new() -> Self {
    Self::Header {
      buf: [0; 10],
      seen: 0,
    }
  }

  /// Whether the wire cursor is inside a data frame (header or payload).
  pub(super) const fn in_data_frame(&self) -> bool {
    match self {
      Self::Header { seen: 0, .. } => false,
      Self::Header { buf, .. } => {
        let [b0, ..] = *buf;
        (b0 & 0x08) == 0
      }
      Self::Payload { control, .. } => !*control,
    }
  }

  /// Advances the wire frame cursor across `bytes` before unmasking.
  pub(super) fn advance(&mut self, mut bytes: &[u8]) {
    while !bytes.is_empty() {
      match self {
        Self::Payload { remaining, .. } => {
          let available = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
          let take_u64 = (*remaining).min(available);
          let take = usize::try_from(take_u64).unwrap_or(bytes.len());
          bytes = bytes.get(take..).unwrap_or(&[]);
          *remaining = remaining.saturating_sub(take_u64);
          if *remaining == 0 {
            *self = Self::new();
          }
        }
        Self::Header { buf, seen } => {
          if *seen < 2 {
            let need = usize::from(2_u8.saturating_sub(*seen));
            let take = need.min(bytes.len());
            let start = usize::from(*seen);
            let end = start.saturating_add(take);
            if let (Some(dst), Some(src)) = (buf.get_mut(start..end), bytes.get(..take)) {
              dst.copy_from_slice(src);
            }
            *seen = seen.saturating_add(u8::try_from(take).unwrap_or(0));
            bytes = bytes.get(take..).unwrap_or(&[]);
            if *seen < 2 {
              return;
            }
          }
          let [b0, b1, ..] = *buf;
          let control = (b0 & 0x08) != 0;
          let masked = (b1 & 0x80) != 0;
          let len7 = b1 & 0x7f;
          let ext: u8 = if len7 < 126 {
            0
          } else if len7 == 126 {
            2
          } else {
            8
          };
          let base_len = 2_u8.saturating_add(ext);
          let header_len = base_len.saturating_add(if masked { 4 } else { 0 });
          if *seen < base_len {
            let need = usize::from(base_len.saturating_sub(*seen));
            let take = need.min(bytes.len());
            let start = usize::from(*seen);
            let end = start.saturating_add(take);
            if let (Some(dst), Some(src)) = (buf.get_mut(start..end), bytes.get(..take)) {
              dst.copy_from_slice(src);
            }
            *seen = seen.saturating_add(u8::try_from(take).unwrap_or(0));
            bytes = bytes.get(take..).unwrap_or(&[]);
            if *seen < base_len {
              return;
            }
          }
          if *seen < header_len {
            let need = usize::from(header_len.saturating_sub(*seen));
            let take = need.min(bytes.len());
            *seen = seen.saturating_add(u8::try_from(take).unwrap_or(0));
            bytes = bytes.get(take..).unwrap_or(&[]);
            if *seen < header_len {
              return;
            }
          }
          let [_, _, b2, b3, b4, b5, b6, b7, b8, b9] = *buf;
          let payload_len = if len7 < 126 {
            u64::from(len7)
          } else if len7 == 126 {
            u64::from(u16::from_be_bytes([b2, b3]))
          } else {
            u64::from_be_bytes([b2, b3, b4, b5, b6, b7, b8, b9])
          };
          if payload_len == 0 {
            *self = Self::new();
          } else {
            *self = Self::Payload {
              remaining: payload_len,
              control,
            };
          }
        }
      }
    }
  }
}

/// One parsed client message waiting to be acted on.
///
/// A GraphQL `ping` that arrives behind a blocked post-acknowledgement `subscribe` in the same
/// feed slice stays here with its parsed `Tape` until output room returns. Reading stops while
/// that `subscribe` waits at the front of `waiting`, so at most the pings of one `ws_feed_chunk`
/// slice can sit here.
pub(super) struct QueuedMessage {
  pub(super) parsed: Result<ClientMessage, message::Invalid>,
  /// Whether any octet of this message arrived before `connection_ack` was transmitted.
  pub(super) before_ack: bool,
  /// Payload octets of the assembled text message (0 for binary), for unread memory accounting.
  pub(super) octets: usize,
}

/// Deferred GraphQL `pong` answers queued while output is full, stored in one contiguous byte
/// queue with per-answer lengths beside it so deferring many small pings makes no per-ping heap
/// allocation.
pub(super) struct DeferredPongs {
  /// Concatenated encoded JSON `pong` texts, in FIFO order.
  octets: VecDeque<u8>,
  /// Byte length of each queued `pong` in `octets`, in FIFO order.
  lengths: VecDeque<u32>,
}

impl DeferredPongs {
  pub(super) const fn new() -> Self {
    Self {
      octets: VecDeque::new(),
      lengths: VecDeque::new(),
    }
  }

  pub(super) fn is_empty(&self) -> bool {
    self.lengths.is_empty()
  }

  #[cfg(all(test, feature = "std"))]
  pub(super) fn len(&self) -> usize {
    self.lengths.len()
  }

  /// Encoded `pong` octets currently held in the buffer.
  pub(super) fn held_octets(&self) -> usize {
    self.octets.len()
  }

  /// Total heap capacity owned by the byte and length buffers, in bytes.
  #[cfg(all(test, feature = "std"))]
  pub(super) fn storage_bytes(&self) -> usize {
    self.octets.capacity().saturating_add(
      self
        .lengths
        .capacity()
        .saturating_mul(core::mem::size_of::<u32>()),
    )
  }

  /// Encodes `ping`'s `pong` answer directly into the flat buffer and records its length.
  pub(super) fn push(&mut self, ping: &Tape) {
    let before = self.octets.len();
    encode::write_pong_into(&mut self.octets, message::payload(ping));
    let written = self.octets.len().saturating_sub(before);
    let len = u32::try_from(written).unwrap_or(u32::MAX);
    self.lengths.push_back(len);
  }

  /// Pops the oldest deferred `pong` into `dst` (replacing its contents). Returns `false` when
  /// empty, and releases the underlying buffers once drained.
  pub(super) fn pop_into(&mut self, dst: &mut Vec<u8>) -> bool {
    let Some(len) = self.lengths.pop_front() else {
      return false;
    };
    let len = usize::try_from(len).unwrap_or(usize::MAX);
    dst.clear();
    let (front, back) = self.octets.as_slices();
    let first = len.min(front.len());
    if let Some(slice) = front.get(..first) {
      dst.extend_from_slice(slice);
    }
    let rest = len.saturating_sub(first);
    if rest > 0
      && let Some(slice) = back.get(..rest)
    {
      dst.extend_from_slice(slice);
    }
    self.octets.drain(..len.min(self.octets.len()));
    if self.lengths.is_empty() {
      self.clear();
    }
    true
  }

  /// Drops all deferred `pong`s and releases their buffer capacity.
  pub(super) fn clear(&mut self) {
    self.octets.clear();
    self.octets.shrink_to_fit();
    self.lengths.clear();
    self.lengths.shrink_to_fit();
  }
}

/// The WebSocket phase of a connection.
pub(crate) struct Socket<A: App> {
  pub(super) proto: Proto,
  /// The head of the upgrade request, which every operation runs with.
  pub(super) head: Arc<RequestHead>,
  /// The `Authorization` of the upgrade request, until the application is asked about it.
  pub(super) credential: Option<Box<[u8]>>,
  pub(super) assembler: WsAssembler,
  /// The messages that were not acted on yet, in arrival order.
  pub(super) waiting: VecDeque<QueuedMessage>,
  /// Encoded GraphQL `pong` answers deferred while `tx` is above high-water, drained FIFO once
  /// room returns without holding per-ping `Tape` allocations.
  pub(super) deferred: DeferredPongs,
  /// Sum of `octets` across `waiting`.
  waiting_octets: usize,
  /// How many messages have come whole.
  messages: u64,
  pub(crate) state: State<A>,
  /// A `connection_ack` is owed.
  pub(crate) ack: bool,
  /// How many octets had been queued once `connection_ack` was placed in `tx`.
  /// Inbound messages arriving while `tx.written() < ack_at` remain pre-acknowledgement.
  pub(crate) ack_at: Option<u64>,
  /// How many octets had been queued once the 101 Switching Protocols head was placed in `tx`.
  /// `init_timeout` starts once `tx.written() >= upgraded_at`.
  pub(crate) upgraded_at: u64,
  /// How many octets had been queued once our Close frame was placed in `tx`.
  /// `ws_close_timeout` starts once `tx.written() >= close_at`.
  pub(crate) close_at: Option<u64>,
  /// When client EOF was observed on this socket, even if preceding input still waited to be read.
  pub(crate) eof_at: Option<Instant>,
  /// Leading octets of `Connection::input` that arrived before `connection_ack` was transmitted.
  pub(crate) pre_ack_input: usize,
  /// Wire frame cursor matching `proto` for partial pre-ack data-frame headers.
  pub(super) frame_wire: FrameWire,
  /// Whether the message currently being assembled started from pre-ack input.
  pub(super) in_flight_before_ack: bool,
  /// Whether a Close frame is queued in `proto` and has not yet been moved into `tx`.
  pub(super) close_owed: bool,
  /// Every operation that is reserved or open.
  pub(super) ops: BTreeMap<OpId, SocketOp<A>>,
  /// The operations that wait to be opened, in arrival order. The order of `ops` is another, since
  /// an id is made of a place that is used again. Cancelled entries are skipped lazily on pop.
  pub(super) ready: VecDeque<OpId>,
  /// Number of live `SocketStage::Ready` operations currently in `ops`.
  pub(super) ready_live: usize,
  /// Number of linear scans over `ready` performed during compaction.
  #[cfg(all(test, feature = "std"))]
  pub(crate) ready_scans: usize,
  /// Number of client message parses performed on this socket.
  #[cfg(all(test, feature = "std"))]
  pub(crate) message_parses: usize,
  /// How many octets the connection had queued once the last message of a mutation was among them.
  /// No other operation's message counts, or a client that does not read its events would hold a
  /// revoked socket open.
  pub(super) last_told: u64,
  /// How many octets had been queued once the last keepalive ping was placed in `tx`. No second
  /// keepalive ping is queued while `tx.written() < ping_until`.
  pub(crate) ping_until: u64,
}

/// How far a socket is.
pub(crate) enum State<A: App> {
  /// The client has not sent its `connection_init`.
  AwaitingInit,
  /// The application was asked who sent it.
  Authenticating { pending: Pending },
  /// Operations run, under this principal.
  Acked { bound: BoundHandle<A> },
  /// It closes when the mutations that had begun are through. No principal is held, so nothing new
  /// can be prepared. Each of those mutations has its own share.
  Draining(Drain),
  /// Nothing more is read or said, apart from what the closing itself takes.
  Closing,
}

/// How a socket drains.
#[derive(Clone)]
pub(crate) struct Drain {
  /// The ticket its principal was answered for, which a revocation still names it by.
  pub(super) ticket: Ticket,
  /// When that principal's credential ends. The socket still closes over it.
  term: Option<Term>,
  /// What it closes with: that the principal is gone, or that the server is.
  pub(super) code: Code,
  /// What a mutation ends as that does not finish in time.
  pub(super) why: EndReason,
  /// How long it may take, where the grace of a shutdown is not what says that.
  pub(super) bound: Option<Bound>,
}

impl Drain {
  pub(crate) const fn ticket(&self) -> Ticket {
    self.ticket
  }

  /// The time its mutations have. `None` where the grace of a shutdown is what says that.
  pub(crate) fn spared(&self) -> Option<Spared> {
    self.bound.map(|until| Spared {
      until,
      why: self.why,
    })
  }
}

/// One operation of a socket.
pub(crate) struct SocketOp<A: App> {
  /// The client's own id for it.
  pub(super) id: Box<str>,
  /// Its client has completed it, and hears nothing more of it. The id may name another by now.
  pub(super) silent: bool,
  /// A query or mutation whose own `next` result has already been queued, leaving only `complete`
  /// owed.
  pub(super) answered: bool,
  pub(super) stage: SocketStage<A>,
}

impl<A: App> SocketOp<A> {
  pub(super) const fn new(id: Box<str>, stage: SocketStage<A>) -> Self {
    Self {
      id,
      silent: false,
      answered: false,
      stage,
    }
  }

  /// Whether it is a mutation that has begun.
  pub(super) const fn is_begun_mutation(&self) -> bool {
    match &self.stage {
      SocketStage::Running(run) => run.begun_mutation(),
      SocketStage::Ready { .. } => false,
    }
  }

  /// Records that this operation's own `next` has been queued (for a query or mutation, whose sole
  /// result is now delivered and only `complete` remains owed).
  pub(super) fn mark_answered(&mut self) {
    if matches!(
      &self.stage,
      SocketStage::Running(run)
        if matches!(run.kind, OperationKind::Query | OperationKind::Mutation)
    ) {
      self.answered = true;
    }
  }

  /// How a synthetic server error message is framed for this operation.
  pub(super) const fn fallback_form(&self, replaces_result: bool) -> FallbackForm {
    FallbackForm::of(&self.stage, self.answered, replaces_result)
  }
}

/// How a synthetic server error message is framed for a WebSocket operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum FallbackForm {
  /// Before execution began (not yet opened, or a subscription source that failed to open):
  /// sends `error` (`GraphQLError[]`), without `data` or `complete`.
  BeforeExecution,
  /// A query or mutation whose execution has begun, or a subscription event whose result is
  /// replaced on `Offer::Next`: sends `next` carrying `{"data":null,"errors":[{"message":…}]}`
  /// followed by `complete`.
  BegunExecution,
  /// A subscription that has begun and ended without replacing an event (source failure after
  /// opening, or a cut): sends `error` (`GraphQLError[]`), without `data` or `complete`.
  BegunSubscription,
  /// A query or mutation whose own `next` result was already queued: only `complete` is owed, and
  /// no second `next` or `error` is sent.
  Answered,
}

impl FallbackForm {
  /// Decides how a synthetic server error message is framed from the operation's `stage`, whether
  /// its sole `next` result was already queued (`answered`), and whether the message replaces an
  /// executed result (`Offer::Next(TooLarge | Unwritable)`).
  pub(super) const fn of<A: App>(
    stage: &SocketStage<A>,
    answered: bool,
    replaces_result: bool,
  ) -> Self {
    match stage {
      SocketStage::Ready { .. } => Self::BeforeExecution,
      SocketStage::Running(run) => match run.kind {
        OperationKind::Query | OperationKind::Mutation if answered => Self::Answered,
        OperationKind::Query | OperationKind::Mutation => Self::BegunExecution,
        OperationKind::Subscription if replaces_result => Self::BegunExecution,
        OperationKind::Subscription => Self::BegunSubscription,
      },
    }
  }
}

#[allow(
  clippy::large_enum_variant,
  reason = "each stands in a node of its own, and moves once"
)]
pub(crate) enum SocketStage<A: App> {
  /// It waits to be opened.
  Ready {
    prepared: Prepared<A>,
    /// The query, for the places its errors point at.
    source: Bytes,
  },
  Running(Running),
}

impl<A: App> Socket<A> {
  pub(crate) const fn new(
    proto: Proto,
    assembler: WsAssembler,
    head: Arc<RequestHead>,
    credential: Option<Box<[u8]>>,
    eof_at: Option<Instant>,
    pre_ack_input: usize,
  ) -> Self {
    Self {
      proto,
      head,
      credential,
      assembler,
      waiting: VecDeque::new(),
      deferred: DeferredPongs::new(),
      waiting_octets: 0,
      messages: 0,
      state: State::AwaitingInit,
      ack: false,
      ack_at: None,
      upgraded_at: 0,
      close_at: None,
      eof_at,
      pre_ack_input,
      frame_wire: FrameWire::new(),
      in_flight_before_ack: false,
      close_owed: false,
      ops: BTreeMap::new(),
      ready: VecDeque::new(),
      ready_live: 0,
      #[cfg(all(test, feature = "std"))]
      ready_scans: 0,
      #[cfg(all(test, feature = "std"))]
      message_parses: 0,
      last_told: 0,
      ping_until: 0,
    }
  }

  /// The drain bound that began when the client disconnected with EOF while preceding input still
  /// waited behind backpressure and at least one begun mutation is running.
  pub(crate) fn eof_spared(&self, drain_timeout: Duration) -> Option<Spared> {
    let eof_at = self.eof_at?;
    self.mutations().next()?;
    Some(Spared {
      until: Bound::after(drain_timeout, eof_at),
      why: EndReason::Closed,
    })
  }

  /// The principal its operations run under.
  pub(crate) const fn bound(&self) -> Option<&BoundHandle<A>> {
    match &self.state {
      State::Acked { bound } => Some(bound),
      State::AwaitingInit | State::Authenticating { .. } | State::Draining(_) | State::Closing => {
        None
      }
    }
  }

  /// When the credential ends that the socket runs or drains under. `None` once it drains for that
  /// very end, or for a revocation.
  pub(crate) fn term(&self) -> Option<&Term> {
    match &self.state {
      State::Acked { bound } => bound.term(),
      State::Draining(drain) if drain.code != Code::FORBIDDEN => drain.term.as_ref(),
      State::Draining(_) | State::AwaitingInit | State::Authenticating { .. } | State::Closing => {
        None
      }
    }
  }

  /// How it drains, if it does.
  pub(crate) const fn drain(&self) -> Option<&Drain> {
    match &self.state {
      State::Draining(drain) => Some(drain),
      State::AwaitingInit | State::Authenticating { .. } | State::Acked { .. } | State::Closing => {
        None
      }
    }
  }

  /// Whether the socket is still in its pre-acknowledgement phase (`AwaitingInit` or
  /// `Authenticating`).
  pub(crate) const fn is_pre_ack(&self) -> bool {
    matches!(
      self.state,
      State::AwaitingInit | State::Authenticating { .. }
    )
  }

  /// Single phase predicate answering whether `connection_ack` has not yet been transmitted to the
  /// client: still pre-ack, acknowledgement is owed, or its queued bytes have not all been written.
  pub(crate) fn before_ack_written(&self, written: u64) -> bool {
    self.is_pre_ack() || self.ack || self.ack_at.is_some_and(|at| written < at)
  }

  /// Whether the socket awaits `connection_init` and its `101` upgrade head has been written.
  pub(crate) const fn awaits_init_at(&self, written: u64) -> bool {
    self.awaits_init() && written >= self.upgraded_at
  }

  /// Whether our Close frame has been written and `ws_close_timeout` should run.
  pub(crate) fn awaits_close_at(&self, written: u64) -> bool {
    self.close_at.is_some_and(|at| written >= at)
  }

  /// Total unread message octets currently held in `waiting`, deferred `pong`s, and the in-flight
  /// assembler buffer.
  pub(crate) fn held_octets(&self) -> usize {
    self.whole_octets().saturating_add(self.in_flight())
  }

  /// Octets of messages that came whole and were not acted on, and of the pongs that are owed.
  pub(crate) fn whole_octets(&self) -> usize {
    self
      .waiting_octets
      .saturating_add(self.deferred.held_octets())
  }

  /// Octets of the message that has not come whole.
  pub(crate) fn in_flight(&self) -> usize {
    self.assembler.in_flight()
  }

  /// Whether a message has begun, by the first octet of its first frame, and not ended.
  pub(crate) const fn is_in_a_message(&self) -> bool {
    self.assembler.in_message() || self.frame_wire.in_data_frame()
  }

  /// Whether `unread`, which is not empty, begins in a control frame, and no message has begun.
  pub(crate) fn is_at_a_control_frame(&self, unread: &[u8]) -> bool {
    const CONTROL: u8 = 0x08;
    let first = match &self.frame_wire {
      FrameWire::Payload { control, .. } => return *control && !self.assembler.in_message(),
      FrameWire::Header { seen: 0, .. } => unread.first().copied(),
      FrameWire::Header {
        buf: [first, ..], ..
      } => Some(*first),
    };
    !self.assembler.in_message() && first.is_some_and(|first| first & CONTROL != 0)
  }

  /// How many messages have come whole.
  pub(crate) const fn messages(&self) -> u64 {
    self.messages
  }

  /// Gives up the principal and drains, if operations ran under one. Answers whether it does.
  pub(super) fn start_draining(
    &mut self,
    code: Code,
    why: EndReason,
    bound: Option<Bound>,
  ) -> bool {
    match mem::replace(&mut self.state, State::Closing) {
      State::Acked { bound: principal } => {
        let term = principal.term().cloned();
        self.ack = false;
        self.ack_at = None;
        self.state = State::Draining(Drain {
          ticket: principal.into_ticket(),
          term,
          code,
          why,
          bound,
        });
        true
      }
      state => {
        self.state = state;
        false
      }
    }
  }

  /// The mutations that have begun.
  pub(super) fn mutations(&self) -> impl Iterator<Item = &SocketOp<A>> {
    self
      .ops
      .values()
      .filter(|record| record.is_begun_mutation())
  }

  /// Forgets every operation but the mutations that have begun, and hands them out to be ended,
  /// each with whether it had opened.
  pub(super) fn take_unspared(&mut self) -> Vec<(OpId, bool)> {
    self.ready.clear();
    self.ready_live = 0;
    let mut ended = Vec::new();
    self.ops.retain(|op, record| {
      let spared = record.is_begun_mutation();
      if !spared {
        ended.push((*op, matches!(record.stage, SocketStage::Running(_))));
      }
      spared
    });
    ended
  }

  /// The question of who sent its `connection_init`, while it is open.
  pub(crate) const fn pending(&self) -> Option<&Pending> {
    match &self.state {
      State::Authenticating { pending } => Some(pending),
      State::AwaitingInit | State::Acked { .. } | State::Draining(_) | State::Closing => None,
    }
  }

  /// Takes that question. The state is the caller's to set behind it.
  pub(crate) fn take_question(&mut self) -> Option<Pending> {
    match mem::replace(&mut self.state, State::AwaitingInit) {
      State::Authenticating { pending } => Some(pending),
      state => {
        self.state = state;
        None
      }
    }
  }

  pub(crate) const fn awaits_init(&self) -> bool {
    matches!(self.state, State::AwaitingInit)
  }

  pub(crate) const fn is_closing(&self) -> bool {
    matches!(self.state, State::Closing)
  }

  /// Whether an operation waits to be opened.
  pub(crate) const fn has_ready_operation(&self) -> bool {
    self.ready_live > 0
  }

  #[cfg(all(test, feature = "std"))]
  pub(crate) fn ready_len(&self) -> usize {
    self.ready.len()
  }

  pub(crate) fn opened(&self, op: OpId) -> Option<Opened<'_>> {
    let SocketOp {
      id, silent, stage, ..
    } = self.ops.get(&op)?;
    match stage {
      SocketStage::Running(run) => Some(Opened {
        id: Some(id),
        silent: *silent,
        run,
      }),
      SocketStage::Ready { .. } => None,
    }
  }

  /// Forgets what the client sent and nobody has read, and the ack nobody waits for any more.
  /// Hands out its operations, which are the caller's to end, or `None` if it was closing already.
  pub(super) fn begin_closing(&mut self) -> Option<BTreeMap<OpId, SocketOp<A>>> {
    if self.is_closing() {
      return None;
    }
    self.state = State::Closing;
    self.ack = false;
    self.ack_at = None;
    self.waiting.clear();
    self.deferred.clear();
    self.waiting_octets = 0;
    self.assembler.reset();
    self.pre_ack_input = 0;
    self.frame_wire = FrameWire::new();
    self.in_flight_before_ack = false;
    self.ready.clear();
    self.ready_live = 0;
    Some(mem::take(&mut self.ops))
  }

  /// What still waits to be read, and how much memory it takes.
  #[cfg(feature = "assert-contracts")]
  pub(crate) fn unread(&self) -> Unread {
    Unread {
      waits: self.ack || !self.deferred.is_empty() || !self.waiting.is_empty(),
      octets: self.held_octets(),
    }
  }

  /// How many operations it has a record of.
  #[cfg(feature = "assert-contracts")]
  pub(crate) fn operations(&self) -> usize {
    self.ops.len()
  }
}

/// What a socket holds that was not read.
#[cfg(feature = "assert-contracts")]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Unread {
  /// A message waits, or an ack that goes before the next one.
  pub(crate) waits: bool,
  /// The octets of the messages, whole or not.
  pub(crate) octets: usize,
}

impl<A: App> Connection<A> {
  /// Moves the socket, if the connection is one, until nothing it can do is left. What the client
  /// sent goes before what the server has to say, so no operation opens and no result is written
  /// while something here is left.
  ///
  /// Within a turn, work proceeds in this order, each while output is under the high-water mark:
  ///
  /// 1. An owed `connection_ack`, and an owed Close frame with any control frames `websocket-proto`
  ///    queues ahead of it; neither waits for output room.
  /// 2. Deferred GraphQL `pong`s, then waiting client messages, in arrival order.
  /// 3. Operation results and source demands, taken in `poll_resolve` and `forward`.
  /// 4. WebSocket protocol `Pong` replies last, flushed once at the end of `settle` after `forward`
  ///    (`websocket-proto` holds at most 16 and drops the oldest per RFC 6455 §5.5.3).
  ///
  /// A client's own messages can delay that client's own answers and nobody else's; raise
  /// `transmit_high_water` if none of that delay is wanted.
  ///
  /// A full output queue holds answers back and does not stop reading on its own. Only two things
  /// stop reading: reaching the unread-octet ceiling (`ws_feed_chunk + ws_max_message + 3`), or a
  /// post-acknowledgement `subscribe` waiting for output room. Because a GraphQL `ping` changes no
  /// state, `complete` overtakes deferred `ping`s after acknowledgement (just as `connection_init`
  /// does before it), and never overtakes a waiting `subscribe` so client message order holds.
  pub(crate) fn move_socket(&mut self) {
    if self.is_reading()
      && let Some(socket) = self.phase.socket_mut()
      && mem::take(&mut socket.ack)
    {
      self.acknowledge();
    }
    self.flush_owed_close();
    while self.is_reading() {
      if self.phase.socket().is_none() {
        return;
      }
      let has_room = self.tx.under_high_water();
      if has_room && self.send_deferred_pong() {
      } else if let Some((parsed, before_ack)) = self.take_next_message(has_room) {
        self.handle_client_message(parsed, before_ack);
      } else if !self.input.is_empty() && self.feed_budget(has_room) > 0 {
        self.feed(has_room);
      } else if self.eof && self.socket_eof_ready() {
        self.client_left();
      } else if self
        .phase
        .socket()
        .is_some_and(|socket| socket.has_drained(self.tx.written()))
      {
        self.close_drained();
      } else if !self.expire_eof_mutations() {
        return;
      }
      self.flush_owed_close();
    }
  }

  /// Pops and queues the oldest deferred GraphQL `pong` using the shared scratch buffer.
  fn send_deferred_pong(&mut self) -> bool {
    let mut octets = self.scratch.take();
    let popped = self
      .phase
      .socket_mut()
      .is_some_and(|socket| socket.deferred.pop_into(&mut octets));
    if popped {
      self.say(&mut octets, None);
    }
    self.scratch.put_back(octets);
    popped
  }

  /// Takes the next client message that can be acted on now in O(1) per step.
  ///
  /// With output room available, deferred GraphQL `pong`s drain FIFO before `waiting` in
  /// [`move_socket`](Self::move_socket). Under output backpressure, GraphQL `ping`s are encoded
  /// immediately into `deferred` in every phase so connection-level messages (`connection_init`,
  /// `complete`, `pong`, pre-acknowledgement or draining `subscribe`, invalid messages) proceed
  /// immediately; a post-acknowledgement `subscribe` waits at the front of `waiting`, stopping
  /// both later messages and further reads behind it.
  fn take_next_message(
    &mut self,
    has_room: bool,
  ) -> Option<(Result<ClientMessage, message::Invalid>, bool)> {
    let socket = self.phase.socket_mut()?;
    if has_room {
      let queued = socket.waiting.pop_front()?;
      socket.waiting_octets = socket.waiting_octets.saturating_sub(queued.octets);
      return Some((queued.parsed, queued.before_ack));
    }
    while let Some(front) = socket.waiting.front() {
      match &front.parsed {
        Ok(ClientMessage::Ping(_)) => {
          let deferred = socket.waiting.pop_front()?;
          socket.waiting_octets = socket.waiting_octets.saturating_sub(deferred.octets);
          if let Ok(ClientMessage::Ping(ping)) = deferred.parsed {
            socket.deferred.push(&ping);
          }
        }
        Ok(ClientMessage::Subscribe { .. }) if !front.before_ack && socket.bound().is_some() => {
          return None;
        }
        Ok(
          ClientMessage::Init(_)
          | ClientMessage::Pong
          | ClientMessage::Complete { .. }
          | ClientMessage::Subscribe { .. },
        )
        | Err(message::Invalid) => {
          let queued = socket.waiting.pop_front()?;
          socket.waiting_octets = socket.waiting_octets.saturating_sub(queued.octets);
          return Some((queued.parsed, queued.before_ack));
        }
      }
    }
    None
  }

  /// How many octets `feed` may consume from `self.input` in any socket phase.
  ///
  /// Reading stops only when a post-acknowledgement `subscribe` waits in `waiting` or when held
  /// unread octets reach `ws_feed_chunk + ws_max_message` (allowing up to 3 additional octets
  /// for a multi-byte UTF-8 character completed by that slice).
  fn feed_budget(&self, has_room: bool) -> usize {
    let Some(socket) = self.phase.socket() else {
      return 0;
    };
    let chunk = usize::try_from(self.options.ws_feed_chunk().get()).unwrap_or(usize::MAX);
    if has_room {
      return if socket.waiting.is_empty() && socket.deferred.is_empty() {
        chunk
      } else {
        0
      };
    }
    if !socket.waiting.is_empty() {
      return 0;
    }
    let max_message = usize::try_from(self.options.ws_max_message().get()).unwrap_or(usize::MAX);
    let max_held = chunk.saturating_add(max_message);
    chunk.min(max_held.saturating_sub(socket.held_octets()))
  }

  /// Whether preceding client input has all been consumed so an established EOF can close the
  /// socket now.
  fn socket_eof_ready(&self) -> bool {
    let Some(socket) = self.phase.socket() else {
      return false;
    };
    socket.waiting.is_empty() && socket.deferred.is_empty() && self.input.is_empty()
  }

  /// Ends begun mutations whose EOF drain bound has elapsed while preceding client input is still
  /// blocked behind backpressure. Returns whether any mutation was ended.
  pub(crate) fn expire_eof_mutations(&mut self) -> bool {
    let now = self.clock.mono();
    let drain_timeout = self.options.drain_timeout();
    let Some(spared) = self
      .phase
      .socket()
      .and_then(|socket| socket.eof_spared(drain_timeout))
    else {
      return false;
    };
    let expired =
      spared.until == Bound::AtOnce || matches!(spared.until, Bound::At(at) if at <= now);
    if !expired {
      return false;
    }
    let why = self
      .spared()
      .map_or(EndReason::Closed, |effective| effective.why);
    let mut expired_ops = Vec::new();
    if let Some(socket) = self.phase.socket_mut() {
      socket.ops.retain(|op, record| {
        if record.is_begun_mutation() {
          expired_ops.push(*op);
          false
        } else {
          true
        }
      });
    }
    let ended = !expired_ops.is_empty();
    for op in expired_ops {
      let had_opened = self.end_op(op, why, unopened(why));
      self.expects(had_opened);
    }
    ended
  }

  /// Hands the next slice of the input to websocket-proto. Each octet goes there once, since it
  /// takes the mask off in place.
  fn feed(&mut self, has_room: bool) {
    let now = WsInstant::new(self.clock.mono());
    let depth = self.json_depth();
    let written = self.tx.written();
    let budget = self.feed_budget(has_room);
    let Some(socket) = self.phase.socket_mut() else {
      return;
    };
    let pre_ack = socket.before_ack_written(written) || socket.pre_ack_input > 0;
    let most = if socket.pre_ack_input > 0 {
      budget.min(socket.pre_ack_input)
    } else {
      budget
    };
    let octets = self.input.front_mut(most);
    let fed = octets.len();
    let mut closed = None;
    let sound = {
      // Behind our own Close no message is read, and a ping still has its pong.
      let events = if socket.is_closing() {
        socket.proto.observe(now, octets)
      } else {
        socket.frame_wire.advance(octets);
        socket.proto.handle(now, octets)
      };
      match events {
        // Every event is taken before any message is acted on: what is left in here when it is
        // dropped is lost.
        Ok(mut events) => {
          let mut sound = true;
          while let Some(event) = events.next() {
            match &event {
              Frame::CloseReceived(_) if socket.close_at.is_none() => socket.close_owed = true,
              Frame::Closed(last) => {
                if socket.close_at.is_none() {
                  socket.close_owed = true;
                }
                closed = Some(*last);
              }
              _ => {}
            }
            match socket.assembler.push(&event) {
              Ok(Some(message)) => {
                socket.messages = socket.messages.saturating_add(1);
                let before_ack = pre_ack || socket.in_flight_before_ack;
                socket.in_flight_before_ack = pre_ack;
                let octets = match &message {
                  Assembled::Text(text) => text.len(),
                  Assembled::Binary => 0,
                };
                #[cfg(all(test, feature = "std"))]
                {
                  socket.message_parses = socket.message_parses.saturating_add(1);
                }
                let parsed = Self::parse_assembled(&message, depth, &socket.head);
                if !has_room
                  && socket.waiting.is_empty()
                  && let Ok(ClientMessage::Ping(ping)) = parsed
                {
                  socket.deferred.push(&ping);
                } else {
                  socket.waiting_octets = socket.waiting_octets.saturating_add(octets);
                  socket.waiting.push_back(QueuedMessage {
                    parsed,
                    before_ack,
                    octets,
                  });
                }
              }
              Ok(None) => {}
              Err(_) => sound = false,
            }
          }
          if !socket.assembler.in_message() && !socket.frame_wire.in_data_frame() {
            socket.in_flight_before_ack = false;
          } else if pre_ack {
            socket.in_flight_before_ack = true;
          }
          sound
        }
        Err(_) => false,
      }
    };
    socket.pre_ack_input = socket.pre_ack_input.saturating_sub(fed);
    let consumed = self.input.consume(fed).is_ok();
    if !self.sound(sound && consumed) {
      return;
    }
    if let Some(closed) = closed {
      self.socket_closed(closed);
    }
    self.flush_owed_close();
  }

  /// Queues control frames from `websocket-proto` while output is under high water or a Close
  /// frame is owed. Above high water, `Pong` replies stay bounded inside `websocket-proto` until
  /// room returns or closing drains them ahead of the Close frame.
  pub(crate) fn flush_frames(&mut self) {
    self.flush_proto_frames(false);
  }

  /// Drains `websocket-proto` control frames ahead of an owed Close frame, passing the high-water
  /// mark as needed. Does nothing when no Close frame is owed.
  pub(crate) fn flush_owed_close(&mut self) {
    self.flush_proto_frames(true);
  }

  fn flush_proto_frames(&mut self, close_only: bool) {
    // A connection that is torn down sends nothing more.
    if matches!(
      self.transport(),
      TransportState::Closed | TransportState::Abort
    ) {
      return;
    }
    let now = WsInstant::new(self.clock.mono());
    let mut frame = [0_u8; FRAME_MAX];
    while let Some(socket) = self.phase.socket_mut() {
      if !socket.close_owed && (close_only || !self.tx.under_high_water()) {
        return;
      }
      match socket.proto.poll_transmit(now, &mut frame) {
        Ok(Some(n)) => {
          let slice = frame.get(..n).unwrap_or(&[]);
          let is_close = slice
            .first()
            .is_some_and(|first| (first & 0x0f) == CLOSE_OPCODE);
          self.tx.push_run(slice);
          let queued = self.tx.queued();
          if is_close && let Some(socket) = self.phase.socket_mut() {
            socket.close_at.get_or_insert(queued);
            socket.close_owed = false;
          }
        }
        Ok(None) => {
          socket.close_owed = false;
          return;
        }
        Err(_) => {
          self.sound(false);
          return;
        }
      }
    }
  }

  /// Queues `text` as one message, and `then` behind it as another. Both are one item.
  pub(super) fn say(&mut self, text: &mut [u8], then: Option<&mut [u8]>) {
    self.queue(|connection| {
      let Phase::WebSocket(socket) = &mut connection.phase else {
        return Ok(());
      };
      for text in [Some(text), then].into_iter().flatten() {
        let header = socket
          .proto
          .prepare_text(text)
          .map_err(|_| RespondError::InvalidState("a message on a socket that is closing"))?;
        connection
          .tx
          .push_run_with_room(header.as_slice(), text.len());
        connection.tx.push_run(text);
      }
      Ok(())
    });
  }

  /// Queues one keepalive ping unless the previous keepalive ping is still unsent in `tx`.
  pub(crate) fn keep_socket_alive(&mut self) {
    if !self.is_reading() {
      return;
    }
    let Some(socket) = self.phase.socket_mut() else {
      return;
    };
    if socket.is_closing() || self.tx.written() < socket.ping_until {
      return;
    }
    let mut frame = [0_u8; FRAME_MAX];
    match socket.proto.encode_ping(&[], &mut frame) {
      Ok(n) => {
        self.tx.push_run(frame.get(..n).unwrap_or(&[]));
        socket.ping_until = self.tx.queued();
      }
      Err(_) => {
        self.sound(false);
      }
    }
  }
}
