//! What blocks for one connection.

use core::{mem, num::NonZeroU32, panic::AssertUnwindSafe};
use std::{
  boxed::Box,
  collections::BTreeMap,
  panic::catch_unwind,
  sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use crate::{
  admission::Permit,
  running::Running,
  task::{Blocking, quiet_drop},
};

/// The jobs of one connection that block.
///
/// Nobody can end one that has begun, whoever has gone meanwhile. So each holds the connection's place
/// under the limits until it is over, and only so many run at a time. A client that takes back what it
/// asks for, or leaves and comes again, would otherwise have any number of them. Calls and sources have
/// a line each, since a source that waits for its next event has a thread for as long.
///
/// The rest stand in a line, and are taken from it in the order in which they came. One that nobody
/// waits for any more leaves it at once, with all that it holds: another job may wait for just that to
/// go.
#[derive(Clone)]
pub(crate) struct Jobs {
  blocking: Blocking,
  at_most: NonZeroU32,
  // Dropped in this order.
  line: Line,
  _place: Arc<Permit>,
  _running: Running,
}

type Work = Box<dyn FnOnce() + Send>;

/// A clone is the same one.
#[derive(Clone, Default)]
struct Line(Arc<Mutex<Stand>>);

/// Where somebody stands here, there is a [`Worker`].
#[derive(Default)]
struct Stand {
  workers: u32,
  /// Those that nobody has taken, each by the number of its ticket.
  waiting: BTreeMap<u64, Work>,
  next: u64,
}

impl Line {
  /// Nothing under the lock can panic half-way, and nothing of the application's runs or is dropped
  /// there.
  fn look(&self) -> MutexGuard<'_, Stand> {
    self.0.lock().unwrap_or_else(PoisonError::into_inner)
  }
}

/// The place of a job in its line. Dropped, it takes the job out, unless that has begun.
#[must_use = "a job whose ticket is dropped does not begin"]
pub(crate) struct Ticket {
  line: Line,
  number: u64,
}

impl Drop for Ticket {
  fn drop(&mut self) {
    let given_up = self.line.look().waiting.remove(&self.number);
    quiet_drop(given_up);
  }
}

/// One thread for the jobs of a line. It is counted from the time that it is asked for, until it is
/// dropped or finds the line empty.
struct Worker {
  jobs: Jobs,
  is_counted: bool,
}

impl Worker {
  /// Does one job after another, until none is left.
  fn run(mut self) {
    while let Some(work) = self.take() {
      if let Err(payload) = catch_unwind(AssertUnwindSafe(work)) {
        quiet_drop(payload);
      }
    }
  }

  /// Takes the first in the line. Where there is none the worker is not counted from here on, by the
  /// same look: whoever comes behind it asks for another.
  fn take(&mut self) -> Option<Work> {
    let mut line = self.jobs.line.look();
    let first = line.waiting.pop_first();
    if first.is_none() {
      line.workers = line.workers.saturating_sub(1);
      self.is_counted = false;
    }
    first.map(|(_, work)| work)
  }
}

impl Drop for Worker {
  fn drop(&mut self) {
    if !self.is_counted {
      return;
    }
    // The runtime has not run it, as one that stops does not. If there is no other either, nobody comes
    // for those that wait.
    let left = {
      let mut line = self.jobs.line.look();
      line.workers = line.workers.saturating_sub(1);
      if line.workers == 0 {
        mem::take(&mut line.waiting)
      } else {
        BTreeMap::new()
      }
    };
    left.into_values().for_each(quiet_drop);
  }
}

impl Jobs {
  /// `blocking` runs what blocks, on a thread that may, and `at_most` so many at a time.
  pub(crate) fn new(
    blocking: Blocking,
    at_most: NonZeroU32,
    place: Arc<Permit>,
    running: Running,
  ) -> Self {
    Self {
      blocking,
      at_most,
      line: Line::default(),
      _place: place,
      _running: running,
    }
  }

  /// Has `work` done when it is its turn. It is dropped without that where its ticket is dropped before,
  /// or the runtime runs nothing any more.
  pub(crate) fn hand_over(&self, work: impl FnOnce() + Send + 'static) -> Ticket {
    let mut line = self.line.look();
    let number = line.next;
    line.next = line.next.saturating_add(1);
    line.waiting.insert(number, Box::new(work));
    let asks = line.workers < self.at_most.get();
    if asks {
      line.workers = line.workers.saturating_add(1);
    }
    drop(line);
    let ticket = Ticket {
      line: self.line.clone(),
      number,
    };
    if asks {
      let worker = Worker {
        jobs: self.clone(),
        is_counted: true,
      };
      (self.blocking)(Box::new(move || worker.run()));
    }
    ticket
  }
}

#[cfg(test)]
mod tests;
