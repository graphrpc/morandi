use core::{
  sync::atomic::{AtomicUsize, Ordering},
  task::{Context, Waker},
};
use std::{
  sync::{Arc, Mutex},
  task::Wake,
};

use graphql_http_proto::{Full, Memory as _, Need};

use super::{Lent, Pool, Share};

#[derive(Default)]
struct Bell(AtomicUsize);

impl Wake for Bell {
  fn wake(self: Arc<Self>) {
    self.0.fetch_add(1, Ordering::Relaxed);
  }
}

impl Bell {
  fn rung(&self) -> usize {
    self.0.swap(0, Ordering::Relaxed)
  }
}

/// `share` is refused `octets`, and waits for them.
fn waits(share: &mut Share, octets: usize, bell: &Arc<Bell>) {
  assert_eq!(share.keep(octets, Need::Begin), Err(Full));
  let waker = Waker::from(Arc::clone(bell));
  share.wait(&Context::from_waker(&waker));
}

#[test]
fn what_begins_is_refused_and_what_has_begun_is_not() {
  let pool = Pool::new(100);
  let (mut a, mut b) = (pool.share(), pool.share());
  a.keep(60, Need::Begin).unwrap();
  assert_eq!(b.keep(41, Need::Begin), Err(Full));
  b.keep(40, Need::Begin).unwrap();
  // The number is of all that it keeps, and not of what is new.
  a.keep(60, Need::Begin).unwrap();
  a.keep(500, Need::GoOn).unwrap();
  assert_eq!(pool.used(), 540);
  a.keep(10, Need::GoOn).unwrap();
  let mut c = pool.charge();
  c.set(9);
  c.set(7);
  assert_eq!(pool.used(), 57);
  // What a connection has when it ends goes back with it.
  drop((b, c));
  assert_eq!(pool.used(), 10);
  drop(a);
  assert_eq!(pool.used(), 0);
}

/// First come, first served: room wakes as many as have it, and one that is woken has it for
/// certain. Whoever comes behind them does not go before them.
#[test]
fn who_waits_is_served_in_turn() {
  let pool = Pool::new(100);
  let bells: [Arc<Bell>; 3] = Default::default();
  let rung = || bells.each_ref().map(|bell| bell.rung());
  let mut has = pool.share();
  has.keep(100, Need::Begin).unwrap();
  let mut shares = [pool.share(), pool.share(), pool.share()];
  for (share, bell) in shares.iter_mut().zip(&bells) {
    waits(share, 40, bell);
    // A task that wakes for something else asks and waits again, and stands where it stood.
    waits(share, 40, bell);
  }
  has.keep(70, Need::GoOn).unwrap();
  assert_eq!(rung(), [0; 3], "there is not enough for one");
  assert_eq!(pool.share().keep(1, Need::Begin), Err(Full));
  has.keep(20, Need::GoOn).unwrap();
  assert_eq!(rung(), [1, 1, 0]);
  assert_eq!(pool.used(), 100, "their octets are taken");
  // The second is gone before it runs, and what was taken for it goes to the third.
  let [mut first, second, mut third] = shares;
  drop(second);
  assert_eq!(rung(), [0, 0, 1]);
  first.keep(40, Need::Begin).unwrap();
  third.keep(40, Need::Begin).unwrap();
  first.go_on();
  assert_eq!((pool.used(), pool.in_line()), (100, 0));
}

/// The room can come between the refusal and the wait, and behind the wake too.
#[test]
fn who_waits_while_there_is_room_is_woken() {
  let pool = Pool::new(100);
  let bells: [Arc<Bell>; 2] = Default::default();
  let (mut has, mut wants) = (pool.share(), pool.share());
  has.keep(100, Need::Begin).unwrap();
  assert_eq!(wants.keep(1, Need::Begin), Err(Full));
  has.keep(0, Need::GoOn).unwrap();
  let waker = Waker::from(Arc::clone(&bells[0]));
  wants.wait(&Context::from_waker(&waker));
  assert_eq!(bells[0].rung(), 1);
  // Its task has another waker since, and waits with that before it has asked.
  let waker = Waker::from(Arc::clone(&bells[1]));
  wants.wait(&Context::from_waker(&waker));
  assert_eq!((bells[0].rung(), bells[1].rung()), (0, 1));
  wants.keep(1, Need::Begin).unwrap();
}

/// Its waker panics, and panics again as what it panicked with is dropped.
struct Breaks;

impl Wake for Breaks {
  fn wake(self: Arc<Self>) {
    struct Again;
    impl Drop for Again {
      fn drop(&mut self) {
        panic!("a waker that panics twice");
      }
    }
    std::panic::panic_any(Again);
  }
}

/// It is nobody's loss but its own: neither the octets, nor the wakes of those behind it, nor the
/// thread that gave room back.
#[test]
fn a_waker_that_panics_costs_no_octet() {
  let pool = Pool::new(100);
  let breaks = Waker::from(Arc::new(Breaks));
  let bell = Arc::new(Bell::default());
  // The room is there as it registers.
  let (mut has, mut wants) = (pool.share(), pool.share());
  has.keep(100, Need::Begin).unwrap();
  assert_eq!(wants.keep(50, Need::Begin), Err(Full));
  has.keep(0, Need::GoOn).unwrap();
  wants.wait(&Context::from_waker(&breaks));
  assert_eq!((pool.used(), pool.in_line()), (50, 1));
  drop(wants);
  assert_eq!((pool.used(), pool.in_line()), (0, 0));

  // It comes while another waits behind.
  has.keep(100, Need::Begin).unwrap();
  let (mut first, mut second) = (pool.share(), pool.share());
  assert_eq!(first.keep(50, Need::Begin), Err(Full));
  first.wait(&Context::from_waker(&breaks));
  waits(&mut second, 50, &bell);
  drop(has);
  assert_eq!(bell.rung(), 1);
  drop((first, second));
  assert_eq!((pool.used(), pool.in_line()), (0, 0));
}

/// A place in the line keeps a waker, and a waker can keep all of a task.
#[test]
fn who_leaves_leaves_nothing_behind() {
  let pool = Pool::new(100);
  let bell = Arc::new(Bell::default());
  let mut has = pool.share();
  has.keep(100, Need::Begin).unwrap();
  let mut shares: Vec<_> = (0..1_000).map(|_| pool.share()).collect();
  shares.iter_mut().for_each(|share| waits(share, 50, &bell));
  assert_eq!((pool.in_line(), Arc::strong_count(&bell)), (1_000, 1_001));
  // One in two is dropped, and the others need no memory any more.
  let mut at = 0;
  shares.retain(|_| {
    at += 1;
    at % 2 == 0
  });
  shares.iter_mut().for_each(Share::go_on);
  assert_eq!((pool.in_line(), Arc::strong_count(&bell)), (0, 1));
  assert_eq!((pool.used(), bell.rung()), (100, 0));

  // A small one stood behind a large one, which is gone: nothing was given back, and it fits.
  has.keep(50, Need::GoOn).unwrap();
  let (mut large, mut small) = (pool.share(), pool.share());
  waits(&mut large, 80, &bell);
  waits(&mut small, 50, &bell);
  assert_eq!(bell.rung(), 0);
  drop(large);
  assert_eq!(bell.rung(), 1);
  small.keep(50, Need::Begin).unwrap();

  // Nobody stands in the line any more, so whoever comes is let in.
  drop((has, small));
  pool.share().keep(100, Need::Begin).unwrap();
}

/// Room for one wakes one, and to find it takes no look at the others.
#[test]
fn a_crowd_costs_a_step_for_each() {
  const CROWD: usize = 10_000;
  let pool = Pool::new(1);
  let bell = Arc::new(Bell::default());
  let mut has = pool.share();
  has.keep(1, Need::Begin).unwrap();
  let mut crowd: Vec<_> = (0..CROWD).map(|_| pool.share()).collect();
  for share in &mut crowd {
    waits(share, 1, &bell);
    waits(share, 1, &bell);
  }
  drop(has);
  for mut share in crowd {
    assert_eq!(bell.rung(), 1);
    share.keep(1, Need::Begin).unwrap();
  }
  assert_eq!((pool.used(), pool.in_line()), (0, 0));
  let looks = pool.looks();
  assert!(looks <= 8 * CROWD, "{looks} looks");
}

/// Threads that ask, wait, are woken and leave. The numbers are right in the end, and nobody hangs.
#[test]
fn many_threads_share_one_limit() {
  /// Unparks its thread, or ends its sleep before it begins.
  struct Thread(std::thread::Thread);
  impl Wake for Thread {
    fn wake(self: Arc<Self>) {
      self.0.unpark();
    }
  }
  let pool = Pool::new(3);
  let most = Mutex::new(0);
  std::thread::scope(|scope| {
    for seed in 0..8_u64 {
      let (pool, most) = (&pool, &most);
      scope.spawn(move || {
        let waker = Waker::from(Arc::new(Thread(std::thread::current())));
        let mut dice = seed + 1;
        for _ in 0..2_000 {
          dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
          let mut share = pool.share();
          let wanted = 1 + usize::try_from(dice >> 62).unwrap() % 3;
          let leaves = dice >> 60 & 3 == 0;
          while share.keep(wanted, Need::Begin).is_err() {
            share.wait(&Context::from_waker(&waker));
            if leaves {
              break;
            }
            let slept = std::time::Instant::now();
            std::thread::park_timeout(core::time::Duration::from_secs(20));
            assert!(slept.elapsed().as_secs() < 20, "nobody woke it");
          }
          let used = pool.used();
          let mut most = most.lock().unwrap();
          *most = used.max(*most);
        }
      });
    }
  });
  assert_eq!((pool.used(), pool.in_line()), (0, 0));
  assert!(*most.lock().unwrap() <= 3);
}

/// A thread has one buffer, and whoever finds none makes one.
#[test]
fn a_thread_lends_one_buffer() {
  let mut first = Lent::take();
  assert!(first.place().is_empty(), "nobody has read on this thread");
  let at = first.buffer().as_ptr();
  let mut inner = Lent::take();
  let other = inner.buffer().as_ptr();
  assert_ne!(at, other);
  drop(inner);
  assert_eq!(Lent::take().buffer().as_ptr(), other);
  drop(first);
  assert_eq!(Lent::take().buffer().as_ptr(), at);
}
