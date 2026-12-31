//! Tasks that end with their owner, guarded drops, and work that blocks.

use core::{
  panic::AssertUnwindSafe,
  pin::Pin,
  task::{Context, Poll, Waker},
};
use std::{boxed::Box, io, panic::catch_unwind};

use agnostic_lite::{AsyncSpawner, JoinHandle, RuntimeLite};
use futures_channel::oneshot;
use futures_util::FutureExt as _;

use crate::running::{Held, Running};

type Handle<R> = <<R as RuntimeLite>::Spawner as AsyncSpawner>::JoinHandle<()>;

/// A spawned task that ends with its owner. A handle alone does not do: tokio's detaches its task
/// when it is dropped, and smol's cancels it.
pub(crate) struct Task<R: RuntimeLite>(Option<Handle<R>>);

impl<R: RuntimeLite> Task<R> {
  /// Runs `future` until it is done, or this is dropped. The server does not return before it is
  /// dropped too, which can be a while behind this if it is in the middle of a poll.
  pub(crate) fn spawn(running: Running, future: impl Future<Output = ()> + Send + 'static) -> Self {
    Self(Some(R::spawn(Held::new(future, running))))
  }
}

impl<R: RuntimeLite> Drop for Task<R> {
  fn drop(&mut self) {
    if let Some(handle) = self.0.take() {
      JoinHandle::abort(handle);
    }
  }
}

/// Drops `value` inside an unwind boundary so a panicking destructor cannot unwind past a cleanup
/// path or abort a cancelled task. If dropping the caught panic payload itself panics, the nested
/// payload is forgotten rather than unwinding again.
pub(crate) fn quiet_drop<T>(value: T) {
  if let Err(payload) = catch_unwind(AssertUnwindSafe(move || drop(value)))
    && let Err(nested) = catch_unwind(AssertUnwindSafe(move || drop(payload)))
  {
    core::mem::forget(nested);
  }
}

/// Owns an application value held by a spawned task and drops it through [`quiet_drop`] if the
/// task is cancelled before first poll, while suspended, or on return.
pub(crate) struct Guarded<T>(Option<T>);

impl<T> Guarded<T> {
  /// Wraps `value` so its drop runs inside [`quiet_drop`].
  pub(crate) const fn new(value: T) -> Self {
    Self(Some(value))
  }

  /// Borrows the inner value while it is still present.
  pub(crate) fn as_ref(&self) -> Option<&T> {
    self.0.as_ref()
  }

  /// Borrows the inner value mutably while it is still present.
  pub(crate) fn as_mut(&mut self) -> Option<&mut T> {
    self.0.as_mut()
  }

  /// Takes the inner value so the caller can move or drop it explicitly.
  pub(crate) fn take(&mut self) -> Option<T> {
    self.0.take()
  }
}

impl<T> Drop for Guarded<T> {
  fn drop(&mut self) {
    if let Some(value) = self.0.take() {
      quiet_drop(value);
    }
  }
}

/// Awaits a boxed application future and drops it inside a separate unwind boundary so a panic in
/// poll, in drop, or in both returns `None` instead of unwinding out of the task or aborting
/// during cleanup.
pub(crate) async fn caught<F: Future + Unpin>(mut future: Guarded<F>) -> Option<F::Output> {
  let answer = {
    let inner = future.as_mut()?;
    AssertUnwindSafe(inner).catch_unwind().await
  };
  let dropped = match future.take() {
    Some(future) => catch_unwind(AssertUnwindSafe(move || drop(future))),
    None => Ok(()),
  };
  match (answer, dropped) {
    (Ok(value), Ok(())) => Some(value),
    (Ok(value), Err(payload)) => {
      quiet_drop(value);
      quiet_drop(payload);
      None
    }
    (Err(payload), Ok(())) => {
      quiet_drop(payload);
      None
    }
    (Err(poll_payload), Err(drop_payload)) => {
      quiet_drop(poll_payload);
      quiet_drop(drop_payload);
      None
    }
  }
}

/// What came of the first poll of a future.
pub(crate) enum First<T> {
  /// It is over, and dropped.
  Ready(T),
  /// It goes on. Nobody is woken for it before it is polled again.
  Waits,
  /// Its poll did, or its end.
  Panicked,
}

/// Polls `future` once, before a task is made for it, which one that is ready does not need.
///
/// The waker wakes nobody. Whoever goes on with the future polls it before it sleeps, and the waker
/// of the last poll is the one that counts.
pub(crate) fn poll_once<F: Future + Unpin>(future: &mut Guarded<F>) -> First<F::Output> {
  let Some(inner) = future.as_mut() else {
    return First::Panicked;
  };
  let mut cx = Context::from_waker(Waker::noop());
  let polled = catch_unwind(AssertUnwindSafe(|| Pin::new(inner).poll(&mut cx)));
  match polled {
    Ok(Poll::Pending) => First::Waits,
    Ok(Poll::Ready(answer)) => {
      let future = future.take();
      match catch_unwind(AssertUnwindSafe(move || drop(future))) {
        Ok(()) => First::Ready(answer),
        Err(payload) => {
          quiet_drop(answer);
          quiet_drop(payload);
          First::Panicked
        }
      }
    }
    Err(payload) => {
      quiet_drop(payload);
      drop(future.take().map(Guarded::new));
      First::Panicked
    }
  }
}

/// Runs work that blocks, where the runtime has it done. It is called on a task of the runtime's.
pub(crate) type Blocking = fn(Box<dyn FnOnce() + Send + 'static>);

/// The [`Blocking`] of `R`.
pub(crate) fn blocking<R: RuntimeLite>(work: Box<dyn FnOnce() + Send + 'static>) {
  R::spawn_blocking_detach(work);
}

/// Has `work` done on a thread of `R`'s that may block, and gives what it answers. It is done to its end
/// also where this is dropped: smol calls off what has not begun by then, if it has a handle to.
///
/// # Errors
///
/// The runtime has dropped it, or it has panicked.
pub(crate) async fn done_apart<R: RuntimeLite, T: Send + 'static>(
  work: impl FnOnce() -> T + Send + 'static,
) -> io::Result<T> {
  let (tells, told) = oneshot::channel();
  R::spawn_blocking_detach(move || drop(tells.send(work())));
  told
    .await
    .map_err(|_| io::Error::other("a job that blocks has not ended"))
}

#[cfg(test)]
mod tests {
  /// Nobody waits for it any more, and it had hardly begun.
  #[cfg(feature = "smol")]
  #[test]
  fn work_apart_is_done_though_nobody_waits() {
    use std::{
      sync::atomic::{AtomicUsize, Ordering},
      time::{Duration, Instant},
    };

    use agnostic_lite::smol::SmolRuntime;
    use futures_util::FutureExt as _;

    static DONE: AtomicUsize = AtomicUsize::new(0);
    for _ in 0..200 {
      let work = super::done_apart::<SmolRuntime, _>(|| DONE.fetch_add(1, Ordering::Relaxed));
      let _ = work.now_or_never();
    }
    let begun = Instant::now();
    while DONE.load(Ordering::Relaxed) < 200 {
      assert!(begun.elapsed() < Duration::from_secs(20), "{DONE:?}");
      std::thread::sleep(Duration::from_millis(1));
    }
  }

  use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
  };

  use futures_channel::mpsc;

  use super::Guarded;

  struct PanicOnDrop(Arc<AtomicBool>);

  impl Drop for PanicOnDrop {
    fn drop(&mut self) {
      self.0.store(true, Ordering::SeqCst);
      panic!("a secret in guarded drop");
    }
  }

  #[test]
  fn dropping_unbounded_receiver_guards_queued_items() {
    let dropped = Arc::new(AtomicBool::new(false));
    let (sender, receiver) = mpsc::unbounded();
    sender
      .unbounded_send(Guarded::new(PanicOnDrop(Arc::clone(&dropped))))
      .unwrap();
    drop(receiver);
    assert!(dropped.load(Ordering::SeqCst));
  }

  #[test]
  fn guarded_arc_drops_last_reference_without_unwinding() {
    let dropped = Arc::new(AtomicBool::new(false));
    let held = Guarded::new(Arc::new(PanicOnDrop(Arc::clone(&dropped))));
    assert!(held.as_ref().is_some());
    drop(held);
    assert!(dropped.load(Ordering::SeqCst));
  }

  /// A task that is ended while another thread polls it goes on to the end of that poll. The server
  /// hears of its end behind that, and behind the drop of all that it had.
  #[cfg(feature = "tokio")]
  #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
  async fn a_task_is_waited_for_to_the_end_of_its_poll() {
    use std::sync::mpsc::channel;

    use agnostic_lite::tokio::TokioRuntime;
    use futures_util::FutureExt as _;

    use crate::running::running;

    struct SaysSo(Arc<AtomicBool>);
    impl Drop for SaysSo {
      fn drop(&mut self) {
        std::thread::sleep(core::time::Duration::from_millis(20));
        self.0.store(true, Ordering::SeqCst);
      }
    }

    let (runs, mut ended) = running();
    let (is_in, comes_in) = channel();
    let (goes_on, may_go_on) = channel::<()>();
    let is_dropped = Arc::new(AtomicBool::new(false));
    let has = SaysSo(Arc::clone(&is_dropped));
    let task = super::Task::<TokioRuntime>::spawn(runs, async move {
      let _has = has;
      is_in.send(()).unwrap();
      let _ = may_go_on.recv();
      core::future::pending::<()>().await;
    });
    tokio::task::block_in_place(|| comes_in.recv().unwrap());
    drop(task);
    assert!(
      (&mut ended).now_or_never().is_none(),
      "it is in the middle of a poll"
    );
    goes_on.send(()).unwrap();
    ended.await;
    assert!(is_dropped.load(Ordering::SeqCst));
  }
}
