//! A site that panics, and panics once more as what has panicked is dropped.

use std::{
  net::SocketAddr,
  pin::Pin,
  sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc::{Receiver, Sender, channel},
  },
  task::{Context, Poll},
};

use morandi_reactor::{
  AuthInput, AuthRequest, Authorized, Denial, Download, DownloadError, Event, ServerEvent,
  resolver::{FileRequest, Site},
};
use morandi_resolver::{
  Answers, Failure, Holds, Resolver, Root, Shared,
  graphql::{Program, schema},
  object, read,
};

pub struct Bombs;

/// Who asks. One that is `armed` panics as it is dropped.
#[derive(Clone)]
pub struct Asks {
  armed: bool,
  /// It panics as its share is asked for.
  shares: bool,
}

/// How many connections have told that they wait for memory, which panics.
pub static WAITS: AtomicUsize = AtomicUsize::new(0);

impl Drop for Asks {
  fn drop(&mut self) {
    assert!(!self.armed, "a context that is dropped");
  }
}

/// Is ready with what it has, or panics twice.
enum Perhaps<T> {
  Ready(Option<T>),
  Bomb,
}

impl<T: Unpin> Future for Perhaps<T> {
  type Output = T;

  fn poll(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<T> {
    match &mut *self {
      Self::Ready(answer) => Poll::Ready(answer.take().expect("it is polled once")),
      Self::Bomb => panic!("a future that is polled"),
    }
  }
}

impl<T> Drop for Perhaps<T> {
  fn drop(&mut self) {
    assert!(!matches!(self, Self::Bomb), "a future that is dropped");
  }
}

impl Resolver for Bombs {
  type Context = Asks;
  type Error = Failure;
}

impl Site for Bombs {
  fn authenticate(
    &self,
    request: AuthRequest,
  ) -> impl Future<Output = Result<Authorized<Asks>, Denial>> + Send {
    let (AuthInput::Http { credential, .. } | AuthInput::WsInit { credential, .. }) = request.input
    else {
      return Perhaps::Bomb;
    };
    let (armed, shares) = match credential.as_deref() {
      Some(b"bomb") => return Perhaps::Bomb,
      Some(b"fuse") => (true, true),
      Some(_) => (true, false),
      None => (false, false),
    };
    Perhaps::Ready(Some(Ok(Authorized::new(Asks { armed, shares }))))
  }

  fn open_download(
    &self,
    _: &Asks,
    _: FileRequest,
  ) -> impl Future<Output = Result<Download, DownloadError>> + Send {
    Perhaps::Bomb
  }

  fn share_key(&self, who: &Asks, _: SocketAddr) -> Vec<u8> {
    assert!(!who.shares, "a share");
    Vec::new()
  }

  fn event(&self, event: ServerEvent<'_>) {
    if let ServerEvent::Connection {
      event: Event::WaitsForMemory,
      ..
    } = event
    {
      WAITS.fetch_add(1, Ordering::Relaxed);
      panic!("an event");
    }
  }
}

/// Dropped by whoever is the last to hold it, which it does not take well.
pub struct Last {
  /// Says that it asks who somebody is, and waits until it may go on.
  asks: Mutex<Option<(Sender<()>, Receiver<()>)>>,
}

impl Drop for Last {
  fn drop(&mut self) {
    panic!("a site that is dropped");
  }
}

impl Resolver for Last {
  type Context = Asks;
  type Error = Failure;
}

impl Site for Last {
  async fn authenticate(&self, _: AuthRequest) -> Result<Authorized<Asks>, Denial> {
    // The first poll is the connection's own, and the next one is a task's.
    let mut is_first = true;
    std::future::poll_fn(|cx| {
      cx.waker().wake_by_ref();
      if std::mem::take(&mut is_first) {
        Poll::Pending
      } else {
        Poll::Ready(())
      }
    })
    .await;
    let asks = self.asks.lock().unwrap().take();
    let (says, goes_on) = asks.expect("one client asks");
    says.send(()).unwrap();
    let _ = goes_on.recv();
    panic!("nobody is there any more");
  }
}

/// A program of [`Last`], and the two ends of its question.
pub fn last() -> (Program<Last>, Receiver<()>, Sender<()>) {
  let (says, said) = channel();
  let (lets, goes_on) = channel();
  let asks = Mutex::new(Some((says, goes_on)));
  (program_of(Last { asks }), said, lets)
}

pub fn program() -> Program<Bombs> {
  program_of(Bombs)
}

fn program_of<R: Resolver>(resolver: R) -> Program<R>
where
  Shared: Holds<R>,
{
  let query = object("Query", [("one", read(|_: &Root| 1))]);
  let answers: Answers<R> = [query].into_iter().collect();
  let table = answers.check(&schema("type Query { one: Int! }").unwrap());
  Program::new(table.unwrap(), resolver)
}
