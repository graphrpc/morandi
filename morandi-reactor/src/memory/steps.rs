//! The steps that a pool is made of, which the order of threads can change.
//!
//! A server takes the ones of the standard library. A test takes others, which are tried in every
//! order. The pool is one code over either.

use std::sync::{
  Mutex, PoisonError,
  atomic::{AtomicU64, Ordering, fence},
};

/// Where a pool's numbers and its lock come from.
pub(crate) trait Steps: Send + Sync + 'static {
  type Number: Number;
  type Lock<T: Send + 'static>: Lock<T>;

  /// What stands in front of it, in one thread, is seen by whoever sees what stands behind another
  /// one that comes later: a fence that is sequentially consistent.
  fn fence();
}

/// A number that threads share. No step of it orders anything but the number itself, so whoever
/// needs more takes a [fence](Steps::fence).
pub(crate) trait Number: Send + Sync {
  fn new(value: u64) -> Self;
  fn get(&self) -> u64;
  fn add(&self, more: u64);
  fn sub(&self, less: u64);
  /// Makes it `to` if it is `was`, and answers what it is otherwise. It may fail for no reason, and
  /// then answers what it is all the same.
  fn change(&self, was: u64, to: u64) -> Result<(), u64>;
}

/// A value that one thread uses at a time.
pub(crate) trait Lock<T>: Send + Sync {
  fn new(value: T) -> Self;
  fn with<O>(&self, work: impl FnOnce(&mut T) -> O) -> O;
}

/// Those of the standard library.
pub(crate) struct Real;

impl Steps for Real {
  type Number = AtomicU64;
  type Lock<T: Send + 'static> = Mutex<T>;

  fn fence() {
    fence(Ordering::SeqCst);
  }
}

impl Number for AtomicU64 {
  fn new(value: u64) -> Self {
    Self::new(value)
  }

  fn get(&self) -> u64 {
    self.load(Ordering::Relaxed)
  }

  fn add(&self, more: u64) {
    self.fetch_add(more, Ordering::Relaxed);
  }

  fn sub(&self, less: u64) {
    self.fetch_sub(less, Ordering::Relaxed);
  }

  fn change(&self, was: u64, to: u64) -> Result<(), u64> {
    let changed = self.compare_exchange_weak(was, to, Ordering::Relaxed, Ordering::Relaxed);
    changed.map(|_| ())
  }
}

impl<T: Send> Lock<T> for Mutex<T> {
  fn new(value: T) -> Self {
    Self::new(value)
  }

  /// A panic of an earlier `work` is no matter here: whoever uses it changes the value so that
  /// nothing is left half-way.
  fn with<O>(&self, work: impl FnOnce(&mut T) -> O) -> O {
    work(&mut self.lock().unwrap_or_else(PoisonError::into_inner))
  }
}
