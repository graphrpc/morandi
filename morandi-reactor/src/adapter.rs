//! The application, as the loop of one connection needs it.

use core::{
  num::NonZeroU32,
  panic::AssertUnwindSafe,
  task::{Context, Poll, ready},
};
use std::{net::SocketAddr, panic::catch_unwind, sync::Arc, vec::Vec};

use agnostic_lite::RuntimeLite;
use bytes_1::Bytes;
use futures_channel::mpsc;
use futures_util::StreamExt as _;
use graphql_http_proto::{
  Action, App, AuthInput, Event, ExchangeId, Handler, Principal, RequestContext, Splice, Ticket,
  UploadError,
};
use morandi_proto::{
  FieldRequest, Owned, SourceField,
  session::{FieldCx, Resolution, Resolve, SourceCx},
};

use crate::{
  AuthRequest, ConnectionId, ServerApp, ServerEvent,
  admission::Permit,
  conn::host::{Done, Host, SpliceError},
  download::{DownloadRequest, Downloads, Told},
  fields::{Fields, Inbox, send},
  handler::Front,
  memory::Pool,
  revoke::Revocation,
  running::Running,
  spool::{self, Spool, Spools},
  task::{First, Guarded, Task, blocking, caught, poll_once, quiet_drop},
  uploads::{Head, Live, Report},
};

/// One connection to the application, and everything that runs for it.
///
/// Whatever answers late is a task, and its answer comes in on a channel. The guard of each task is
/// kept, so that the task ends when the machine has no more use for it, and an answer whose guard is
/// gone is not told.
pub(crate) struct Adapter<A: App, H, F, R: RuntimeLite> {
  handler: Arc<H>,
  /// Who answers the fields.
  fields: F,
  /// `None` for a connection over a limit, whose machine asks nobody and whose events are nobody's.
  connection: Option<ConnectionId>,
  peer: SocketAddr,
  revocations: mpsc::UnboundedReceiver<Revocation>,
  /// What was answered here, or by the tasks of this.
  answers: Inbox<Done<A>>,
  /// The questions that are out.
  asked: Vec<Asked<R>>,
  /// The uploads that the machine may still speak of.
  uploads: Live,
  /// The files that nobody has asked for yet.
  spools: Spools,
  downloads: Downloads<R>,
  /// Each task holds one.
  running: Running,
}

/// What a connection needs for the files of its requests.
pub(crate) struct ForFiles {
  /// Where uploads are stored. `None` where no request may have one.
  pub(crate) spool: Option<Arc<Spool>>,
  /// The connection's place under the limits, which each stored file holds.
  pub(crate) place: Arc<Permit>,
  /// Where the buffers for files are counted.
  pub(crate) memory: Arc<Pool>,
  /// The server's shutdown guard, held by detached blocking file reads until they release their
  /// file and buffer.
  pub(crate) running: Running,
  /// How many octets the reader of an upload asks for at once.
  pub(crate) credit: NonZeroU32,
  /// How many octets of a file that is served are read at once.
  pub(crate) copy_buffer: NonZeroU32,
}

/// One question that is out.
struct Asked<R: RuntimeLite> {
  ticket: Ticket,
  /// `None` where the answer is on its way.
  _task: Option<Task<R>>,
}

impl<A, H, F, R> Adapter<A, H, F, R>
where
  A: ServerApp,
  H: Front<A>,
  F: Fields<A>,
  R: RuntimeLite,
{
  /// The half of `connection`, which can be revoked by `revocations`. `fields` answers its fields.
  pub(crate) fn new(
    handler: Arc<H>,
    fields: F,
    connection: Option<ConnectionId>,
    peer: SocketAddr,
    revocations: mpsc::UnboundedReceiver<Revocation>,
    files: ForFiles,
  ) -> Self {
    let ForFiles {
      spool,
      place,
      memory,
      running,
      credit,
      copy_buffer,
    } = files;
    Self {
      handler,
      fields,
      connection,
      peer,
      revocations,
      answers: Inbox::new(),
      asked: Vec::new(),
      uploads: Live::new(credit, blocking::<R>),
      running: running.clone(),
      downloads: Downloads::new(Arc::clone(&place), memory, running.clone(), copy_buffer),
      spools: Spools::new(
        spool,
        place,
        running,
        connection.map_or(0, ConnectionId::number),
      ),
    }
  }

  /// Has what waits for the disk done, unless a job is at it. It answers for each part.
  fn write_spools(&self) {
    if let Some(queue) = self.spools.job() {
      let answering = self.answers.sender();
      R::spawn_blocking_detach(move || {
        spool::work(&queue, |part, outcome| {
          let done = match outcome {
            Ok(octets) => Done::SpoolWritten { part, octets },
            Err(error) => Done::SpoolFailed { part, error },
          };
          send(&answering, done);
        });
      });
    }
  }

  /// Answers the machine from here.
  fn answer(&mut self, done: Done<A>) {
    self.answers.put(done);
  }

  /// Asks the application who sent the request of `ticket`. An answer that is there at once is taken
  /// in this very pass, so a request that came whole is read before it would have to be kept. Any
  /// other comes from a task, with the ticket of its question.
  fn ask(&mut self, ticket: Ticket, input: AuthInput) {
    let Some(connection) = self.connection else {
      return;
    };
    let request = AuthRequest {
      connection,
      ticket,
      peer: self.peer,
      input,
    };
    let done = move |answer| match answer {
      Some(answer) => Done::Authenticated { ticket, answer },
      // Nobody has said that this client may not be here, so it is not told so.
      None => Done::Broken { ticket },
    };
    let handler = &self.handler;
    let task = match catch_unwind(AssertUnwindSafe(|| handler.authenticate(request))) {
      Ok(future) => {
        let mut future = Guarded::new(future);
        match poll_once(&mut future) {
          First::Waits => {
            let answering = self.answers.sender();
            Some(Task::spawn(self.running.clone(), async move {
              send(&answering, done(caught(future).await));
            }))
          }
          First::Ready(answer) => {
            self.answer(done(Some(answer)));
            None
          }
          First::Panicked => {
            self.answer(done(None));
            None
          }
        }
      }
      Err(payload) => {
        quiet_drop(payload);
        self.answer(done(None));
        None
      }
    };
    self.asked.push(Asked {
      ticket,
      _task: task,
    });
  }

  /// Has the application open what `exchange` asks for. The request is the action's own.
  fn open_download(&mut self, exchange: ExchangeId, request: DownloadRequest<A>) {
    let connection = self.connection;
    let handler = Guarded::new(Arc::clone(&self.handler));
    let mut request = Guarded::new(request);
    self.downloads.open(exchange, move || {
      let future = if let (Some(connection), Some(handler)) = (connection, handler.as_ref())
        && let Some(request) = request.take()
      {
        match catch_unwind(AssertUnwindSafe(|| {
          handler.open_download(connection, request)
        })) {
          Ok(future) => Some(Guarded::new(future)),
          Err(payload) => {
            quiet_drop(payload);
            None
          }
        }
      } else {
        None
      };
      // Release the handler clone inside its guard before awaiting so cancellation never drops a
      // final handler reference unguarded.
      drop(handler);
      future
    });
  }

  /// Ends the question of `ticket`, if it is still out, and answers whether it was.
  fn end_question(&mut self, ticket: Ticket) -> bool {
    let index = self.asked.iter().position(|asked| asked.ticket == ticket);
    index.map(|index| self.asked.swap_remove(index)).is_some()
  }

  /// The next principal that was withdrawn. A question of its ticket is spent with it: the task
  /// ends, and an answer that is on its way already is not told.
  fn poll_revoked(&mut self, cx: &mut Context<'_>) -> Poll<Done<A>> {
    let Poll::Ready(Some(revocation)) = self.revocations.poll_next_unpin(cx) else {
      return Poll::Pending;
    };
    let Revocation { ticket, reason } = revocation;
    self.end_question(ticket);
    Poll::Ready(Done::Revoked { ticket, reason })
  }

  /// Whether the machine still waits for `done`. What was answered has no guard from here on.
  fn is_wanted(&mut self, done: &Done<A>) -> bool {
    match done {
      Done::Authenticated { ticket, .. } | Done::Broken { ticket } => self.end_question(*ticket),
      Done::SpoolWritten { part, .. } | Done::SpoolFailed { part, .. } => self.spools.has(*part),
      Done::Revoked { .. }
      | Done::DownloadOpened { .. }
      | Done::Pulled { .. }
      | Done::UploadDemand { .. }
      | Done::UploadReleased { .. } => true,
      // Whoever answers the fields judges these.
      Done::Answers(_)
      | Done::Resolved { .. }
      | Done::SourceOpened { .. }
      | Done::SourceEvent { .. }
      | Done::SourceEnded { .. } => false,
    }
  }
}

type Cx<'c, A> = FieldCx<'c, Bytes, <A as App>::Space, RequestContext<A>>;
type SourceContext<'c, A> = SourceCx<'c, Bytes, <A as App>::Space, RequestContext<A>>;

impl<A, H, F, R> Resolve<'static, Bytes, A::Space, RequestContext<A>, Owned<Bytes>>
  for Adapter<A, H, F, R>
where
  A: ServerApp,
  H: Front<A>,
  F: Fields<A>,
  R: RuntimeLite,
{
  fn field(
    &mut self,
    cx: &mut Cx<'_, A>,
    field: &FieldRequest<'_, 'static, Bytes, A::Value, Owned<Bytes>>,
  ) -> Resolution<A::Value> {
    self.fields.field(cx, field)
  }

  fn source(
    &mut self,
    cx: &mut SourceContext<'_, A>,
    field: &SourceField<'_, 'static, Bytes, A::Value, Owned<Bytes>>,
  ) -> Resolution<(), A::Value> {
    self.fields.source(cx, field)
  }
}

impl<A, H, F, R> Handler<A> for Adapter<A, H, F, R>
where
  A: ServerApp,
  H: Front<A>,
  F: Fields<A>,
  R: RuntimeLite,
{
  fn begin(&mut self, cx: &RequestContext<A>) -> (A::Space, A::Value) {
    let uploads = self.uploads.begin(cx.uploads());
    self.fields.begin(cx, &uploads)
  }
}

impl<A, H, F, R> Host<A> for Adapter<A, H, F, R>
where
  A: ServerApp,
  H: Front<A>,
  F: Fields<A>,
  R: RuntimeLite,
{
  fn act(&mut self, action: Action<A>) {
    match action {
      Action::Authenticate { ticket, input } => self.ask(ticket, input),
      Action::Abandon { token } => self.fields.abandon(token),
      Action::SourceDemand { op } => self.fields.demand(op),
      Action::RoundOver { op } => self.fields.round_over(op),
      Action::OpEnded { op, .. } => self.fields.ended(op),
      Action::UploadStart {
        upload,
        filename,
        content_type,
      } => {
        let head = Head {
          filename,
          content_type,
        };
        self.uploads.start(upload, head);
      }
      Action::UploadData { upload, data } => self.uploads.data(upload, data),
      Action::UploadEnd { upload, result } => self.uploads.end(upload, result),
      Action::UploadReplay {
        upload,
        offset,
        len,
      } => {
        match self.spools.file(upload.part()) {
          Some(file) => self.uploads.replay(upload, file, offset, len),
          // The machine replays what was written, so there is one. A reader is not left to wait.
          None => self.uploads.end(upload, Err(UploadError::Spool)),
        }
      }
      Action::SpoolOpen { part, principal } => {
        self.spools.open(part, Principal::share_key(&principal))
      }
      Action::SpoolWrite { part, offset, data } => match self.spools.write(part, offset, data) {
        Ok(()) => self.write_spools(),
        Err(error) => self.answer(Done::SpoolFailed { part, error }),
      },
      Action::SpoolDiscard { part } => {
        self.uploads.discard(part);
        self.spools.discard(part);
        self.write_spools();
      }
      Action::OpenDownload {
        exchange,
        target,
        method,
        principal,
        head,
      } => {
        let request = DownloadRequest {
          target,
          method,
          principal,
          head,
        };
        self.open_download(exchange, request);
      }
      Action::ReadDownload {
        exchange,
        offset,
        max,
      } => self.downloads.read(exchange, offset, max),
      Action::CloseDownload { exchange } => self.downloads.close(exchange),
      // The end of what is spooled, whose last write says the same.
      _ => {}
    }
  }

  fn event(&mut self, event: Event) {
    if let Some(connection) = self.connection {
      let event = &event;
      self
        .handler
        .event(ServerEvent::Connection { connection, event });
    }
  }

  fn send(&mut self) -> bool {
    self.fields.send() || self.answers.has_ready()
  }

  fn poll_done(&mut self, cx: &mut Context<'_>) -> Poll<Done<A>> {
    if let Poll::Ready(revoked) = self.poll_revoked(cx) {
      return Poll::Ready(revoked);
    }
    while let Poll::Ready(mut done) = self.answers.poll_next(cx) {
      let is_of_a_question = matches!(
        done.as_ref(),
        Some(Done::Authenticated { .. } | Done::Broken { .. })
      );
      // The application can withdraw a principal and then answer with it, both behind the look
      // above. The revocation went first, so it can be seen by now. It can name another ticket, so
      // the answer is not lost: it goes behind the others, and is judged when it comes again.
      if is_of_a_question && let Poll::Ready(revoked) = self.poll_revoked(cx) {
        self.answers.put_back(done);
        return Poll::Ready(revoked);
      }
      if done.as_ref().is_some_and(|done| self.is_wanted(done))
        && let Some(done) = done.take()
      {
        return Poll::Ready(done);
      }
    }
    if let Poll::Ready(done) = self.fields.poll_done(cx) {
      return Poll::Ready(done);
    }
    if let Poll::Ready(report) = self.uploads.poll_report(cx) {
      return Poll::Ready(match report {
        Report::Demand { upload, credit } => Done::UploadDemand { upload, credit },
        Report::Released { upload } => Done::UploadReleased { upload },
      });
    }
    let told = ready!(self.downloads.poll_answer(cx));
    Poll::Ready(match told {
      Told::Opened { exchange, answer } => Done::DownloadOpened { exchange, answer },
      Told::Pulled { exchange, answer } => Done::Pulled { exchange, answer },
    })
  }

  fn poll_splice(
    &mut self,
    cx: &mut Context<'_>,
    splice: Splice,
  ) -> Poll<Result<&[u8], SpliceError>> {
    self.downloads.poll_splice(cx, splice)
  }
}
