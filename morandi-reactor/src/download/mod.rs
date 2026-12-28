//! Files that the application serves beside its GraphQL endpoint.

mod copy;

use core::{
  convert::Infallible,
  num::NonZeroU32,
  panic::AssertUnwindSafe,
  task::{Context, Poll},
};
use std::{boxed::Box, collections::HashMap, fs::File, io, panic::catch_unwind, sync::Arc};

use agnostic_lite::RuntimeLite;
use bytes_1::Bytes;
use futures_channel::mpsc;
use futures_util::{StreamExt as _, future::BoxFuture};
use graphql_http_proto::{
  App, Body, DownloadError, DownloadMethod, ExchangeId, Representation, RequestHead, Splice,
};

use crate::{
  admission::Permit,
  conn::host::SpliceError,
  task::{Guarded, Task, blocking, caught, quiet_drop},
};
use copy::SpliceCopy;

/// What a client asks to download. The server alone makes one, and more may come.
#[non_exhaustive]
pub struct DownloadRequest<A: App> {
  /// The path and the query behind the machine's `download_prefix`, as the client sent them.
  /// Decode it by segment, and refuse `..`, `%2F` and `%00`, before it goes near a file system.
  pub target: Box<str>,
  /// Whether it is a `GET` or a `HEAD`.
  pub method: DownloadMethod,
  /// Who asks.
  pub principal: A::Principal,
  /// The head of the request.
  pub head: Arc<RequestHead>,
}

/// An opened download: what it is, and where its octets come from.
#[non_exhaustive]
pub struct Download {
  /// What its response says of it.
  pub representation: Representation,
  /// Its octets. A source that is not of the kind that the representation's `body` states is a
  /// mistake, and its client is answered 500.
  pub source: DownloadSource,
}

impl Download {
  /// `representation`, with its octets from `source`.
  pub const fn new(representation: Representation, source: DownloadSource) -> Self {
    Self {
      representation,
      source,
    }
  }
}

/// Where the octets of a download come from.
#[non_exhaustive]
pub enum DownloadSource {
  /// From the application, for [`Body::Pull`].
  Pull(Box<dyn PullSource>),
  /// From a file that the server reads by itself, for [`Body::Splice`]. Its position is neither
  /// used nor changed on Unix, so clones of one `File` can be served at once there. On Windows
  /// their position moves, and nothing here goes by it.
  File(File),
}

/// Octets that the application gives when it is asked for them.
pub trait PullSource: Send + 'static {
  /// At least one and up to `max` octets from the octet `offset` of the representation on. None at
  /// all is its end, which a representation without a length has.
  ///
  /// An error cuts the download: its status has been sent.
  fn read(&mut self, offset: u64, max: NonZeroU32) -> BoxFuture<'_, io::Result<Bytes>>;
}

/// Whether the source is of the kind that the representation states.
fn agree(download: &Download) -> bool {
  matches!(
    (&download.representation.body, &download.source),
    (Body::Pull { .. }, DownloadSource::Pull(_)) | (Body::Splice { .. }, DownloadSource::File(_))
  )
}

/// The downloads of one connection, from the question until the machine lets go of them.
pub(crate) struct Downloads<R: RuntimeLite> {
  open: HashMap<ExchangeId, Source<R>>,
  answers: mpsc::UnboundedReceiver<Guarded<Answer>>,
  answering: mpsc::UnboundedSender<Guarded<Answer>>,
  /// The connection's place under the limits, which a read of a file holds too.
  place: Arc<Permit>,
  /// The server's shutdown guard, held by each positioned read until its file and buffer drop.
  running: mpsc::Sender<Infallible>,
  /// How much of a file is read at once.
  buffer: NonZeroU32,
}

/// Where one download is.
enum Source<R: RuntimeLite> {
  /// The application opens it.
  Opens {
    _task: Task<R>,
  },
  Pull(Guarded<Box<dyn PullSource>>),
  /// The application reads it. The task has the source, which its future borrows.
  Reads {
    _task: Task<R>,
  },
  File(SpliceCopy),
}

/// What a task brings back.
enum Answer {
  Opened {
    exchange: ExchangeId,
    result: Result<Download, DownloadError>,
  },
  Read {
    exchange: ExchangeId,
    source: Guarded<Box<dyn PullSource>>,
    result: Result<Bytes, DownloadError>,
  },
}

/// What the machine is told.
pub(crate) enum Told {
  Opened {
    exchange: ExchangeId,
    answer: Result<Representation, DownloadError>,
  },
  Pulled {
    exchange: ExchangeId,
    answer: Result<Bytes, DownloadError>,
  },
}

/// Holds task-owned state ahead of the server's shutdown guard so Rust's field drop order always
/// releases application state and undeliverable answers before the shutdown guard drops, including
/// on cancellation before first poll.
struct TaskHold<T> {
  state: T,
  answering: mpsc::UnboundedSender<Guarded<Answer>>,
  _running: mpsc::Sender<Infallible>,
}

/// Forces `FnOnce` inference on a closure before wrapping it in [`AssertUnwindSafe`].
fn call_once<T, F: FnOnce() -> T>(f: F) -> F {
  f
}

/// Sends an answer back to the connection wrapped in [`Guarded`] so closed-channel sends and
/// receiver teardown drop application values inside an unwind boundary.
fn send_answer(answering: &mpsc::UnboundedSender<Guarded<Answer>>, answer: Answer) {
  let _ = answering.unbounded_send(Guarded::new(answer));
}

impl<R: RuntimeLite> Downloads<R> {
  pub(crate) fn new(
    place: Arc<Permit>,
    running: mpsc::Sender<Infallible>,
    buffer: NonZeroU32,
  ) -> Self {
    let (answering, answers) = mpsc::unbounded();
    Self {
      open: HashMap::new(),
      answers,
      answering,
      place,
      running,
      buffer,
    }
  }

  /// Has the application open what `exchange` asks for. It is always answered, since the machine
  /// waits for that without a limit: a panic is a failure.
  pub(crate) fn open(
    &mut self,
    exchange: ExchangeId,
    make: impl FnOnce() -> Option<Guarded<BoxFuture<'static, Result<Download, DownloadError>>>>
    + Send
    + 'static,
  ) {
    let hold = TaskHold {
      state: Guarded::new(make),
      answering: self.answering.clone(),
      _running: self.running.clone(),
    };
    let task = Task::spawn(async move {
      let mut hold = hold;
      let result = match hold.state.take().and_then(|make| make()) {
        Some(future) => caught(future).await.unwrap_or(Err(DownloadError::Failed)),
        None => Err(DownloadError::Failed),
      };
      send_answer(&hold.answering, Answer::Opened { exchange, result });
    });
    self.open.insert(exchange, Source::Opens { _task: task });
  }

  /// Has the application read up to `max` octets from `offset` on.
  pub(crate) fn read(&mut self, exchange: ExchangeId, offset: u64, max: NonZeroU32) {
    let Some(open) = self.open.remove(&exchange) else {
      return;
    };
    let source = match open {
      Source::Pull(source) => source,
      // The machine asks for one piece at a time, and of what is pulled alone.
      open => {
        self.open.insert(exchange, open);
        return;
      }
    };
    let hold = TaskHold {
      state: source,
      answering: self.answering.clone(),
      _running: self.running.clone(),
    };
    let task = Task::spawn(async move {
      let mut hold = hold;
      let result = {
        let Some(inner) = hold.state.as_mut() else {
          return;
        };
        match catch_unwind(AssertUnwindSafe(call_once(move || inner.read(offset, max)))) {
          Ok(future) => match caught(Guarded::new(future)).await {
            Some(Ok(octets)) => Ok(octets),
            // What went wrong is the application's to log; drop the error guarded in case its
            // payload panics on drop.
            Some(Err(err)) => {
              quiet_drop(err);
              Err(DownloadError::Failed)
            }
            None => Err(DownloadError::Failed),
          },
          Err(payload) => {
            quiet_drop(payload);
            Err(DownloadError::Failed)
          }
        }
      };
      let source = core::mem::replace(&mut hold.state, Guarded::empty());
      send_answer(
        &hold.answering,
        Answer::Read {
          exchange,
          source,
          result,
        },
      );
    });
    self.open.insert(exchange, Source::Reads { _task: task });
  }

  /// Lets go of what was opened for `exchange`, and of the task that has it.
  pub(crate) fn close(&mut self, exchange: ExchangeId) {
    self.open.remove(&exchange);
  }

  /// The next answer for the machine.
  pub(crate) fn poll_answer(&mut self, cx: &mut Context<'_>) -> Poll<Told> {
    // This end keeps a sender, so the channel does not close.
    while let Poll::Ready(Some(mut answer)) = self.answers.poll_next_unpin(cx) {
      if matches!(
        answer.as_ref(),
        Some(Answer::Read { exchange, .. }) if !self.open.contains_key(exchange)
      ) {
        // Drop stale read answers while still inside `Guarded` so both `source` and any
        // application-owned `Bytes` payload in `result` unwind-guard cleanly.
        drop(answer);
        continue;
      }
      let Some(answer) = answer.take() else {
        continue;
      };
      match answer {
        Answer::Opened { exchange, result } => {
          let answer = self.opened(exchange, result);
          return Poll::Ready(Told::Opened { exchange, answer });
        }
        Answer::Read {
          exchange,
          source,
          result,
        } => {
          // The machine may have let go of it while it was read.
          if let Some(open) = self.open.get_mut(&exchange) {
            *open = Source::Pull(source);
            return Poll::Ready(Told::Pulled {
              exchange,
              answer: result,
            });
          }
          quiet_drop(result);
        }
      }
    }
    Poll::Pending
  }

  /// Keeps the source of what was opened. The machine closes it, whatever becomes of the exchange.
  fn opened(
    &mut self,
    exchange: ExchangeId,
    result: Result<Download, DownloadError>,
  ) -> Result<Representation, DownloadError> {
    self.open.remove(&exchange);
    let download = result?;
    if !agree(&download) {
      quiet_drop(download);
      return Err(DownloadError::Failed);
    }
    let source = match download.source {
      DownloadSource::Pull(source) => Source::Pull(Guarded::new(source)),
      DownloadSource::File(file) => Source::File(SpliceCopy::new(
        file,
        self.buffer,
        Arc::clone(&self.place),
        self.running.clone(),
        blocking::<R>,
      )),
    };
    self.open.insert(exchange, source);
    Ok(download.representation)
  }

  /// Octets of the file that `splice` names.
  pub(crate) fn poll_splice(
    &mut self,
    cx: &mut Context<'_>,
    splice: Splice,
  ) -> Poll<Result<&[u8], SpliceError>> {
    match self.open.get_mut(&splice.exchange) {
      Some(Source::File(copy)) => copy.poll(cx, splice.offset, splice.n),
      // The machine names a file from its opening to its close, so nobody can say what this is.
      _ => Poll::Ready(Err(SpliceError::Unsupported)),
    }
  }
}

#[cfg(all(test, feature = "tokio"))]
mod tests {
  use core::{
    num::NonZeroU32,
    sync::atomic::{AtomicBool, Ordering},
    task::{Context, Poll},
    time::Duration,
  };
  use std::{boxed::Box, io, sync::Arc};

  use agnostic_lite::tokio::TokioRuntime;
  use bytes_1::Bytes;
  use futures_channel::mpsc;
  use futures_util::{future::BoxFuture, task::noop_waker_ref};
  use graphql_http_proto::{Connection, Event, ExchangeId, Instant, Now, Options};

  use super::{Answer, Downloads, Guarded, PullSource, send_answer};
  use crate::{spool::tests::permit, tests::schema::TestApp};

  struct PanicOwner {
    dropped: Arc<AtomicBool>,
  }

  impl AsRef<[u8]> for PanicOwner {
    fn as_ref(&self) -> &[u8] {
      b"late-bytes"
    }
  }

  impl Drop for PanicOwner {
    fn drop(&mut self) {
      self.dropped.store(true, Ordering::SeqCst);
      panic!("panicking Bytes owner on stale download answer");
    }
  }

  struct DummySource;

  impl PullSource for DummySource {
    fn read(&mut self, _: u64, _: NonZeroU32) -> BoxFuture<'_, io::Result<Bytes>> {
      Box::pin(async { Ok(Bytes::new()) })
    }
  }

  fn sample_exchange() -> ExchangeId {
    let now = Now {
      mono: Instant::from_duration(Duration::ZERO),
      unix: 1_700_000_000,
    };
    let mut connection = Connection::<TestApp>::refusing(Arc::new(Options::new()), now);
    let request = b"GET / HTTP/1.1\r\nHost: x\r\n\r\n";
    connection.read_buffer().unwrap()[..request.len()].copy_from_slice(request);
    connection.handle_read(now, request.len());
    while let Some(event) = connection.poll_event() {
      if let Event::ExchangeDone { exchange, .. } = event {
        return exchange;
      }
    }
    panic!("expected ExchangeDone event");
  }

  #[test]
  fn stale_read_answer_drops_panicking_bytes_owner_inside_guard() {
    let (running, _ended) = mpsc::channel(0);
    let mut downloads =
      Downloads::<TokioRuntime>::new(permit(), running, NonZeroU32::new(65_536).unwrap());
    let dropped = Arc::new(AtomicBool::new(false));
    let payload = Bytes::from_owner(PanicOwner {
      dropped: Arc::clone(&dropped),
    });

    // Queue a read answer for an exchange already absent from `self.open` (as after `close`).
    send_answer(
      &downloads.answering,
      Answer::Read {
        exchange: sample_exchange(),
        source: Guarded::new(Box::new(DummySource)),
        result: Ok(payload),
      },
    );

    let mut cx = Context::from_waker(noop_waker_ref());
    assert!(matches!(downloads.poll_answer(&mut cx), Poll::Pending));
    assert!(dropped.load(Ordering::SeqCst));
  }

  #[tokio::test]
  async fn cancelled_download_tasks_hold_shutdown_guard_until_state_drops() {
    use core::convert::Infallible;
    use std::sync::Mutex;

    use futures_util::{FutureExt as _, StreamExt as _, future::pending};

    use super::Source;

    struct CheckGuard {
      ended: Arc<Mutex<mpsc::Receiver<Infallible>>>,
      held: Arc<AtomicBool>,
    }

    impl Drop for CheckGuard {
      fn drop(&mut self) {
        if self.ended.lock().unwrap().next().now_or_never().is_none() {
          self.held.store(true, Ordering::SeqCst);
        }
      }
    }

    // It asks again and again and does not wait to be woken: `CheckGuard` polls the same receiver,
    // which holds one waker.
    async fn has_ended(ended: &Mutex<mpsc::Receiver<Infallible>>) -> bool {
      for _ in 0..1_000 {
        let next = ended.lock().unwrap().next().now_or_never();
        if next.is_some() {
          return true;
        }
        tokio::task::yield_now().await;
      }
      false
    }

    struct PendingSource {
      _guard: CheckGuard,
    }

    impl PullSource for PendingSource {
      fn read(&mut self, _: u64, _: NonZeroU32) -> BoxFuture<'_, io::Result<Bytes>> {
        Box::pin(pending())
      }
    }

    // 1. `Downloads::open`: both pre-first-poll and suspended cancellation drop state before `_running`.
    for yield_before_cancel in [false, true] {
      let (running, ended) = mpsc::channel(0);
      let ended = Arc::new(Mutex::new(ended));
      let held = Arc::new(AtomicBool::new(false));
      let mut downloads =
        Downloads::<TokioRuntime>::new(permit(), running, NonZeroU32::new(65_536).unwrap());
      let guard = CheckGuard {
        ended: Arc::clone(&ended),
        held: Arc::clone(&held),
      };
      downloads.open(sample_exchange(), move || {
        Some(Guarded::new(Box::pin(async move {
          let _guard = guard;
          pending().await
        })))
      });
      if yield_before_cancel {
        tokio::task::yield_now().await;
      }
      drop(downloads);
      assert!(has_ended(&ended).await);
      assert!(
        held.load(Ordering::SeqCst),
        "open task dropped shutdown guard before application state (yield={yield_before_cancel})"
      );
    }

    // 2. `Downloads::read`: both pre-first-poll and suspended cancellation drop source before `_running`.
    for yield_before_cancel in [false, true] {
      let (running, ended) = mpsc::channel(0);
      let ended = Arc::new(Mutex::new(ended));
      let held = Arc::new(AtomicBool::new(false));
      let mut downloads =
        Downloads::<TokioRuntime>::new(permit(), running, NonZeroU32::new(65_536).unwrap());
      let exchange = sample_exchange();
      downloads.open.insert(
        exchange,
        Source::Pull(Guarded::new(Box::new(PendingSource {
          _guard: CheckGuard {
            ended: Arc::clone(&ended),
            held: Arc::clone(&held),
          },
        }))),
      );
      downloads.read(exchange, 0, NonZeroU32::new(1_024).unwrap());
      if yield_before_cancel {
        tokio::task::yield_now().await;
      }
      drop(downloads);
      assert!(has_ended(&ended).await);
      assert!(
        held.load(Ordering::SeqCst),
        "read task dropped shutdown guard before pull source (yield={yield_before_cancel})"
      );
    }
  }
}
