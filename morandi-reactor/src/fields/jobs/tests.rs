use std::{
  boxed::Box,
  cell::RefCell,
  net::{IpAddr, Ipv4Addr},
  num::NonZeroU32,
  sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc::channel,
  },
  time::{Duration, Instant},
  vec::Vec,
};

use futures_util::FutureExt as _;

use super::Jobs;
use crate::{
  Options,
  admission::{Admission, Admitted, Permit},
  running::running,
};

const THREADS: usize = 4;
const AT_MOST: NonZeroU32 = NonZeroU32::new(4).unwrap();

std::thread_local! {
  /// The threads that were asked for, until the test runs them.
  static ASKED: RefCell<Vec<Box<dyn FnOnce() + Send>>> = const { RefCell::new(Vec::new()) };
}

fn ask(thread: Box<dyn FnOnce() + Send>) {
  ASKED.with_borrow_mut(|asked| asked.push(thread));
}

fn asked() -> usize {
  ASKED.with_borrow(Vec::len)
}

fn run_one() {
  let thread = ASKED.with_borrow_mut(|asked| asked.remove(0));
  thread();
}

/// A runtime that has stopped.
fn refuse(thread: Box<dyn FnOnce() + Send>) {
  drop(thread);
}

/// A thread of its own for each.
fn begin(thread: Box<dyn FnOnce() + Send>) {
  std::thread::spawn(thread);
}

fn place() -> Arc<Permit> {
  let admission = Arc::new(Admission::new(&Options::new().resolve().unwrap()));
  let Admitted::Serve(permit) = admission.admit(IpAddr::V4(Ipv4Addr::LOCALHOST)) else {
    panic!("there is a place");
  };
  Arc::new(permit)
}

impl Jobs {
  /// How many workers are counted, and how many jobs wait.
  fn counts(&self) -> (u32, usize) {
    let line = self.line.look();
    (line.workers, line.waiting.len())
  }
}

/// Nobody can end a thread that blocks, and a job that a runtime drops is over too.
#[test]
fn work_that_blocks_is_waited_for() {
  for is_done in [true, false] {
    let (runs, mut ended) = running();
    let jobs = Jobs::new(ask, AT_MOST, place(), runs);
    let ticket = jobs.hand_over(|| ());
    drop(jobs);
    assert!((&mut ended).now_or_never().is_none());
    if is_done {
      run_one();
    } else {
      ASKED.take();
    }
    assert!((&mut ended).now_or_never().is_some());
    drop(ticket);
  }
}

/// Whoever asks for more than so many at once waits, and what was given up by then never begins.
#[test]
fn one_connection_has_so_many_threads() {
  let place = place();
  let jobs = Jobs::new(ask, AT_MOST, Arc::clone(&place), running().0);
  let done = Arc::new(AtomicUsize::new(0));
  let job = || {
    let done = Arc::clone(&done);
    jobs.hand_over(move || {
      done.fetch_add(1, Ordering::Relaxed);
    })
  };
  let mut wanted: Vec<_> = (0..THREADS).map(|_| job()).collect();
  let given_up = job();
  wanted.push(job());
  drop(given_up);
  assert_eq!(asked(), THREADS);

  // It does all that wait, and is not counted any more.
  run_one();
  assert_eq!(done.load(Ordering::Relaxed), THREADS + 1);
  assert_eq!(jobs.counts(), (3, 0));
  wanted.push(job());
  assert_eq!(asked(), THREADS);

  // The connection is over, and those that were asked for hold its place until they have run.
  drop(jobs);
  assert!(Arc::strong_count(&place) > 1);
  (0..THREADS).for_each(|_| run_one());
  assert_eq!(done.load(Ordering::Relaxed), THREADS + 2);
  assert_eq!(Arc::strong_count(&place), 1);
}

/// They are taken in the order in which they came, also behind some that were given up.
#[test]
fn the_line_keeps_its_order() {
  let jobs = Jobs::new(ask, NonZeroU32::MIN, place(), running().0);
  let order = Arc::new(Mutex::new(Vec::new()));
  let mut tickets = Vec::new();
  for at in 0..1_000 {
    let order = Arc::clone(&order);
    let ticket = jobs.hand_over(move || order.lock().unwrap().push(at));
    if at % 3 == 0 {
      tickets.push(ticket);
    }
  }
  assert_eq!(asked(), 1);
  run_one();
  let wanted: Vec<_> = (0..1_000).step_by(3).collect();
  assert_eq!(*order.lock().unwrap(), wanted);
}

/// One waits for a channel to close, and one that was given up behind it holds the sender. So that one
/// goes with its ticket, whoever else comes or goes.
#[test]
fn what_is_given_up_lets_go_at_once() {
  let (runs, mut ended) = running();
  let jobs = Jobs::new(begin, NonZeroU32::MIN, place(), runs);
  let (holds, closes) = channel::<()>();
  let (begins, has_begun) = channel();
  let waits = jobs.hand_over(move || {
    begins.send(()).unwrap();
    assert!(closes.recv().is_err());
  });
  has_begun.recv().unwrap();
  let behind = jobs.hand_over(move || drop(holds));
  drop(jobs);
  drop(behind);
  let begun = Instant::now();
  while (&mut ended).now_or_never().is_none() {
    assert!(
      begun.elapsed() < Duration::from_secs(20),
      "it waits for ever"
    );
    std::thread::sleep(Duration::from_millis(1));
  }
  drop(waits);
}

/// Ten thousand come and go behind one that blocks, and nothing of them is left.
#[test]
fn those_that_come_and_go_leave_nothing() {
  let jobs = Jobs::new(ask, NonZeroU32::MIN, place(), running().0);
  let first = jobs.hand_over(|| ());
  let held = Arc::new(());
  for _ in 0..10_000 {
    let held = Arc::clone(&held);
    drop(jobs.hand_over(move || drop(held)));
    assert_eq!(jobs.counts(), (1, 1));
  }
  assert_eq!(Arc::strong_count(&held), 1);
  drop(first);
  assert_eq!(jobs.counts(), (1, 0));
  run_one();
  assert_eq!(jobs.counts(), (0, 0));
}

/// A runtime that runs nothing any more leaves neither a job nor a worker behind.
#[test]
fn what_a_runtime_refuses_is_dropped() {
  let jobs = Jobs::new(refuse, NonZeroU32::MIN, place(), running().0);
  let held = Arc::new(());
  for _ in 0..3 {
    let held = Arc::clone(&held);
    let _ticket = jobs.hand_over(move || drop(held));
    assert_eq!(jobs.counts(), (0, 0));
  }
  assert_eq!(Arc::strong_count(&held), 1);

  // Two were asked for, and one of them is refused. The other does what waits.
  let jobs = Jobs::new(ask, NonZeroU32::new(2).unwrap(), place(), running().0);
  let tickets = [(); 3].map(|()| {
    let held = Arc::clone(&held);
    jobs.hand_over(move || drop(held))
  });
  drop(ASKED.with_borrow_mut(|asked| asked.remove(0)));
  assert_eq!(jobs.counts(), (1, 3));
  run_one();
  assert_eq!(jobs.counts(), (0, 0));
  assert_eq!(Arc::strong_count(&held), 1);
  drop(tickets);
}
