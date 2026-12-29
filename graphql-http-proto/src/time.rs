//! The machine's clock. It reads none: the driver converts its own clock into these.

use core::time::Duration;

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
use ::fulmar::proto::websocket::time::Instant as WebSocketInstant;

/// A monotonic point in time, as the span since an origin the driver chooses.
///
/// Every `Instant` a connection is given must come from one clock. Arithmetic is checked and
/// never panics: an overflow, or a subtraction that would be negative, is `None`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Instant(Duration);

impl Instant {
  /// The instant `since_origin` after the driver's origin.
  #[inline]
  pub const fn from_duration(since_origin: Duration) -> Self {
    Self(since_origin)
  }

  /// The span from the driver's origin to this instant.
  #[inline]
  pub const fn as_duration(&self) -> Duration {
    self.0
  }

  /// This instant moved forward by `duration`, or `None` if that overflows.
  #[inline]
  pub fn checked_add_duration(self, duration: Duration) -> Option<Self> {
    self.0.checked_add(duration).map(Self)
  }

  /// The span from `earlier` to this instant, or `None` if `earlier` is the later of the two.
  #[inline]
  pub const fn checked_duration_since(self, earlier: Self) -> Option<Duration> {
    self.0.checked_sub(earlier.0)
  }
}

/// Crate-internal adapter implementing the WebSocket core's clock trait over [`Instant`] without
/// exposing a dependency trait on the public type.
#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(crate) struct WsInstant(Instant);

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
impl WsInstant {
  #[inline]
  pub(crate) const fn new(instant: Instant) -> Self {
    Self(instant)
  }

  #[cfg(all(test, feature = "std"))]
  #[inline]
  pub(crate) const fn into_instant(self) -> Instant {
    self.0
  }
}

#[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
impl WebSocketInstant for WsInstant {
  #[inline]
  fn checked_add_duration(self, dur: Duration) -> Option<Self> {
    self.0.checked_add_duration(dur).map(Self)
  }

  #[inline]
  fn checked_duration_since(self, earlier: Self) -> Option<Duration> {
    self.0.checked_duration_since(earlier.0)
  }
}

/// What every `handle_*` call is told about the time.
#[derive(Clone, Copy, Debug)]
pub struct Now {
  /// The monotonic clock, for deadlines and timers.
  pub mono: Instant,
  /// Wall-clock seconds since the Unix epoch, for the `Date` field, `Last-Modified`, preconditions
  /// and a principal's expiry.
  pub unix: i64,
}

#[cfg(all(test, feature = "std"))]
mod tests;
