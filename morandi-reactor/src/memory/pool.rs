//! One limit for what the connections of a server keep, and the line of those who wait for it.
//!
//! # Why no wake is lost
//!
//! How much is `used` and how many `waiters` there are stand in two atomic numbers, and the lock
//! guards the line alone. So whoever finds room takes it by one step, and whoever gives back takes
//! the lock only where somebody waits.
//!
//! | Who gives back | Who waits |
//! |---|---|
//! | takes its octets off `used` | stands in the line, and counts itself in `waiters` |
//! | a fence | a fence |
//! | looks at `waiters`: is there anybody, it serves the line | serves the line, itself perhaps |
//!
//! The two fences have an order. If the one on the left is first, the one who waits finds the room.
//! If it is second, the one who gives back finds who waits.
//!
//! To serve the line is to take the octets that its first one wants, on its behalf and under the
//! lock, and to wake that one alone. So a wake is never for nothing, and the line is served in its
//! order. One that is dropped before it takes them gives them back, as anything else that it has, and
//! that serves the next.
//!
//! One who looked at the line when it was empty can still take room that comes back a moment later,
//! and the first one then waits for the next. Whoever looks behind that sees the line.
//!
//! # Wakers that panic
//!
//! A waker is code from elsewhere. It is cloned before anything is changed, and woken and dropped
//! behind that, never under the lock. A panic of either is caught: the thread that gives room back
//! has nothing to do with it, and the others in the line are to be served.

use core::{
  fmt,
  panic::AssertUnwindSafe,
  task::{Context, Waker},
};
use std::{collections::BTreeMap, panic::catch_unwind, sync::Arc};

use graphql_http_proto::{Full, Memory, Need};

use crate::task::quiet_drop;

use super::steps::{Lock, Number, Real, Steps};

/// All the memory of one server that is counted.
pub(crate) struct Pool<S: Steps = Real> {
  /// How many octets may be used before nothing more begins.
  limit: u64,
  used: S::Number,
  /// How many stand in the line. It is changed under its lock.
  waiters: S::Number,
  line: S::Lock<Line>,
}

/// Who waits, first come, first served.
#[derive(Default)]
pub(crate) struct Line {
  /// The number of the last one who came.
  last: u64,
  waiting: BTreeMap<u64, Waiting>,
  /// The octets that were taken for one who has not come for them yet.
  taken: BTreeMap<u64, u64>,
  /// How often one in the line was looked at.
  #[cfg(test)]
  looks: usize,
}

struct Waiting {
  octets: u64,
  waker: Waker,
}

impl Pool {
  /// One in which nothing begins that would pass `limit` octets.
  pub(crate) fn new(limit: u64) -> Arc<Self> {
    Self::over(limit)
  }
}

impl<S: Steps> Pool<S> {
  /// [`new`](Pool::new), over the steps of anybody.
  pub(super) fn over(limit: u64) -> Arc<Self> {
    Arc::new(Self {
      limit,
      used: Number::new(0),
      waiters: Number::new(0),
      line: Lock::new(Line::default()),
    })
  }

  /// What one connection has of it, which is nothing yet.
  pub(crate) fn share(self: &Arc<Self>) -> Share<S> {
    Share {
      pool: Arc::clone(self),
      kept: 0,
      refused: 0,
      place: None,
    }
  }

  /// For a buffer that has nothing yet.
  pub(crate) fn charge(self: &Arc<Self>) -> Charge<S> {
    Charge {
      pool: Arc::clone(self),
      octets: 0,
    }
  }

  /// One look at the line. Nothing in there can panic half-way: no waker is woken, cloned or dropped
  /// under the lock.
  fn look<O>(&self, work: impl FnOnce(&mut Line) -> O) -> O {
    self.line.with(|line| {
      #[cfg(test)]
      {
        line.looks += 1;
      }
      work(line)
    })
  }

  /// Takes `octets`, whatever is left.
  fn take(&self, octets: u64) {
    self.used.add(octets);
  }

  /// Takes `octets` if they fit under the limit.
  fn take_room(&self, octets: u64) -> bool {
    let mut used = self.used.get();
    loop {
      let Some(after) = used
        .checked_add(octets)
        .filter(|&after| after <= self.limit)
      else {
        return false;
      };
      match self.used.change(used, after) {
        Ok(()) => return true,
        Err(now) => used = now,
      }
    }
  }

  /// Takes `octets` for one that does not stand in the line, if they fit and nobody waits.
  fn begin(&self, octets: u64) -> bool {
    // Whoever is not seen here stands in the line since a moment ago, and is served behind this.
    self.waiters.get() == 0 && self.take_room(octets)
  }

  /// `octets` are used no longer.
  fn give(&self, octets: u64) {
    if octets == 0 {
      return;
    }
    self.used.sub(octets);
    S::fence();
    if self.waiters.get() > 0 {
      self.serve();
    }
  }

  /// Serves the line until its first one wants more than there is.
  fn serve(&self) {
    while let Some(waker) = self.serve_one() {
      ring(waker);
    }
  }

  fn serve_one(&self) -> Option<Waker> {
    self.look(|line| {
      let first = line.waiting.first_entry()?;
      if !self.take_room(first.get().octets) {
        return None;
      }
      let (place, Waiting { octets, waker }) = first.remove_entry();
      self.waiters.sub(1);
      line.taken.insert(place, octets);
      Some(waker)
    })
  }

  /// One who wants `octets`, and is woken by `waker`, stands in the line from here on. Answers where.
  /// It has to [serve the line](Self::serve_behind) next.
  fn enter(&self, octets: u64, waker: Waker) -> u64 {
    self.look(|line| {
      line.last = line.last.saturating_add(1);
      let place = line.last;
      line.waiting.insert(place, Waiting { octets, waker });
      self.waiters.add(1);
      place
    })
  }

  /// Serves the line behind what the caller has changed in it.
  fn serve_behind(&self) {
    S::fence();
    self.serve();
  }

  /// The one at `place` wants `octets`, and is woken by `waker` from here on.
  fn stay(&self, place: u64, octets: u64, waker: Waker) {
    let (before, is_served) = self.look(|line| {
      if line.taken.contains_key(&place) {
        return (Some(waker), true);
      }
      let before = line.waiting.insert(place, Waiting { octets, waker });
      (before.map(|before| before.waker), false)
    });
    match before {
      // The one that was woken for its octets can be an older waker, which wakes nobody any more.
      Some(waker) if is_served => ring(waker),
      before => quiet_drop(before),
    }
    self.serve_behind();
  }

  /// The octets that were taken for the one at `place`, who comes for them.
  fn collect(&self, place: u64) -> Option<u64> {
    self.line.with(|line| line.taken.remove(&place))
  }

  /// The one at `place` leaves the line. Answers the octets that were taken for it, which are its own
  /// from here on, and what it was woken by. The next one may want less than this one did, so the line
  /// has to be served behind this.
  fn leave(&self, place: u64) -> (u64, Option<Waiting>) {
    self.look(|line| {
      let waiting = line.waiting.remove(&place);
      if waiting.is_some() {
        self.waiters.sub(1);
      }
      (line.taken.remove(&place).unwrap_or(0), waiting)
    })
  }

  /// How many octets are used.
  #[cfg(test)]
  pub(crate) fn used(&self) -> u64 {
    self.used.get()
  }

  /// How many stand in the line, or have not come for what was taken for them.
  #[cfg(test)]
  pub(crate) fn in_line(&self) -> usize {
    self.line.with(|line| line.waiting.len() + line.taken.len())
  }

  #[cfg(test)]
  pub(super) fn looks(&self) -> usize {
    self.line.with(|line| line.looks)
  }
}

/// Wakes `waker`, whatever becomes of that.
fn ring(waker: Waker) {
  if let Err(payload) = catch_unwind(AssertUnwindSafe(move || waker.wake())) {
    quiet_drop(payload);
  }
}

/// How full a server's memory is, by the count that
/// [`with_memory_max`](crate::Options::with_memory_max) limits. Cheap to clone, and to ask.
///
/// The numbers are read one behind the other while the server runs, so two of them may not be of one
/// moment.
#[derive(Clone)]
pub struct MemoryUse(Arc<Pool>);

impl MemoryUse {
  pub(crate) fn of(pool: &Arc<Pool>) -> Self {
    Self(Arc::clone(pool))
  }

  /// How many octets are kept now. It can be more than [`max`](Self::max), since what has begun goes
  /// on.
  pub fn used(&self) -> u64 {
    self.0.used.get()
  }

  /// The octets beyond which nothing new begins.
  pub fn max(&self) -> u64 {
    self.0.limit
  }

  /// How many connections wait for memory now, and are not read.
  pub fn waiting(&self) -> u64 {
    self.0.waiters.get()
  }
}

impl fmt::Debug for MemoryUse {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("MemoryUse")
      .field("used", &self.used())
      .field("max", &self.max())
      .field("waiting", &self.waiting())
      .finish()
  }
}

/// The octets of one buffer that goes where its connection does not: to a thread that reads a file.
/// It stands beside the buffer, and gives them back where that is dropped.
pub(crate) struct Charge<S: Steps = Real> {
  pool: Arc<Pool<S>>,
  octets: u64,
}

impl<S: Steps> Charge<S> {
  /// The buffer has `octets` from here on. It is never refused, since a response is under way.
  pub(crate) fn set(&mut self, octets: usize) {
    let octets = self::octets(octets);
    let before = core::mem::replace(&mut self.octets, octets);
    if octets > before {
      self.pool.take(octets.saturating_sub(before));
    } else {
      self.pool.give(before.saturating_sub(octets));
    }
  }
}

impl<S: Steps> Drop for Charge<S> {
  fn drop(&mut self) {
    self.pool.give(self.octets);
  }
}

/// What one connection has of a [`Pool`]. Its drop gives all of it back, and leaves the line.
pub(crate) struct Share<S: Steps = Real> {
  pool: Arc<Pool<S>>,
  /// How many octets the machine keeps.
  kept: u64,
  /// How many octets it was refused last.
  refused: u64,
  /// Where it stands in the line.
  place: Option<u64>,
}

fn octets(n: usize) -> u64 {
  u64::try_from(n).unwrap_or(u64::MAX)
}

impl<S: Steps> Share<S> {
  /// Has the task of `cx` woken once it may keep what it was refused.
  pub(crate) fn wait(&mut self, cx: &Context<'_>) {
    let waker = cx.waker().clone();
    match self.place {
      Some(place) => self.pool.stay(place, self.refused, waker),
      None => {
        // It is noted before anybody is woken: that can be this one, whose octets are taken then.
        self.place = Some(self.pool.enter(self.refused, waker));
        self.pool.serve_behind();
      }
    }
  }

  /// It waits for nothing.
  pub(crate) fn go_on(&mut self) {
    if self.place.is_some() {
      self.leave(0);
    }
  }

  /// Leaves the line if it stands there, and gives back what was taken for it with `octets` more.
  fn leave(&mut self, octets: u64) {
    let Some(place) = self.place.take() else {
      self.pool.give(octets);
      return;
    };
    let (taken, waiting) = self.pool.leave(place);
    self.pool.give(octets.saturating_add(taken));
    self.pool.serve_behind();
    quiet_drop(waiting);
  }
}

impl<S: Steps> Memory for Share<S> {
  fn keep(&mut self, octets: usize, need: Need) -> Result<(), Full> {
    let octets = self::octets(octets);
    let mut begins = need == Need::Begin;
    if octets > self.kept
      && begins
      && let Some(place) = self.place
      && let Some(taken) = self.pool.collect(place)
    {
      self.place = None;
      self.kept = self.kept.saturating_add(taken);
      begins = false;
    }
    let more = octets.saturating_sub(self.kept);
    if more == 0 {
      let less = self.kept.saturating_sub(octets);
      self.kept = octets;
      self.pool.give(less);
      return Ok(());
    }
    if !begins {
      self.pool.take(more);
    } else if self.place.is_some() || !self.pool.begin(more) {
      self.refused = more;
      return Err(Full);
    }
    self.kept = octets;
    Ok(())
  }
}

impl<S: Steps> Drop for Share<S> {
  fn drop(&mut self) {
    self.leave(self.kept);
  }
}
