//! The stop of one server, as each of its connections hears it.

use core::{
  future::Future,
  pin::Pin,
  task::{Context, Poll, ready},
  time::Duration,
};
use std::sync::{Arc, OnceLock};

use agnostic_lite::{LocalRuntimeLite, RuntimeLite, time::Instant as _};

use crate::Shutdown;

/// When a server is over. `None` past what the clock can say, which is never.
pub(crate) type EndsAt<R> = Option<<R as LocalRuntimeLite>::Instant>;

/// Gives the instant at which everything has to be over, once the server is told to stop.
///
/// It is one for all clones: the first that hears of the stop reads the clock, and that is the
/// server's own as a rule. A connection whose task runs late has what is left, and not a grace of
/// its own.
pub(crate) struct Stop<R: RuntimeLite> {
  signal: Shutdown,
  at: Arc<OnceLock<EndsAt<R>>>,
}

impl<R: RuntimeLite> Stop<R> {
  pub(crate) fn new(signal: Shutdown) -> Self {
    Self {
      signal,
      at: Arc::default(),
    }
  }
}

impl<R: RuntimeLite> Clone for Stop<R> {
  fn clone(&self) -> Self {
    Self {
      signal: self.signal.clone(),
      at: Arc::clone(&self.at),
    }
  }
}

impl<R: RuntimeLite> Future for Stop<R> {
  type Output = EndsAt<R>;

  fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<EndsAt<R>> {
    let grace = ready!(Pin::new(&mut self.signal).poll(cx));
    let at = self.at.get_or_init(|| R::now().checked_add(grace));
    Poll::Ready(*at)
  }
}

/// How long it is until `at`.
pub(crate) fn left<R: RuntimeLite>(at: EndsAt<R>) -> Duration {
  at.map_or(Duration::MAX, |at| at.duration_since(R::now()))
}
