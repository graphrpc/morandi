//! The application's code, whose panics end where it is called.

use core::mem;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Runs `code`. `None` where it panicked. What it had begun to change is for its caller to judge.
#[cfg(feature = "graphql")]
pub(crate) fn caught<T>(code: impl FnOnce() -> T) -> Option<T> {
  match catch_unwind(AssertUnwindSafe(code)) {
    Ok(value) => Some(value),
    Err(payload) => {
      dropped(payload);
      None
    }
  }
}

/// Drops `value`, whose destructor may panic.
pub(crate) fn dropped<T>(value: T) {
  let Err(payload) = catch_unwind(AssertUnwindSafe(|| drop(value))) else {
    return;
  };
  // What it panicked with may panic as it is dropped. What that panics with is not dropped at all.
  if let Err(nested) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
    mem::forget(nested);
  }
}
