//! Who answers the fields of a connection's operations.

use core::task::{Context, Poll};

use std::collections::VecDeque;

use bytes_1::Bytes;
use futures_channel::mpsc;
use futures_util::StreamExt as _;
use graphql_http_proto::RequestContext;
use morandi_proto::{
  Owned,
  session::{OpId, Resolve, ResolveToken},
};

use crate::{ServerApp, Uploads, conn::host::Done, task::Guarded};

pub(crate) mod by_handler;
#[cfg(feature = "resolver")]
#[cfg_attr(
  not(test),
  expect(dead_code, reason = "a server of a program is built upon this")
)]
pub(crate) mod by_program;

/// What answers the fields of the operations of one connection, and all that runs for it.
///
/// It hears of each thing that the machine says of an operation. What it answers late comes by
/// [`poll_done`](Self::poll_done), and wakes the connection's task.
pub(crate) trait Fields<A: ServerApp>:
  Resolve<'static, Bytes, A::Space, RequestContext<A>, Owned<Bytes>>
{
  /// An operation begins.
  fn begin(&mut self, cx: &RequestContext<A>, uploads: &Uploads) -> (A::Space, A::Value);

  /// Nobody waits for this field any more.
  fn abandon(&mut self, token: ResolveToken);

  /// The source of `op` is asked for one event.
  fn demand(&mut self, op: OpId);

  /// `op` has asked for all that it can ask for now.
  fn round_over(&mut self, op: OpId);

  /// `op` has ended.
  fn ended(&mut self, op: OpId);

  /// Every action of this pass was taken, and no field is asked for before the next pass: whatever
  /// was gathered goes out. Answers whether something was answered by that at once, which
  /// [`poll_done`](Self::poll_done) has now. It does not wake the task.
  fn send(&mut self) -> bool;

  /// The next answer. One that nobody waits for any more is not told.
  fn poll_done(&mut self, cx: &mut Context<'_>) -> Poll<Done<A>>;
}

/// Where the tasks of a connection send what they have. The channel has the waker of the
/// connection's task.
pub(crate) type Sender<T> = mpsc::UnboundedSender<Guarded<T>>;

/// The other end, which keeps a sender, so that the channel does not close.
pub(crate) type Receiver<T> = mpsc::UnboundedReceiver<Guarded<T>>;

/// Answers for the machine: those that were there at once, and those that tasks send.
///
/// The first are asked for in the next pass, and nobody is woken for them. The two are taken from in
/// turn, so neither waits for the other to be empty, which it may never be.
pub(crate) struct Inbox<T> {
  ready: VecDeque<Guarded<T>>,
  sent: Receiver<T>,
  sender: Sender<T>,
  /// The next one is of `ready`, if there is one.
  is_readys_turn: bool,
}

impl<T> Inbox<T> {
  pub(crate) fn new() -> Self {
    let (sender, sent) = mpsc::unbounded();
    Self {
      ready: VecDeque::new(),
      sent,
      sender,
      is_readys_turn: false,
    }
  }

  /// For a task.
  pub(crate) fn sender(&self) -> Sender<T> {
    self.sender.clone()
  }

  /// Something that is there already.
  pub(crate) fn put(&mut self, told: T) {
    self.put_back(Guarded::new(told));
  }

  pub(crate) fn put_back(&mut self, told: Guarded<T>) {
    self.ready.push_back(told);
  }

  /// Whether something is there that no waker tells of.
  pub(crate) fn has_ready(&self) -> bool {
    !self.ready.is_empty()
  }

  pub(crate) fn poll_next(&mut self, cx: &mut Context<'_>) -> Poll<Guarded<T>> {
    let is_first = core::mem::replace(&mut self.is_readys_turn, false);
    if is_first && let Some(told) = self.ready.pop_front() {
      return Poll::Ready(told);
    }
    // This end keeps a sender, so the channel does not close.
    if let Poll::Ready(Some(told)) = self.sent.poll_next_unpin(cx) {
      self.is_readys_turn = true;
      return Poll::Ready(told);
    }
    self.ready.pop_front().map_or(Poll::Pending, Poll::Ready)
  }
}

/// Nobody hears it once the connection is gone, and then nobody waits for it.
pub(crate) fn send<T>(answering: &Sender<T>, told: T) {
  let _ = answering.unbounded_send(Guarded::new(told));
}

#[cfg(test)]
mod tests;
