//! An operation without a runtime, on the thread that asks for it.

use core::{
  iter,
  pin::pin,
  sync::atomic::{AtomicBool, Ordering},
  task::{Context, Poll, Waker},
};
use std::{
  sync::Arc,
  task::Wake,
  thread::{self, Thread},
};

use futures_util::StreamExt as _;

use super::{Operation, Response, Responses};
use crate::{Holds, Resolver};

/// What wakes one thread. That it was rung is kept here, since the thread has one token for all who
/// park on it: a resolver that parks inside of its poll takes the token that a wake has left.
struct Bell {
  thread: Thread,
  is_rung: AtomicBool,
}

impl Wake for Bell {
  fn wake(self: Arc<Self>) {
    self.wake_by_ref();
  }

  fn wake_by_ref(self: &Arc<Self>) {
    // Before the token, which whoever looks at this may have parked for. A swap and no store: with two
    // wakers at once, a second store would end the release sequence of the first, and the thread could
    // take the flag without seeing what the first had made ready.
    self.is_rung.swap(true, Ordering::Release);
    self.thread.unpark();
  }
}

/// A thread that waits, and the one waker for all that it waits for.
struct Sleeper {
  bell: Arc<Bell>,
  waker: Waker,
}

impl Sleeper {
  /// The current thread.
  fn new() -> Self {
    let bell = Arc::new(Bell {
      thread: thread::current(),
      is_rung: AtomicBool::new(false),
    });
    let waker = Waker::from(Arc::clone(&bell));
    Self { bell, waker }
  }

  /// Whether it is the current thread.
  fn is_here(&self) -> bool {
    self.bell.thread.id() == thread::current().id()
  }

  /// Runs `future` to its end on this thread, which sleeps while nobody has rung.
  fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
    let mut cx = Context::from_waker(&self.waker);
    let mut future = pin!(future);
    loop {
      // Taken before the poll. Whoever rings during it is heard behind it.
      self.bell.is_rung.swap(false, Ordering::Acquire);
      if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
        return value;
      }
      // A token that somebody else has left ends a `park` for nothing.
      while !self.bell.is_rung.load(Ordering::Acquire) {
        thread::park();
      }
    }
  }
}

impl<R: Resolver, K: Holds<R::Context>> Operation<R, K> {
  /// Runs it on this thread, and answers when it is done: for a program that blocks, which has no
  /// runtime.
  ///
  /// A resolver that waits is waited for, and the thread sleeps as long. So on a thread of a runtime
  /// this holds up all else that runs there, and for ever if the resolver waits for that: await the
  /// operation there. A resolver that needs a runtime, as one with a socket of tokio does, does not
  /// find one here.
  pub fn run(self) -> Response {
    Sleeper::new().block_on(self)
  }
}

impl<R: Resolver, K: Holds<R::Context>> Responses<R, K> {
  /// The same as an iterator, for a program that blocks: this thread waits for each response, as
  /// [`Operation::run`] does.
  pub fn run(mut self) -> impl Iterator<Item = Response> {
    let mut sleeper: Option<Sleeper> = None;
    iter::from_fn(move || {
      // The iterator of a shared program can go to another thread between two responses.
      let here = sleeper.take().filter(Sleeper::is_here);
      let here = sleeper.insert(here.unwrap_or_else(Sleeper::new));
      here.block_on(self.next())
    })
  }
}
