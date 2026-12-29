//! What runs on for a time of its own, whatever becomes of the client that asked for it.
//!
//! The root fields of a mutation run one after another, so one that is cut leaves half of its
//! writes behind. A client that sends it again then has half of it, and all of it. So a mutation
//! that has begun is spared when its client goes, as it is when its principal does. The transport
//! waits for none: it ends as it would without the mutation, whose record moves here first.

use std::{collections::BTreeSet, vec::Vec};

use morandi_proto::session::OpId;

use crate::{
  App, Connection, EndReason,
  connection::waits::Bound,
  http::{op::unopened, upload::deliver::Files},
  ws::socket::Drain,
};

/// The time an operation still has once it is spared, and what it ends as when that is over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Spared {
  pub(crate) until: Bound,
  pub(crate) why: EndReason,
}

impl Spared {
  /// This time for an operation that may have been `given` another before: the earlier of the two
  /// holds. So no order of events gives an operation longer than the strictest of them does.
  ///
  /// It ends as what set the time that holds. But one whose principal was withdrawn ends as
  /// [`Revoked`](EndReason::Revoked) whichever that is, since its client is told so.
  pub(crate) fn within(self, given: Option<Self>) -> Self {
    let Some(given) = given else {
      return self;
    };
    let until = self.until.min(given.until);
    let why = if [self.why, given.why].contains(&EndReason::Revoked) {
      EndReason::Revoked
    } else if until == given.until {
      given.why
    } else {
      self.why
    };
    Self { until, why }
  }
}

/// The mutations that run on with nobody to hear of them. There is at least one, and nothing else
/// runs.
pub(crate) struct Outliving {
  ops: BTreeSet<OpId>,
  spared: Spared,
  /// The files of the form that its one operation came in. Those that had come whole can still be
  /// read, and a report about any of them can still be on its way.
  files: Option<Files>,
}

impl Outliving {
  pub(crate) fn has(&self, op: OpId) -> bool {
    self.ops.contains(&op)
  }

  pub(crate) const fn files_mut(&mut self) -> Option<&mut Files> {
    self.files.as_mut()
  }

  #[cfg(feature = "assert-contracts")]
  pub(super) const fn files(&self) -> Option<&Files> {
    self.files.as_ref()
  }

  #[cfg(any(feature = "assert-contracts", all(test, feature = "std")))]
  pub(super) fn count(&self) -> usize {
    self.ops.len()
  }
}

impl<A: App> Connection<A> {
  /// The time from now on of what ends as `why` when it is over. It is `abandoned_timeout` where
  /// the client has only closed its side, which is what ends an operation as `Cancelled` here, and
  /// `drain_timeout` for every other reason.
  pub(crate) fn spare(&self, why: EndReason) -> Spared {
    let length = if why == EndReason::Cancelled {
      self.options.abandoned_timeout()
    } else {
      self.options.drain_timeout()
    };
    Spared {
      until: Bound::after(length, self.clock.mono()),
      why,
    }
  }

  /// The time that runs for what was spared: what outlives its client, the socket's drain, or the
  /// operation of the request in flight.
  ///
  /// An exchange that was answered can stay for the rest of its content, so its time counts only
  /// while its operation runs.
  pub(crate) fn spared(&self) -> Option<Spared> {
    if let Some(outliving) = &self.outliving {
      return Some(outliving.spared);
    }
    if let Some(socket) = self.phase.socket() {
      let drain = socket.drain().and_then(Drain::spared);
      let eof = socket.eof_spared(self.options.drain_timeout());
      return match (drain, eof) {
        (Some(a), Some(b)) => Some(a.within(Some(b))),
        (a, b) => a.or(b),
      };
    }
    let exchange = self.phase.exchange();
    exchange
      .filter(|exchange| exchange.run().is_some())
      .and_then(|exchange| exchange.spared)
  }

  /// Lets `ops`, which are mutations that have begun, run on for the time `spared`.
  ///
  /// With no operation it does nothing: what outlives already keeps its record and its time. It is
  /// never given one while something outlives.
  ///
  /// `files` are those of the form that an operation came in, and so come with exactly one. Files
  /// that it cannot keep are ended here, or their spools would never be given up.
  pub(crate) fn outlive(&mut self, ops: Vec<OpId>, spared: Spared, files: Option<Files>) {
    self.expects(files.is_none() || ops.len() == 1);
    if ops.is_empty() {
      self.end_files(files);
      return;
    }
    self.expects(self.outliving.is_none());
    let before = self.outliving.replace(Outliving {
      ops: ops.into_iter().collect(),
      spared,
      files,
    });
    self.end_files(before.and_then(|before| before.files));
    let expired = spared.until == Bound::AtOnce
      || matches!(spared.until, Bound::At(at) if at <= self.clock.mono());
    if expired {
      self.end_outliving(spared.why);
    }
  }

  /// Whether `op` runs on with nobody to hear of it.
  pub(crate) fn outlives(&self, op: OpId) -> bool {
    self
      .outliving
      .as_ref()
      .is_some_and(|outliving| outliving.has(op))
  }

  /// Forgets `op`, which has ended by itself or is about to be ended. Nothing else takes an
  /// operation out of what outlives its client, so the files of the last one end here, before it is
  /// reported.
  pub(crate) fn forget_outliving(&mut self, op: OpId) {
    let Some(outliving) = &mut self.outliving else {
      return;
    };
    outliving.ops.remove(&op);
    if outliving.ops.is_empty() {
      let files = self.outliving.take().and_then(|outliving| outliving.files);
      self.end_files(files);
    }
  }

  /// Ends what outlives its client as `why`.
  pub(crate) fn end_outliving(&mut self, why: EndReason) {
    let Some(outliving) = self.outliving.take() else {
      return;
    };
    self.end_files(outliving.files);
    for op in outliving.ops {
      let had_opened = self.end_op(op, why, unopened(why));
      self.expects(had_opened);
    }
  }

  /// Ends what was spared, whose time is over.
  pub(crate) fn drained(&mut self) {
    let Some(Spared { why, .. }) = self.spared() else {
      return;
    };
    if self.outliving.is_some() {
      self.end_outliving(why);
    } else if self.phase.socket().is_some() {
      let now = self.clock.mono();
      let eof_due = self
        .phase
        .socket()
        .and_then(|socket| socket.eof_spared(self.options.drain_timeout()))
        .is_some_and(|spared| spared.until <= Bound::At(now));
      let drain_due = self
        .phase
        .socket()
        .and_then(|socket| socket.drain().and_then(Drain::spared))
        .is_some_and(|spared| spared.until <= Bound::At(now));
      if drain_due {
        self.end_drain();
      } else if eof_due {
        self.expire_eof_mutations();
      } else {
        self.end_drain();
      }
    } else {
      self.end_request(why);
    }
  }
}
