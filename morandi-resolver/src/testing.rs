//! What the tests of several modules use.

use core::{
  future::poll_fn,
  pin::pin,
  task::{Context, Poll, Waker},
};
use std::{
  sync::Arc,
  task::Wake,
  thread::{self, Thread},
};

/// Runs each row, a function of the kind, in a shared program and in a local one.
macro_rules! in_both_kinds {
  ($($row:ident),+ $(,)?) => {
    mod shared {
      $(#[test]
      fn $row() {
        super::$row::<crate::Shared>();
      })+
    }

    mod local {
      $(#[test]
      fn $row() {
        super::$row::<crate::Local>();
      })+
    }
  };
}
pub(crate) use in_both_kinds;

/// The same for rows that make answers, each a plain function in which `K` is the kind. A table
/// keeps a closure, whose type has no name, so no function that is generic over the kind makes one.
#[cfg(feature = "graphql")]
macro_rules! tables_of_both_kinds {
  ($($(#[$attribute:meta])* fn $row:ident() $body:block)+) => {
    mod shared_tables {
      use super::*;
      type K = crate::Shared;
      $($(#[$attribute])* #[test] fn $row() $body)+
    }

    mod local_tables {
      use super::*;
      type K = crate::Local;
      $($(#[$attribute])* #[test] fn $row() $body)+
    }
  };
}
#[cfg(feature = "graphql")]
pub(crate) use tables_of_both_kinds;

struct Unpark(Thread);

impl Wake for Unpark {
  fn wake(self: Arc<Self>) {
    self.0.unpark();
  }
}

/// Runs `future` to its end on this thread.
pub(crate) fn block_on<T>(future: impl Future<Output = T>) -> T {
  let waker = Waker::from(Arc::new(Unpark(thread::current())));
  let mut cx = Context::from_waker(&waker);
  let mut future = pin!(future);
  loop {
    match future.as_mut().poll(&mut cx) {
      Poll::Ready(value) => return value,
      Poll::Pending => thread::park(),
    }
  }
}

/// Lets others run `times` times.
pub(crate) async fn step_back(mut times: usize) {
  poll_fn(|cx| {
    if times == 0 {
      return Poll::Ready(());
    }
    times -= 1;
    cx.waker().wake_by_ref();
    Poll::Pending
  })
  .await;
}
