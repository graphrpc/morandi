//! The table of timers. No path arms or stops one: each is set by where the connection stands.

use core::{num::NonZeroU32, time::Duration};

use super::{
  Connection, TransportState,
  timers::{Rated, Timer, Wait},
};
use crate::{
  App, EndReason, Event, Instant, LimitKind,
  binding::Term,
  http::{Http, Rest, credential::Cause},
  ws::close::Code,
};

/// How long something may still take, from an option or an argument that says so.
///
/// The variants stand in the order of their ends. So the `min` of two is the one that is over first,
/// and wherever two bound the same thing, that one holds.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) enum Bound {
  /// Its time is up as it begins.
  AtOnce,
  /// Until this instant.
  At(Instant),
  /// For as long as the connection lasts, since the clock cannot reach the end.
  Never,
}

impl Bound {
  /// `length` from `now` on.
  pub(crate) fn after(length: Duration, now: Instant) -> Self {
    if length.is_zero() {
      return Self::AtOnce;
    }
    now
      .checked_add_duration(length)
      .map_or(Self::Never, Self::At)
  }
}

/// What the connection does when a timer runs out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum End {
  /// The time is up: write nothing more, and close. A mutation that has begun outlives it.
  Cut,
  /// The grace of a shutdown is over: do the same, and end everything that runs.
  Stop,
  /// The client had its time for the content of a request: answer that, or cut a connection that
  /// has answered already.
  TimeOut,
  /// Do the same, unless the client sent enough in the window.
  RequestWindow,
  /// Cut the connection, unless the client read enough in the window.
  ResponseWindow,
  /// Nothing was said on a stream for a while: say something.
  KeepAlive,
  /// A WebSocket has had no keepalive ping for its interval: send one.
  WsKeepAlive,
  /// The client had its time to say who it is.
  Init,
  /// There was no memory for a WebSocket's next message, and none has come.
  Overloaded,
  /// Everything is written, and enough of what the client still sent was read.
  Close,
  /// The principal's credential has expired.
  Expired,
  /// What was spared when its principal or its client went had its time.
  Drained,
  /// The readers of a file had their time to ask for it: spool it.
  Spool,
}

/// One row of the table, for a timer that runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Row {
  wait: Wait,
  end: End,
}

impl Row {
  const fn since(length: Duration, mark: u64, end: End) -> Self {
    Self {
      wait: Wait::Since { length, mark },
      end,
    }
  }

  const fn window(length: Duration, mark: u64, end: End) -> Self {
    Self {
      wait: Wait::Window { length, mark },
      end,
    }
  }

  const fn until(at: Instant, end: End) -> Self {
    Self {
      wait: Wait::Until(at),
      end,
    }
  }
}

/// Whether `octets` in `nanos` nanoseconds are at least `rate` octets for each second.
fn keeps_up(octets: u64, rate: NonZeroU32, nanos: u128) -> bool {
  u128::from(octets).saturating_mul(1_000_000_000) >= u128::from(rate.get()).saturating_mul(nanos)
}

impl<A: App> Connection<A> {
  /// The row of `timer`, or `None` while the connection does not wait for what it bounds.
  pub(super) fn row(&self, timer: Timer) -> Option<Row> {
    let options = &self.options;
    let http = self.phase.http();
    let starved =
      self.is_reading() && http.is_some_and(|http| matches!(http.rest(), Rest::Starved));
    let exchange = self.phase.exchange();
    let between = exchange.is_none();
    // A client may wait for its 100 (Continue) before it sends the content.
    let invited = exchange.is_some_and(|exchange| self.tx.written() >= exchange.invited_at);
    // A message holds memory that others wait for, as the content of a request does. While this side
    // does not read, or has not taken all that it has read, the client may have sent the rest.
    let in_a_message = || {
      let socket = self.phase.socket();
      socket.is_some_and(|socket| !socket.is_closing() && socket.is_in_a_message())
        && self.wants_read()
        && self.input.is_empty()
    };
    match timer {
      // One call can end a head and begin the next, which must not inherit what is left of the
      // first one's time. So this row watches the heads taken.
      Timer::Header => (starved && between && !self.input.is_empty()).then(|| {
        Row::since(
          options.header_timeout(),
          http.map_or(0, Http::heads),
          End::Cut,
        )
      }),
      Timer::Idle => (starved && between && self.input.is_empty() && self.tx.is_empty())
        .then(|| Row::since(options.idle_timeout(), 0, End::Cut)),
      Timer::BodyIdle => (starved && invited || in_a_message())
        .then(|| Row::since(options.body_idle_timeout(), self.read, End::TimeOut)),
      Timer::RequestRate => (starved && invited || in_a_message())
        .then(|| Row::window(options.rate_window(), self.read, End::RequestWindow)),
      Timer::WriteStall => (!self.tx.is_empty())
        .then(|| Row::since(options.write_stall_timeout(), self.tx.moved(), End::Cut)),
      Timer::ResponseRate => (!self.tx.is_empty())
        .then(|| Row::window(options.rate_window(), self.tx.moved(), End::ResponseWindow)),
      Timer::Linger => (matches!(self.level, TransportState::Lingering) && self.tx.is_empty())
        .then(|| Row::since(options.linger_timeout(), 0, End::Close)),
      Timer::Expiry => self
        .expiring()
        .and_then(Term::deadline)
        .map(|at| Row::until(at, End::Expired)),
      Timer::Drain => match self.spared()?.until {
        Bound::At(at) => Some(Row::until(at, End::Drained)),
        Bound::AtOnce | Bound::Never => None,
      },
      Timer::ShutdownGrace => self
        .closes_at
        .filter(|_| !self.is_finished())
        .map(|at| Row::until(at, End::Stop)),
      Timer::SseKeepalive => (self.is_streaming() && self.tx.is_empty())
        .then(|| Row::since(options.sse_keepalive(), self.tx.queued(), End::KeepAlive)),
      Timer::WsKeepalive => options
        .ws_keepalive()
        .filter(|interval| !interval.is_zero())
        .and_then(|interval| {
          let socket = self.phase.socket()?;
          let open = self.is_reading() && !socket.is_closing();
          let ready = self.tx.written() >= socket.ping_until;
          let activity = self.read.wrapping_add(self.tx.queued());
          (open && ready).then(|| Row::since(interval, activity, End::WsKeepAlive))
        }),
      Timer::Init => {
        let written = self.tx.written();
        let waits = self.is_reading()
          && self
            .phase
            .socket()
            .is_some_and(|socket| socket.awaits_init_at(written));
        // While there is no memory for its message, the client may have sent it long ago. It has the
        // whole time again once this side reads on.
        (waits && !self.waits_for_memory())
          .then(|| Row::since(options.init_timeout(), 0, End::Init))
      }
      Timer::Memory => {
        let waits = self.waits_for_memory() && self.is_reading();
        let socket = self.phase.socket().filter(|_| waits)?;
        let is_ending = socket.is_closing() || socket.drain().is_some();
        (!is_ending).then(|| Row::since(options.memory_timeout(), 0, End::Overloaded))
      }
      Timer::WsClose => {
        let written = self.tx.written();
        let waits = self.is_reading()
          && self
            .phase
            .socket()
            .is_some_and(|socket| socket.awaits_close_at(written));
        waits.then(|| Row::since(options.ws_close_timeout(), 0, End::Cut))
      }
      Timer::UploadWaitSpool => match exchange?.form()?.wait()? {
        Bound::At(at) => Some(Row::until(at, End::Spool)),
        Bound::AtOnce | Bound::Never => None,
      },
    }
  }

  /// Sets every timer by its row.
  pub(super) fn keep_timers(&mut self) {
    let now = self.clock.mono();
    let request = || Rated::Request(self.phase.http().map_or(0, Http::heads));
    let socket = self.phase.socket();
    let rated = socket.map_or_else(request, |socket| Rated::Message(socket.messages()));
    self.timers.rate(rated);
    for timer in Timer::ALL {
      let wanted = self.row(timer).map(|row| row.wait);
      self.timers.keep(timer, now, wanted);
    }
  }

  /// Does what the row of `timer` says for its end, if it still has one: an earlier end may have
  /// ended this wait too, and has answered then.
  pub(super) fn run_out(&mut self, timer: Timer) {
    let Some(row) = self.row(timer) else {
      return;
    };
    match row.end {
      End::Cut => self.cut(),
      End::Stop => self.end_everything(),
      End::TimeOut => self.time_out(),
      End::RequestWindow => {
        if !self.filled_read && self.lags(timer, self.read, self.options.min_request_rate()) {
          self.events.push_back(Event::LimitHit {
            limit: LimitKind::RequestRate,
          });
          self.time_out();
        }
      }
      End::ResponseWindow => {
        if self.lags(timer, self.tx.moved(), self.options.min_response_rate()) {
          self.events.push_back(Event::LimitHit {
            limit: LimitKind::ResponseRate,
          });
          self.cut();
        }
      }
      End::KeepAlive => self.keep_stream_alive(),
      End::WsKeepAlive => self.keep_socket_alive(),
      End::Init => self.close(Code::INIT_TIMEOUT, EndReason::Closed),
      End::Overloaded => {
        self.events.push_back(Event::LimitHit {
          limit: LimitKind::Memory,
        });
        self.drain(Code::TRY_AGAIN_LATER, EndReason::Closed);
      }
      End::Close => self.raise(TransportState::Closed),
      End::Expired => self.credential_ended(Cause::Expired),
      End::Drained => self.drained(),
      End::Spool => self.end_wait(),
    }
  }

  /// Whether the window of `timer` took too little: `counter` stands where it is now, and its mark
  /// is where it stood when the window began. A window that took enough is followed by another,
  /// since the timer no longer runs and its row still wants it.
  fn lags(&self, timer: Timer, counter: u64, rate: NonZeroU32) -> bool {
    let octets = counter.saturating_sub(self.timers.mark(timer));
    !keeps_up(octets, rate, self.options.rate_window().as_nanos())
  }
}

#[cfg(all(test, feature = "std"))]
mod tests;
