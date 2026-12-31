//! What a server waits for before it returns.

use core::{
  convert::Infallible,
  future::Future,
  pin::Pin,
  task::{Context, Poll},
};
use std::sync::Arc;

use futures_channel::oneshot;
use pin_project_lite::pin_project;

/// Something of a server's still runs. Its end is heard once no clone of this is left.
#[derive(Clone)]
pub(crate) struct Running {
  _of: Arc<Of>,
}

/// Whose it is. Both are there to be dropped.
#[allow(dead_code, reason = "each is there for its drop")]
enum Of {
  Server(oneshot::Sender<Infallible>),
  /// The clones for the tasks of one connection count at a place of their own, which no other
  /// connection writes to.
  Connection(Running),
}

/// The first of a server's, and what ends with the last.
pub(crate) fn running() -> (Running, Ended) {
  let (sender, receiver) = oneshot::channel();
  let running = Running {
    _of: Arc::new(Of::Server(sender)),
  };
  (running, Ended(receiver))
}

/// It comes once nothing runs any more.
pub(crate) struct Ended(oneshot::Receiver<Infallible>);

impl Future for Ended {
  type Output = ();

  fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
    // Nothing is ever sent.
    Pin::new(&mut self.0).poll(cx).map(|_| ())
  }
}

impl Running {
  /// The first of a connection's, whose clones go to what runs for it.
  pub(crate) fn of_a_connection(&self) -> Self {
    Self {
      _of: Arc::new(Of::Connection(self.clone())),
    }
  }
}

pin_project! {
  /// A future that the server waits for, until it has been dropped. A task that was ended can still
  /// be in the middle of a poll, and drops its future behind that.
  pub(crate) struct Held<F> {
    // Dropped in this order.
    #[pin]
    future: F,
    running: Running,
  }
}

impl<F> Held<F> {
  pub(crate) const fn new(future: F, running: Running) -> Self {
    Self { future, running }
  }
}

impl<F: Future> Future for Held<F> {
  type Output = F::Output;

  fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
    self.project().future.poll(cx)
  }
}
