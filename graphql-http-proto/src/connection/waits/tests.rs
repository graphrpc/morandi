use core::{num::NonZeroU32, time::Duration};

use super::{Bound, keeps_up};
use crate::Instant;

#[test]
fn a_window_asks_for_the_rate_and_no_more() {
  let rate = NonZeroU32::new(1_024).unwrap();
  let thirty_seconds = Duration::from_secs(30).as_nanos();
  assert!(keeps_up(30_720, rate, thirty_seconds));
  assert!(!keeps_up(30_719, rate, thirty_seconds));
  assert!(keeps_up(u64::MAX, rate, thirty_seconds));
  assert!(!keeps_up(u64::MAX, NonZeroU32::MAX, u128::MAX));

  let half_ms = Duration::from_micros(500).as_nanos();
  assert!(!keeps_up(0, rate, half_ms));
  assert!(keeps_up(1, rate, half_ms));
  assert!(!keeps_up(0, NonZeroU32::MIN, 1));
}

#[test]
fn a_bound_is_at_once_at_an_instant_or_never() {
  let now = Instant::from_duration(Duration::from_secs(1));
  let second = Duration::from_secs(1);
  assert_eq!(Bound::after(Duration::ZERO, now), Bound::AtOnce);
  assert_eq!(
    Bound::after(second, now),
    Bound::At(Instant::from_duration(second * 2))
  );
  assert_eq!(Bound::after(Duration::MAX, now), Bound::Never);
}

#[test]
fn the_least_bound_is_over_first() {
  let at = |ms| Bound::At(Instant::from_duration(Duration::from_millis(ms)));
  let latest = at(u64::MAX);
  let bounds = [Bound::AtOnce, at(0), at(1), latest, Bound::Never];
  assert!(bounds.is_sorted_by(|one, next| one < next));
}
