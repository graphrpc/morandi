use std::{
  boxed::Box,
  cell::RefCell,
  net::{IpAddr, Ipv4Addr},
  num::NonZeroU32,
  sync::Arc,
};

use futures_util::FutureExt as _;

use super::{Jobs, Seated, done_there};
use crate::{
  Options,
  admission::{Admission, Admitted},
  running::running,
};

std::thread_local! {
  static SOURCE: RefCell<Option<Seated>> = const { RefCell::new(None) };
}

/// A thread that is there at once, though not before the source has ended.
fn ends_and_begins(thread: Box<dyn FnOnce() + Send>) {
  drop(SOURCE.take());
  thread();
}

/// The source ends as its job is handed over, and a thread takes the job before its ticket is in the
/// seat. Nothing of the application's begins then.
#[test]
fn a_source_that_ends_as_it_hands_over_a_job() {
  let admission = Arc::new(Admission::new(&Options::new().resolve().unwrap()));
  let Admitted::Serve(place) = admission.admit(IpAddr::V4(Ipv4Addr::LOCALHOST)) else {
    panic!("there is a place");
  };
  let (runs, mut ended) = running();
  let jobs = Jobs::new(ends_and_begins, NonZeroU32::MIN, Arc::new(place), runs);
  for ends in [false, true] {
    let source = Seated::new();
    let seat = source.0.clone();
    let kept = if ends {
      SOURCE.set(Some(source));
      None
    } else {
      Some(source)
    };
    let has_begun = Arc::new(());
    let begins = Arc::clone(&has_begun);
    let done = done_there(&jobs, &seat, move || Arc::strong_count(&begins));
    let done = done.now_or_never().expect("the thread was there at once");
    assert_eq!(done, (!ends).then_some(2));
    assert_eq!(Arc::strong_count(&has_begun), 1, "nothing holds the job");
    drop(kept);
  }
  drop(jobs);
  assert!((&mut ended).now_or_never().is_some());
}
