//! The pool under every order in which the steps of a few threads can come, and under what a weak
//! memory may show them.

use core::task::{Context, Waker};
use std::{
  sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
  },
  task::Wake,
};

use graphql_http_proto::{Memory as _, Need};
use loom::{
  model::Builder,
  sync::{
    Mutex,
    atomic::{AtomicU64, Ordering as Order, fence},
  },
  thread,
};

use super::steps::{Lock, Number, Steps};

/// The steps of the model, which it puts in another order each time.
struct Tried;

impl Steps for Tried {
  type Number = AtomicU64;
  type Lock<T: Send + 'static> = Mutex<T>;

  fn fence() {
    fence(Order::SeqCst);
  }
}

impl Number for AtomicU64 {
  fn new(value: u64) -> Self {
    Self::new(value)
  }

  fn get(&self) -> u64 {
    self.load(Order::Relaxed)
  }

  fn add(&self, more: u64) {
    self.fetch_add(more, Order::Relaxed);
  }

  fn sub(&self, less: u64) {
    self.fetch_sub(less, Order::Relaxed);
  }

  fn change(&self, was: u64, to: u64) -> Result<(), u64> {
    let (won, lost) = (Order::Relaxed, Order::Relaxed);
    self.compare_exchange_weak(was, to, won, lost).map(|_| ())
  }
}

impl<T: Send> Lock<T> for Mutex<T> {
  fn new(value: T) -> Self {
    Self::new(value)
  }

  fn with<O>(&self, work: impl FnOnce(&mut T) -> O) -> O {
    work(&mut self.lock().unwrap())
  }
}

type Pool = super::Pool<Tried>;
type Share = super::Share<Tried>;

/// Runs `steps` in every order in which a thread is stopped at most three times before it would wait
/// by itself. Two threads have few more, and three have more than a test can try.
fn all_orders(steps: impl Fn() + Send + Sync + 'static) {
  let mut model = Builder::new();
  model.preemption_bound = Some(3);
  model.check(steps);
}

#[derive(Default)]
struct Bell(AtomicBool);

impl Wake for Bell {
  fn wake(self: Arc<Self>) {
    self.0.store(true, Ordering::Relaxed);
  }
}

/// Refused, `share` waits. Answers whether it was refused, and what rings then.
fn asks(share: &mut Share) -> Option<Arc<Bell>> {
  if share.keep(1, Need::Begin).is_ok() {
    return None;
  }
  let bell = Arc::new(Bell::default());
  share.wait(&Context::from_waker(&Waker::from(Arc::clone(&bell))));
  Some(bell)
}

/// Every thread is through, and there is room. So whoever waits was woken, and has it.
fn is_served(share: &mut Share, bell: Option<&Bell>) {
  if let Some(bell) = bell {
    assert!(
      bell.0.load(Ordering::Relaxed),
      "it sleeps, and there is room"
    );
    assert!(
      share.keep(1, Need::Begin).is_ok(),
      "it was woken for nothing"
    );
  }
}

#[test]
fn room_that_comes_while_one_goes_to_sleep() {
  all_orders(|| {
    let pool = Pool::over(1);
    let (mut has, mut wants) = (pool.share(), pool.share());
    assert!(has.keep(1, Need::Begin).is_ok());
    let gives = thread::spawn(move || drop(has));
    let bell = asks(&mut wants);
    gives.join().unwrap();
    is_served(&mut wants, bell.as_deref());
    drop(wants);
    assert_eq!((pool.used(), pool.in_line()), (0, 0));
  });
}

/// The first of two who wait is dropped, at whatever moment: before there is room, while the octets
/// are taken for it, or behind that.
#[test]
fn one_who_leaves_does_not_take_the_wake_along() {
  all_orders(|| {
    let pool = Pool::over(1);
    let (mut has, mut first, mut second) = (pool.share(), pool.share(), pool.share());
    assert!(has.keep(1, Need::Begin).is_ok());
    let _ = asks(&mut first);
    let gives = thread::spawn(move || drop(has));
    let leaves = thread::spawn(move || drop(first));
    let bell = asks(&mut second);
    gives.join().unwrap();
    leaves.join().unwrap();
    is_served(&mut second, bell.as_deref());
    drop(second);
    assert_eq!((pool.used(), pool.in_line()), (0, 0));
  });
}

/// The octets of one who gives are enough for one of two who wait, and those of both for both. Behind
/// them the line is empty, and whoever comes then is let in at once.
#[test]
fn two_who_wait_are_both_served_and_leave_no_trace() {
  all_orders(|| {
    let pool = Pool::over(2);
    let mut have = [pool.share(), pool.share()];
    let mut want = [pool.share(), pool.share()];
    for share in &mut have {
      assert!(share.keep(1, Need::Begin).is_ok());
    }
    let first = asks(&mut want[0]);
    let [a, b] = have;
    let gives = thread::spawn(move || drop(a));
    let second = asks(&mut want[1]);
    drop(b);
    gives.join().unwrap();
    is_served(&mut want[0], first.as_deref());
    is_served(&mut want[1], second.as_deref());
    drop(want);
    assert_eq!((pool.used(), pool.in_line()), (0, 0));
    assert!(
      pool.share().keep(2, Need::Begin).is_ok(),
      "it stands behind nobody"
    );
  });
}

/// One who waits leaves by itself, while room comes. The line forgets it.
#[test]
fn one_who_needs_nothing_any_more() {
  all_orders(|| {
    let pool = Pool::over(1);
    let (mut has, mut wants) = (pool.share(), pool.share());
    assert!(has.keep(1, Need::Begin).is_ok());
    let _ = asks(&mut wants);
    let gives = thread::spawn(move || drop(has));
    wants.go_on();
    gives.join().unwrap();
    assert_eq!((pool.used(), pool.in_line()), (0, 0));
    assert!(
      pool.share().keep(1, Need::Begin).is_ok(),
      "it stands behind nobody"
    );
  });
}

/// A task has another waker than before, and its octets are taken for it meanwhile. The one that it
/// has now is woken.
#[test]
fn one_who_waits_again_with_another_waker() {
  all_orders(|| {
    let pool = Pool::over(1);
    let (mut has, mut wants) = (pool.share(), pool.share());
    assert!(has.keep(1, Need::Begin).is_ok());
    let _ = asks(&mut wants);
    let gives = thread::spawn(move || drop(has));
    let bell = Arc::new(Bell::default());
    wants.wait(&Context::from_waker(&Waker::from(Arc::clone(&bell))));
    gives.join().unwrap();
    is_served(&mut wants, Some(&bell));
  });
}

/// One who comes and goes takes no octets that belong to who waits, and hides none.
#[test]
fn one_who_comes_beside_who_waits() {
  all_orders(|| {
    let pool = Pool::over(1);
    let (mut has, mut passes, mut wants) = (pool.share(), pool.share(), pool.share());
    assert!(has.keep(1, Need::Begin).is_ok());
    let gives = thread::spawn(move || drop(has));
    let comes = thread::spawn(move || {
      let _ = passes.keep(1, Need::Begin);
      drop(passes);
    });
    let bell = asks(&mut wants);
    gives.join().unwrap();
    comes.join().unwrap();
    is_served(&mut wants, bell.as_deref());
    drop(wants);
    assert_eq!((pool.used(), pool.in_line()), (0, 0));
  });
}
