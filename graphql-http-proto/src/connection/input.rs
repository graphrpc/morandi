//! Bounded connection input buffer: one owned allocation, compacted in place.

use core::num::NonZeroU32;
use std::vec::Vec;

/// The first allocation, made at the first read. It holds the largest request head `h1-proto`
/// reads, so a connection that only ever sends small requests never grows past it.
const INITIAL_ALLOC_CAP: usize = 16_384;

/// Minimum offered read slice that qualifies for full-read rate-window renewal, and the trailing
/// spare space below which [`InputBuffer::read_buffer`] compacts first when `start >= filled`.
pub(crate) const FULL_READ_MIN: usize = 8_192;

/// The largest layout a byte allocation can have.
const MAX_ALLOC_BYTES: usize = isize::MAX as usize;

/// An error from an out-of-bounds read commit or consumption on [`InputBuffer`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InputError {
  /// The driver reported more bytes read than `read_buffer()` offered.
  ReadOverflow,
  /// The machine tried to consume more bytes than are currently buffered.
  ConsumeOverflow,
}

/// Where the spare space behind the unread bytes comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Room {
  /// It is there.
  Spare,
  /// The unread bytes move to the front.
  Compact,
  /// The allocation grows.
  Grow,
}

/// Bounded input buffer whose consumptions move a cursor and never the unread backlog.
///
/// The unread bytes are `buf[start..start + filled]`. Everything behind them is spare space that
/// is already initialised, so it is offered again without being zeroed again. When the spare space
/// runs out, [`read_buffer`](Self::read_buffer) makes more in one of two ways:
///
/// - **compaction** moves the backlog to the front, in place, when at least as many bytes were
///   consumed as remain, or when the caller is starved;
/// - **growth** at least doubles the allocation, up to `max`, and zeroes only what it adds.
///
/// Both are paid for by the bytes that went before them, so reading costs amortised constant time
/// per byte.
pub(crate) struct InputBuffer {
  /// Backing storage. Its length is the initialised capacity. One that is lent can be longer than
  /// `max`, and what stands behind that is never used.
  buf: Vec<u8>,
  /// Offset of the first unread byte. `start + filled <= size()`, and 0 while `filled` is 0.
  start: usize,
  /// Number of unread bytes.
  filled: usize,
  /// Bytes exposed by the most recent [`read_buffer`](Self::read_buffer) call and not yet
  /// committed or invalidated.
  offered: usize,
  /// Maximum capacity, and so the maximum number of unread bytes.
  max: usize,
}

impl InputBuffer {
  /// Creates an empty input buffer bounded at `max` bytes. Nothing is allocated until the first
  /// read.
  pub(crate) fn new(max: NonZeroU32) -> Self {
    Self {
      buf: Vec::new(),
      start: 0,
      filled: 0,
      offered: 0,
      max: usize::try_from(max.get())
        .unwrap_or(MAX_ALLOC_BYTES)
        .min(MAX_ALLOC_BYTES),
    }
  }

  /// Returns a writable slice for the driver to read into.
  ///
  /// `starved` says that no buffered byte can be consumed until more arrive, as when the buffer
  /// ends inside a request head.
  ///
  /// - **Starved:** `None` only when `max` bytes are buffered, so the pending unit can never fit.
  /// - **Not starved:** `None` also while a buffer at its full capacity has consumed less than it
  ///   still holds. The caller can make progress on what it has, and compacting now would move the
  ///   whole backlog for a few bytes of space.
  pub(crate) fn read_buffer(&mut self, starved: bool) -> Option<&mut [u8]> {
    self.offered = 0;
    match self.room(starved)? {
      Room::Spare => {}
      Room::Compact => self.compact(),
      Room::Grow => self.grow(),
    }
    let end = self.unread_end();
    let size = self.size();
    let spare = self.buf.get_mut(end..size)?;
    self.offered = spare.len();
    Some(spare)
  }

  /// Whether [`read_buffer`](Self::read_buffer) would return a slice. It moves and allocates
  /// nothing.
  pub(crate) fn has_room(&self, starved: bool) -> bool {
    self.room(starved).is_some()
  }

  /// Bytes currently offered by the most recent [`read_buffer`](Self::read_buffer) call.
  #[inline]
  pub(crate) const fn offered(&self) -> usize {
    self.offered
  }

  /// Commits `n` newly read bytes from the slice most recently returned by
  /// [`read_buffer`](Self::read_buffer).
  pub(crate) fn commit_read(&mut self, n: usize) -> Result<(), InputError> {
    if n > self.offered {
      return Err(InputError::ReadOverflow);
    }
    let Some(filled) = self.filled.checked_add(n) else {
      return Err(InputError::ReadOverflow);
    };
    self.filled = filled;
    self.offered = 0;
    Ok(())
  }

  /// Unread bytes currently held in the buffer.
  #[inline]
  pub(crate) fn buffered(&self) -> &[u8] {
    self.buf.get(self.start..self.unread_end()).unwrap_or(&[])
  }

  /// At most the first `n` unread bytes, to change in place.
  pub(crate) fn front_mut(&mut self, n: usize) -> &mut [u8] {
    let end = self.start.saturating_add(n.min(self.filled));
    self.buf.get_mut(self.start..end).unwrap_or(&mut [])
  }

  /// Drops `n` consumed bytes from the front by moving the cursor. An emptied buffer starts over
  /// at its front, which costs nothing.
  pub(crate) fn consume(&mut self, n: usize) -> Result<(), InputError> {
    let Some(filled) = self.filled.checked_sub(n) else {
      return Err(InputError::ConsumeOverflow);
    };
    self.filled = filled;
    self.start = if filled == 0 {
      0
    } else {
      self.start.saturating_add(n)
    };
    self.offered = 0;
    Ok(())
  }

  /// Number of unread bytes currently buffered.
  #[inline]
  pub(crate) const fn len(&self) -> usize {
    self.filled
  }

  /// Whether no unread bytes are buffered.
  #[inline]
  pub(crate) const fn is_empty(&self) -> bool {
    self.filled == 0
  }

  /// Maximum number of unread bytes.
  #[cfg(all(test, feature = "std"))]
  pub(crate) const fn max(&self) -> usize {
    self.max
  }

  /// Drops all unread bytes while keeping the allocation for reuse.
  pub(crate) fn clear(&mut self) {
    self.start = 0;
    self.filled = 0;
    self.offered = 0;
  }

  /// How much of the allocation is used.
  #[inline]
  pub(crate) fn size(&self) -> usize {
    self.buf.len().min(self.max)
  }

  /// Offset just past the last unread byte.
  #[inline]
  const fn unread_end(&self) -> usize {
    self.start.saturating_add(self.filled)
  }

  /// How there is spare space behind the unread bytes, or `None` to defer.
  fn room(&self, starved: bool) -> Option<Room> {
    if self.filled >= self.max {
      return None;
    }
    let spare = self.size().saturating_sub(self.unread_end());
    // With `start >= filled` the bytes moved are covered by bytes already consumed. Compact before
    // offering fewer than `FULL_READ_MIN` bytes so small kept framing tails do not shrink reads.
    if spare < FULL_READ_MIN && self.start > 0 && self.start >= self.filled {
      return Some(Room::Compact);
    }
    if spare > 0 {
      return Some(Room::Spare);
    }
    if self.size() < self.max {
      return Some(Room::Grow);
    }
    // A starved unit is consumed whole once it is complete, so its own bytes cover this move.
    if starved && self.start > 0 {
      return Some(Room::Compact);
    }
    None
  }

  /// Moves the unread bytes to the front of the allocation.
  fn compact(&mut self) {
    let end = self.unread_end().min(self.size());
    let start = self.start.min(end);
    self.buf.copy_within(start..end, 0);
    self.start = 0;
  }

  /// How large the next allocation is: twice this one, within `INITIAL_ALLOC_CAP` and `max`.
  fn grown(&self) -> usize {
    let len = self.size();
    len.saturating_mul(2).max(INITIAL_ALLOC_CAP).min(self.max)
  }

  /// How large an allocation is that has room for the unread bytes and for more behind them.
  pub(crate) fn roomy(&self) -> usize {
    self.filled.max(self.least())
  }

  /// How large the smallest allocation is.
  pub(crate) fn least(&self) -> usize {
    INITIAL_ALLOC_CAP.min(self.max)
  }

  /// Goes on in `buffer`, which has nothing in it. This has no unread byte.
  pub(crate) fn lend(&mut self, buffer: Vec<u8>) {
    self.clear();
    self.buf = buffer;
  }

  /// Moves the unread bytes to an allocation of `octets` and no less than they are. Answers the one
  /// before.
  pub(crate) fn move_out(&mut self, octets: usize) -> Vec<u8> {
    let unread = self.buffered();
    let mut into = Vec::with_capacity(octets.max(unread.len()));
    into.extend_from_slice(unread);
    into.resize(octets.max(self.filled), 0);
    self.start = 0;
    self.offered = 0;
    core::mem::replace(&mut self.buf, into)
  }

  /// Hands out the allocation of a buffer that is empty. The next read makes another.
  pub(crate) fn release(&mut self) -> Vec<u8> {
    self.clear();
    core::mem::take(&mut self.buf)
  }

  /// Grows the allocation in its place.
  fn grow(&mut self) {
    let len = self.buf.len();
    let next = self.grown();
    // `reserve_exact`, since the growth `resize` would do by itself may pass `max`.
    self.buf.reserve_exact(next.saturating_sub(len));
    self.buf.resize(next, 0);
  }

  #[cfg(all(test, feature = "std"))]
  pub(crate) fn capacity(&self) -> usize {
    self.buf.capacity()
  }
}

#[cfg(all(test, feature = "std"))]
mod tests;
