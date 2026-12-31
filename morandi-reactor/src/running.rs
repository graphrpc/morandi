//! What a server waits for before it returns.

use core::{
  convert::Infallible,
  future::Future,
  panic::AssertUnwindSafe,
  pin::Pin,
  task::{Context, Poll},
};
use std::{panic::catch_unwind, sync::Arc};

use futures_channel::oneshot;
use pin_project_lite::pin_project;

use crate::task::quiet_drop;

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
  /// The future of a task, that the server waits for until it has been dropped. A task that was ended
  /// can still be in the middle of a poll, and drops its future behind that.
  ///
  /// A panic does not leave it. A runtime would drop the future as it unwinds, with all that this holds
  /// of the application's, and another panic in there would end the process.
  pub(crate) struct Held<F> {
    // `None` once it is over. Dropped in this order.
    #[pin]
    future: Option<F>,
    running: Running,
  }

  impl<F> PinnedDrop for Held<F> {
    fn drop(this: Pin<&mut Self>) {
      end(this.project().future);
    }
  }
}

impl<F> Held<F> {
  pub(crate) const fn new(future: F, running: Running) -> Self {
    Self {
      future: Some(future),
      running,
    }
  }
}

/// Drops a future where it is. What panics in there is caught.
fn end<F>(mut future: Pin<&mut Option<F>>) {
  if let Err(payload) = catch_unwind(AssertUnwindSafe(|| future.set(None))) {
    quiet_drop(payload);
  }
}

impl<F: Future<Output = ()>> Future for Held<F> {
  type Output = ();

  fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
    let mut held = self.project().future;
    let Some(future) = held.as_mut().as_pin_mut() else {
      return Poll::Ready(());
    };
    let polled = catch_unwind(AssertUnwindSafe(|| future.poll(cx)));
    if let Ok(Poll::Pending) = polled {
      return Poll::Pending;
    }
    end(held);
    if let Err(payload) = polled {
      quiet_drop(payload);
    }
    Poll::Ready(())
  }
}

#[cfg(test)]
mod tests {
  use core::{
    pin::Pin,
    task::{Context, Poll, Waker},
  };
  use std::boxed::Box;

  use futures_util::FutureExt as _;

  use super::{Held, running};

  struct Bomb {
    is_polled: bool,
  }

  impl Future for Bomb {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<()> {
      assert!(!self.is_polled, "it is polled");
      Poll::Pending
    }
  }

  impl Drop for Bomb {
    fn drop(&mut self) {
      panic!("it is dropped");
    }
  }

  /// A future that panics as it is polled, or was not over, and panics as it is dropped.
  #[test]
  fn no_panic_leaves_a_task() {
    for is_polled in [true, false] {
      let (runs, mut ended) = running();
      let mut task = Box::pin(Held::new(Bomb { is_polled }, runs));
      let polled = task.as_mut().poll(&mut Context::from_waker(Waker::noop()));
      assert_eq!(polled.is_ready(), is_polled);
      drop(task);
      assert!((&mut ended).now_or_never().is_some());
    }
  }
}
