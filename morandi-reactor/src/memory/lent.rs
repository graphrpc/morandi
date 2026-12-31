//! The buffer that a thread reads into.

use core::cell::Cell;
use std::{vec, vec::Vec};

/// How many octets a pass reads at once. A connection that is refused memory holds as many without
/// being counted, so this bounds that too.
const SIZE: usize = 16_384;

std::thread_local! {
  /// This thread's buffer, while no pass has it. A pass does not wait for anything, so a thread has
  /// one pass at a time, whatever runtime it belongs to.
  static OF_THIS_THREAD: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
}

/// The buffer of the thread that polls a connection. It goes back when this is dropped.
///
/// If the application polls another connection inside of this one, that one finds none here and
/// makes its own.
pub(crate) struct Lent(Vec<u8>);

impl Lent {
  /// The one of this thread, or nothing if it has none yet.
  pub(crate) fn take() -> Self {
    // A thread that is ending has none any more.
    Self(OF_THIS_THREAD.try_with(Cell::take).unwrap_or_default())
  }

  /// The buffer, to be lent. A connection that takes it out puts it back.
  pub(crate) fn buffer(&mut self) -> &mut Vec<u8> {
    if self.0.is_empty() {
      self.0 = vec![0; SIZE];
    }
    &mut self.0
  }

  /// Where it goes back to, whether it was lent or not.
  pub(crate) fn place(&mut self) -> &mut Vec<u8> {
    &mut self.0
  }
}

impl Drop for Lent {
  fn drop(&mut self) {
    let buffer = core::mem::take(&mut self.0);
    if !buffer.is_empty() {
      let _ = OF_THIS_THREAD.try_with(|place| place.set(buffer));
    }
  }
}
