use core::task::{Context, Poll};

use futures_util::task::noop_waker_ref;

use super::{Inbox, send};

/// Whoever always has something ready does not keep out what a task has sent, nor the other way
/// round.
#[test]
fn neither_waits_for_the_other_to_be_empty() {
  let mut cx = Context::from_waker(noop_waker_ref());
  let mut take = |inbox: &mut Inbox<u32>| match inbox.poll_next(&mut cx) {
    Poll::Ready(mut told) => told.take(),
    Poll::Pending => None,
  };
  let mut inbox = Inbox::new();
  for at in 0..10 {
    inbox.put(at);
  }
  send(&inbox.sender(), 100);
  let first = [take(&mut inbox), take(&mut inbox)];
  assert!(first.contains(&Some(100)), "{first:?}");

  let mut inbox = Inbox::new();
  for at in 0..10 {
    send(&inbox.sender(), at);
  }
  inbox.put(100);
  let first = [take(&mut inbox), take(&mut inbox)];
  assert!(first.contains(&Some(100)), "{first:?}");
  // Each is in its order, and all of them come.
  let rest: Vec<_> = core::iter::from_fn(|| take(&mut inbox)).collect();
  assert_eq!(rest, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
  assert!(!inbox.has_ready());
}
