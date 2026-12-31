//! What a connection reads into, and what it may keep of it.

use core::mem;
use std::vec::Vec;

use super::{Connection, TransportState};
use crate::{
  App, EndReason, Event, LimitKind, Now, UploadError,
  http::{
    date::imf_fixdate,
    status::{Answer, Status},
  },
  ws::socket::Socket,
};

/// Whoever says how much memory the connections of a server may keep.
///
/// The driver lends a buffer for one pass of its loop, by
/// [`Connection::read_buffer_in`], and nobody counts that one: a thread runs one pass at a time, so
/// one buffer for each thread is enough. At the end of the pass [`Connection::end_pass`] gives it
/// back, and asks here whether the connection may keep what is left. A request or a message that
/// came whole leaves nothing, and so does a pass in which nothing came.
pub trait Memory {
  /// The connection holds `octets` from now on, all together, in the place of what it held at the
  /// last call. It asks this as often as it likes, and mostly the number is the same.
  ///
  /// `need` says what becomes of the connection if this is refused.
  ///
  /// # Errors
  ///
  /// [`Full`]: it may not, and what it held at the last call stands.
  fn keep(&mut self, octets: usize, need: Need) -> Result<(), Full>;
}

/// There is no memory for more now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Full;

/// Why a connection has to keep something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Need {
  /// Its client has begun a request or a message that did not come whole. It is asked once for each,
  /// at the end of the pass that read its first octet. If this is refused, a request is told 503, and
  /// a WebSocket waits, as [`Connection::waits_for_memory`] says.
  Begin,
  /// It is the rest of what was allowed to begin, or a result that has to be written, or it holds less than before.
  /// If nobody ever refuses this, each connection that has begun can finish and give back what it
  /// has. One that is refused more of its client's octets cannot go on, and is over: it must not
  /// wait while it holds what others wait for. A result alone is there already, and is written
  /// whatever is answered.
  GoOn,
}

/// What a connection has of its driver's memory.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Keeps {
  /// The buffer in the input is the driver's.
  is_lent: bool,
  /// What of its client's was allowed last.
  allowed: Option<Begun>,
  /// It reads nothing, for want of memory.
  pub(super) waits: bool,
}

/// One request, or one message of a WebSocket, by its number on the connection. A control frame has
/// none, and is known by where it stands among all that the client has sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Begun {
  Request(u64),
  Message(u64),
  Control(u64),
}

impl<A: App> Connection<A> {
  /// Where to read the client's next octets into, or `None` while none are wanted. It is
  /// [`read_buffer`](Self::read_buffer) for a driver that calls [`end_pass`](Self::end_pass).
  ///
  /// A connection that holds nothing of its client's reads into `lent`, of whatever size that is,
  /// and has it from here to the end of the pass: `lent` is empty until then. One that has a part of
  /// something reads behind that part, in memory that it was allowed.
  pub fn read_buffer_in(&mut self, lent: &mut Vec<u8>) -> Option<&mut [u8]> {
    if !self.wants_read() {
      return None;
    }
    if self.input.size() == 0 && !lent.is_empty() {
      self.input.lend(mem::take(lent));
      self.keeps.is_lent = true;
    }
    self.read_buffer()
  }

  /// Ends a pass of a driver that lends its buffer: the buffer goes back into `lent`, and `memory`
  /// is asked whether the connection may keep what is left.
  ///
  /// A driver calls it once in each pass, behind every call that can use what was read, and before
  /// it takes the last actions and events: a refusal can cause some.
  pub fn end_pass(&mut self, now: Now, lent: &mut Vec<u8>, memory: &mut impl Memory) {
    if self.tx.is_empty() {
      self.scratch.release();
    }
    let waits = match self.ask_memory(memory) {
      Ok(()) => false,
      Err(Need::Begin) if self.can_wait() => true,
      Err(_) => {
        self.turn(now, Self::out_of_memory);
        if self.ask_memory(memory).is_err() {
          // It still has octets of its client's, and may not.
          self.turn(now, Self::cut);
          let _ = self.ask_memory(memory);
        }
        false
      }
    };
    if waits != self.keeps.waits {
      // The clocks that accuse the client stop here, or start anew.
      self.turn(now, |connection| connection.keeps.waits = waits);
      if waits {
        self.events.push_back(Event::WaitsForMemory);
      }
    }
    self.settle_input(lent);
  }

  /// Whether the connection reads nothing since there is no memory for it. The driver then has to
  /// call [`end_pass`](Self::end_pass) again once there may be some, and sleeps until then.
  ///
  /// Only one that needs nothing of its client to go on waits: a WebSocket, or one whose request
  /// runs while the next has begun to come. What it had read before it knew it still holds: no more
  /// than was lent to it, or than its own buffer had if it read that one behind another. A
  /// WebSocket waits for [`with_memory_timeout`](crate::Options::with_memory_timeout) and is closed
  /// then, unless there is room by the time that it is asked. The time that its client has for
  /// `connection_init` starts anew behind that.
  #[must_use]
  pub fn waits_for_memory(&self) -> bool {
    self.keeps.waits
  }

  /// What it holds beside what its client has begun: what the client is to read, and messages that
  /// came whole and wait their turn. What an operation holds, and its values, nobody counts.
  fn settled_octets(&self) -> usize {
    let messages = self.phase.socket().map_or(0, Socket::whole_octets);
    self
      .scratch
      .capacity()
      .saturating_add(self.tx.octets())
      .saturating_add(messages)
  }

  /// What the client has begun and not finished, if there is anything, and how much is held of it.
  /// That is nothing between two reads of content that is dropped.
  fn begun(&self) -> Option<(Begun, usize)> {
    let has_unread = !self.input.is_empty();
    let (begun, octets) = if let Some(socket) = self.phase.socket() {
      if !has_unread && !socket.is_in_a_message() {
        return None;
      }
      // A control frame comes alone or between two messages, and is none of either.
      let begun = if socket.is_at_a_control_frame(self.input.buffered()) {
        let unread = u64::try_from(self.input.len()).unwrap_or(u64::MAX);
        Begun::Control(self.read.saturating_sub(unread))
      } else {
        Begun::Message(socket.messages())
      };
      (begun, socket.in_flight())
    } else {
      let http = self.phase.http()?;
      match self.phase.exchange() {
        Some(exchange) if exchange.has_more_to_come() => {
          (Begun::Request(http.heads()), exchange.octets())
        }
        // What is unread is the next one's.
        _ if has_unread => (Begun::Request(http.heads().saturating_add(1)), 0),
        _ => return None,
      }
    };
    Some((begun, octets.saturating_add(self.input.len())))
  }

  /// Gives its leave to a request whose operation begins to run, if it is a form: that is not cut short
  /// for want of the rest. It is good for the rest also where that is dropped, since the operation can
  /// answer before any of it came, and before a pass has ended.
  pub(crate) fn let_form_in(&mut self) {
    let is_form = self
      .phase
      .exchange()
      .is_some_and(|exchange| exchange.form().is_some());
    if let Some(http) = self.phase.http().filter(|_| is_form) {
      self.keeps.allowed = Some(Begun::Request(http.heads()));
    }
  }

  /// Asks `memory` for what the connection holds now. An error is the need that was refused.
  ///
  /// The leave is one request's or one message's, from its first octet to its last. What stands
  /// behind that in the same buffer asks for itself.
  fn ask_memory(&mut self, memory: &mut impl Memory) -> Result<(), Need> {
    if !self.is_reading() && self.level != TransportState::Lingering {
      // What stands behind the last request, or is left of one that was refused, is not read any more,
      // and nobody answers it.
      self.input.clear();
    }
    let settled = self.settled_octets();
    let Some((begun, octets)) = self.begun() else {
      self.keeps.allowed = None;
      let _ = memory.keep(settled, Need::GoOn);
      return Ok(());
    };
    // It has a buffer for the rest from its first octet on, whether one of it is held now or not.
    // What is dropped has none between two reads, and only its leave stays: its request may run.
    let exchange = self.phase.exchange();
    let is_dropped = exchange.is_some_and(|exchange| !exchange.keeps_content());
    let room = if is_dropped && self.input.is_empty() {
      0
    } else if self.keeps.is_lent {
      self.input.roomy()
    } else {
      self.input.roomy().max(self.input.size())
    };
    let all = settled
      .saturating_add(octets)
      .saturating_sub(self.input.len())
      .saturating_add(room);
    let is_closing = self.phase.socket().is_some_and(Socket::is_closing);
    let goes_on = self.keeps.allowed == Some(begun) || is_closing;
    if !goes_on {
      // What the one before had goes back first, to whoever waits for it.
      let _ = memory.keep(settled, Need::GoOn);
      // As much as one buffer and no more, unless there is more. So no one waits for room that a pool
      // with room for one buffer never has.
      let least = settled.saturating_add(octets.max(self.input.least()));
      memory
        .keep(least, Need::Begin)
        .map_err(|Full| Need::Begin)?;
      self.keeps.allowed = Some(begun);
    }
    memory.keep(all, Need::GoOn).map_err(|Full| Need::GoOn)
  }

  /// Whether the connection can go on without its client's next octets: no answer that is owed
  /// needs them.
  fn can_wait(&self) -> bool {
    let has_all = match self.phase.exchange() {
      Some(exchange) => !exchange.has_more_to_come() || exchange.answered,
      None => !self.is_starved(),
    };
    has_all && self.is_reading()
  }

  /// Gives back what was lent, and leaves what is unread in memory of the connection's own.
  fn settle_input(&mut self, lent: &mut Vec<u8>) {
    let is_lent = mem::take(&mut self.keeps.is_lent);
    let before = if self.input.is_empty() {
      self.input.release()
    } else if self.keeps.waits {
      // No room for more, since nothing more is read.
      if !is_lent && self.input.size() == self.input.len() {
        return;
      }
      self.input.move_out(0)
    } else {
      let wanted = self.input.roomy();
      if !is_lent && self.input.size() >= wanted {
        return;
      }
      self.input.move_out(wanted)
    };
    if is_lent {
      *lent = before;
    }
  }

  /// What the client has begun cannot go on.
  fn out_of_memory(&mut self) {
    self.events.push_back(Event::LimitHit {
      limit: LimitKind::Memory,
    });
    match self.phase.exchange() {
      Some(exchange) if exchange.runs_a_form() => self.stop_reading(UploadError::Truncated),
      Some(exchange) if !exchange.answered => {
        let answer = Answer::last(Status::SERVICE_UNAVAILABLE);
        self.answer(&answer, EndReason::Closed);
      }
      // Nobody can say any more where the next request begins, or the next message.
      Some(_) => self.cut(),
      None if self.phase.socket().is_some() => self.cut(),
      None => self.turn_away(),
    }
  }

  /// Answers a request whose head did not come whole, and closes.
  ///
  /// h1-proto answers requests that it has read, so these octets are written here. They are the same
  /// for every request.
  fn turn_away(&mut self) {
    const HEAD: &[u8] = b"HTTP/1.1 503 Service Unavailable\r\n";
    const REST: &[u8] = b"Content-Length: 0\r\nConnection: close\r\n\r\n";
    let unix = self.clock.unix();
    self.queue(|connection| {
      connection.tx.push_run(HEAD);
      if let Some(date) = imf_fixdate(unix) {
        connection.tx.push_run(b"Date: ");
        connection.tx.push_run(&date);
        connection.tx.push_run(b"\r\n");
      }
      connection.tx.push_run(REST);
      Ok(())
    });
    self.end_http();
    self.input.clear();
    let lingers = !self.eof && !self.options.linger_timeout().is_zero();
    self.raise(if lingers {
      TransportState::Lingering
    } else {
      TransportState::CloseAfterFlush
    });
  }
}
