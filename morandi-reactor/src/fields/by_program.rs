//! Fields that a program answers a level at a time: each call that is late is a task, and all that
//! it answers comes in one step.

use core::{
  marker::PhantomData,
  mem,
  num::NonZeroU32,
  panic::AssertUnwindSafe,
  task::{Context, Poll},
};
use std::{
  collections::HashMap,
  net::SocketAddr,
  panic::catch_unwind,
  sync::{Arc, Mutex, MutexGuard, PoisonError},
  vec::Vec,
};

use agnostic_lite::RuntimeLite;
use bytes_1::Bytes;
use futures_channel::{mpsc, oneshot};
use futures_util::{FutureExt as _, StreamExt as _};
use graphql_http_proto::{App, Principal, RequestContext, SchemaClass};
use morandi_proto::{
  FieldRequest, Owned, SourceField,
  session::{FieldCx, OpId, Resolution, Resolve, ResolveToken, SourceCx, SourceEnd},
};
use morandi_resolver::{
  Failure, Held, Resolver, Shared, Value, Written,
  graphql::{
    Program,
    drive::{self, CallId, Datum, Opened, Opening, Rounds, Sent, Space},
  },
};

use super::{
  Fields, Inbox, Sender,
  jobs::{Jobs, Ticket},
  send,
};
use crate::{
  Uploads,
  admission::Permit,
  conn::host::Done,
  resolver::Extras,
  running::Running,
  task::{Blocking, First, Guarded, Task, caught, poll_once, quiet_drop},
};

/// The [`App`] of a program whose resolver is `R`.
pub(crate) struct Served<R>(PhantomData<fn() -> R>);

impl<R> App for Served<R>
where
  R: Resolver<Context: Send + Sync> + Send + Sync,
{
  type Value = Datum<Shared>;
  type Space = Space<R, Shared>;
  type Principal = Caller<R::Context>;
  type Peer = SocketAddr;
}

/// Who sent a request, as the program's resolvers are to be told.
pub(crate) struct Caller<C: 'static> {
  pub(crate) context: Held<C, Shared>,
  pub(crate) class: SchemaClass,
  pub(crate) share: Arc<[u8]>,
}

impl<C> Clone for Caller<C> {
  fn clone(&self) -> Self {
    Self {
      context: self.context.clone(),
      class: self.class,
      share: Arc::clone(&self.share),
    }
  }
}

impl<C> Principal for Caller<C> {
  fn class(&self) -> SchemaClass {
    self.class
  }

  fn share_key(&self) -> &[u8] {
    &self.share
  }
}

/// A program, and all that runs for the operations of one connection.
pub(crate) struct ByProgram<R: Resolver, T: RuntimeLite> {
  program: Program<R>,
  ops: HashMap<OpId, Op<R, T>>,
  /// The operations whose round is over since the last [`send`](Fields::send), in that order.
  over: Vec<OpId>,
  answers: Inbox<Told>,
  /// The calls that block.
  calls: Jobs,
  /// The sources that do.
  sources: Jobs,
  /// Each task holds one, and each job that blocks.
  running: Running,
}

/// One operation.
struct Op<R: Resolver, T: RuntimeLite> {
  rounds: Rounds<R, Shared>,
  /// Its round is over, and nothing was gathered since. What was gathered can go out.
  is_over: bool,
  /// The calls that are out.
  calls: HashMap<CallId, Out<T>>,
  source: Option<Source<T>>,
}

/// What runs for a call.
enum Out<T: RuntimeLite> {
  /// Nothing: it was ready at once.
  Ready,
  /// It ends with this.
  Late { _task: Task<T> },
  /// A job that blocks. It does not begin once this is dropped, and runs to its end if it has.
  Blocks { _ticket: Ticket },
}

/// Tells what a call has answered. One that is dropped without that, as with a runtime that stops, has no
/// answer, like one that panicked.
struct Tells {
  op: OpId,
  call: Option<CallId>,
  answering: Sender<Told>,
}

impl Tells {
  fn tell(&mut self, done: Option<drive::Done<Shared>>) {
    if let Some(call) = self.call.take() {
      let (op, what) = (self.op, What::Call(call, done));
      send(&self.answering, Told { op, what });
    }
  }
}

impl Drop for Tells {
  fn drop(&mut self) {
    self.tell(None);
  }
}

/// How many jobs that block have a thread at once, for one connection.
#[derive(Clone, Copy)]
pub(crate) struct AtMost {
  pub(crate) calls: NonZeroU32,
  pub(crate) sources: NonZeroU32,
}

/// The source of a subscription, until it has ended.
struct Source<T: RuntimeLite> {
  /// Asks for one event.
  demand: mpsc::Sender<()>,
  _seat: Seated,
  _task: Task<T>,
}

/// Where the ticket of a source's job lies. The task that waits for the job is dropped a while behind
/// the source, when the runtime comes to it, and until then a thread could begin a job that nobody
/// wants any more. So the ticket goes with the source itself.
enum Seat {
  Open(Option<Ticket>),
  Ended,
}

/// The seat, for the task. A clone is the same one.
#[derive(Clone)]
struct ForJobs(Arc<Mutex<Seat>>);

impl ForJobs {
  /// Takes `ticket` in the place of the one before, or drops it if the source has ended meanwhile.
  fn put(&self, ticket: Ticket) {
    let old = match &mut *self.look() {
      Seat::Open(held) => held.replace(ticket),
      Seat::Ended => Some(ticket),
    };
    // Outside of the lock, since a job of the application's goes with it.
    drop(old);
  }

  /// Whether the source has.
  fn has_ended(&self) -> bool {
    matches!(*self.look(), Seat::Ended)
  }

  /// Nothing under the lock can panic half-way.
  fn look(&self) -> MutexGuard<'_, Seat> {
    self.0.lock().unwrap_or_else(PoisonError::into_inner)
  }
}

/// The seat, for the source. It ends with this.
///
/// While a job waits, its seat holds its ticket, that the line, and that the job, which has the seat too.
/// This opens the circle: without the ticket the job is out of the line.
struct Seated(ForJobs);

impl Seated {
  fn new() -> Self {
    Self(ForJobs(Arc::new(Mutex::new(Seat::Open(None)))))
  }
}

impl Drop for Seated {
  fn drop(&mut self) {
    let last = mem::replace(&mut *self.0.look(), Seat::Ended);
    drop(last);
  }
}

/// What came of something that ran for an operation.
struct Told {
  op: OpId,
  what: What,
}

enum What {
  /// A call has answered. `None` where it panicked.
  Call(CallId, Option<drive::Done<Shared>>),
  Opened(Result<(), Failure>),
  /// The source has given an event, or an error, or its end. The last two are its last.
  Event(Option<Result<Value<Shared>, Failure>>),
}

impl<R, T> ByProgram<R, T>
where
  R: Resolver<Context: Send + Sync> + Send + Sync,
  T: RuntimeLite,
{
  /// `blocking` runs what blocks, on a thread that may, `at_most` so many at once. Each such job holds
  /// `place`.
  pub(crate) fn new(
    program: Program<R>,
    blocking: Blocking,
    at_most: AtMost,
    place: Arc<Permit>,
    running: Running,
  ) -> Self {
    Self {
      program,
      ops: HashMap::new(),
      over: Vec::new(),
      answers: Inbox::new(),
      calls: Jobs::new(blocking, at_most.calls, Arc::clone(&place), running.clone()),
      sources: Jobs::new(blocking, at_most.sources, place, running.clone()),
      running,
    }
  }

  fn op(&mut self, id: OpId, asked: &RequestContext<Served<R>>) -> &mut Op<R, T> {
    let program = &self.program;
    self.ops.entry(id).or_insert_with(|| {
      let context = asked.principal().context.clone();
      Op {
        rounds: Rounds::new(
          program.clone(),
          context,
          Some(Arc::new(Extras(asked.late_headers()))),
        ),
        is_over: false,
        calls: HashMap::new(),
        source: None,
      }
    })
  }

  /// Makes one call: where it is ready at its first poll nothing is spawned for it.
  fn call(&mut self, op: OpId, sent: Sent<Shared>) -> Out<T> {
    let Sent { id, future, blocks } = sent;
    let mut tells = Tells {
      op,
      call: Some(id),
      answering: self.answers.sender(),
    };
    let mut future = Guarded::new(future);
    if blocks {
      let _ticket = self.calls.hand_over(move || {
        // It is ready, since it blocks. A future that is not has no answer, as one that panicked.
        tells.tell(match poll_once(&mut future) {
          First::Ready(done) => Some(done),
          First::Waits | First::Panicked => None,
        });
      });
      return Out::Blocks { _ticket };
    }
    let done = match poll_once(&mut future) {
      First::Waits => {
        let task = async move { tells.tell(caught(future).await) };
        let _task = Task::spawn(self.running.clone(), task);
        return Out::Late { _task };
      }
      First::Ready(done) => Some(done),
      First::Panicked => None,
    };
    tells.call = None;
    let what = What::Call(id, done);
    self.answers.put(Told { op, what });
    Out::Ready
  }

  /// The answer that `what` is for the machine, or `None` where nobody waits for it.
  fn answer(&mut self, op: OpId, what: What) -> Option<Done<Served<R>>> {
    let of = self.ops.get_mut(&op)?;
    Some(match what {
      What::Call(call, done) => {
        of.calls.remove(&call)?;
        Done::Answers(of.rounds.answered(call, done).collect())
      }
      What::Opened(Ok(())) => {
        of.source.as_ref()?;
        let answer = Ok(());
        Done::SourceOpened { op, answer }
      }
      What::Opened(Err(failure)) => {
        of.source.take()?;
        let answer = Err(of.rounds.error_of(&failure));
        Done::SourceOpened { op, answer }
      }
      What::Event(Some(Ok(event))) => {
        of.source.as_ref()?;
        let value = Datum::Event(event);
        Done::SourceEvent { op, value }
      }
      What::Event(Some(Err(failure))) => {
        of.source.take()?;
        let end = SourceEnd::Error(of.rounds.source_failed(&failure));
        Done::SourceEnded { op, end }
      }
      What::Event(None) => {
        of.source.take()?;
        let end = SourceEnd::Complete;
        Done::SourceEnded { op, end }
      }
    })
  }
}

/// What an operation holds is the application's, whose destructors may panic. Those of two operations
/// do not meet.
impl<R: Resolver, T: RuntimeLite> Drop for ByProgram<R, T> {
  fn drop(&mut self) {
    for (_, op) in self.ops.drain() {
      quiet_drop(op);
    }
  }
}

/// Has `work` done where it may block, with its ticket in `seat`. `None` where it panicked, or its source
/// has ended, or the runtime stops.
async fn done_there<V: Send + 'static>(
  jobs: &Jobs,
  seat: &ForJobs,
  work: impl FnOnce() -> V + Send + 'static,
) -> Option<V> {
  let (sender, receiver) = oneshot::channel();
  let asks = seat.clone();
  seat.put(jobs.hand_over(move || {
    // The source can end before its ticket is in the seat, and a thread can be here by then.
    if asks.has_ended() {
      return;
    }
    match catch_unwind(AssertUnwindSafe(work)) {
      // Nobody may wait for it any more. Then it is dropped here, guarded.
      Ok(value) => drop(sender.send(Guarded::new(value))),
      Err(payload) => quiet_drop(payload),
    }
  }));
  receiver.await.ok()?.take()
}

/// Opens a source, and pulls one event of it for each demand, until it ends.
async fn pull(
  op: OpId,
  opening: Opening<Shared>,
  mut demands: mpsc::Receiver<()>,
  answering: Sender<Told>,
  jobs: Jobs,
  seat: ForJobs,
) {
  let tell = |what| send(&answering, Told { op, what });
  let unknown = || Failure::new("internal error");
  let Opening { future, blocks } = opening;
  let call = Guarded::new(future);
  let opened: Option<Opened<Shared>> = if blocks {
    let work = move || caught(call).now_or_never().flatten();
    done_there(&jobs, &seat, work).await.flatten()
  } else {
    caught(call).await
  };
  let mut events = match opened.unwrap_or_else(|| Err(unknown())) {
    Ok(events) => Guarded::new(events),
    Err(failure) => return tell(What::Opened(Err(failure))),
  };
  tell(What::Opened(Ok(())));
  while demands.next().await.is_some() {
    let event = if blocks {
      let work = move || {
        let event = match events.as_mut() {
          Some(events) => AssertUnwindSafe(events.next())
            .catch_unwind()
            .now_or_never(),
          None => None,
        };
        (events, event)
      };
      let Some((left, event)) = done_there(&jobs, &seat, work).await else {
        return tell(What::Event(Some(Err(unknown()))));
      };
      events = left;
      event.unwrap_or_else(|| Ok(Some(Err(unknown()))))
    } else {
      let Some(events) = events.as_mut() else {
        return;
      };
      AssertUnwindSafe(events.next()).catch_unwind().await
    };
    let event = event.unwrap_or_else(|payload| {
      quiet_drop(payload);
      Some(Err(unknown()))
    });
    let goes_on = matches!(event, Some(Ok(_)));
    if !goes_on {
      // The source is gone before anybody hears that it is over.
      drop(events);
      return tell(What::Event(event));
    }
    tell(What::Event(event));
  }
}

type Cx<'c, R> = FieldCx<'c, Bytes, Space<R, Shared>, RequestContext<Served<R>>>;
type SourceContext<'c, R> = SourceCx<'c, Bytes, Space<R, Shared>, RequestContext<Served<R>>>;

impl<R, T> Resolve<'static, Bytes, Space<R, Shared>, RequestContext<Served<R>>, Owned<Bytes>>
  for ByProgram<R, T>
where
  R: Resolver<Context: Send + Sync> + Send + Sync,
  T: RuntimeLite,
{
  fn field(
    &mut self,
    cx: &mut Cx<'_, R>,
    field: &FieldRequest<'_, 'static, Bytes, Datum<Shared>, Owned<Bytes>>,
  ) -> Resolution<Datum<Shared>> {
    let op = self.op(cx.op(), cx.context());
    let answer = op.rounds.field(cx, field);
    if answer.is_pending() {
      // Another field stands with those of the round that was over. The session says again when this
      // one is.
      op.is_over = false;
    }
    answer
  }

  fn source(
    &mut self,
    cx: &mut SourceContext<'_, R>,
    field: &SourceField<'_, 'static, Bytes, Datum<Shared>, Owned<Bytes>>,
  ) -> Resolution<(), Datum<Shared>> {
    let (answering, jobs) = (self.answers.sender(), self.sources.clone());
    let running = self.running.clone();
    let id = cx.op();
    let op = self.op(id, cx.context());
    let answer = op.rounds.source(cx, field);
    if let Some(opening) = op.rounds.opening() {
      // One demand is out at a time, and a channel holds one for each of its senders.
      let (demand, demands) = mpsc::channel(0);
      let seat = Seated::new();
      let pulls = pull(id, opening, demands, answering, jobs, seat.0.clone());
      let task = Task::spawn(running, pulls);
      op.source = Some(Source {
        demand,
        _seat: seat,
        _task: task,
      });
    }
    answer
  }
}

impl<R, T> Fields<Served<R>> for ByProgram<R, T>
where
  R: Resolver<Context: Send + Sync> + Send + Sync,
  T: RuntimeLite,
{
  fn begin(
    &mut self,
    cx: &RequestContext<Served<R>>,
    uploads: &Uploads,
  ) -> (Space<R, Shared>, Datum<Shared>) {
    let context = cx.principal().context.clone();
    let mut space = Space::of(&self.program, context);
    if !uploads.is_empty() {
      let uploads = uploads.clone();
      space = space.with_files(Box::new(move |number| {
        uploads.get(number).map(Written::own)
      }));
    }
    (space, Datum::Root)
  }

  fn abandon(&mut self, token: ResolveToken) {
    if let Some(op) = self.ops.get_mut(&token.op()) {
      op.rounds.abandon(token);
      for call in op.rounds.unwanted() {
        op.calls.remove(&call);
      }
    }
  }

  fn demand(&mut self, op: OpId) {
    let Some(op) = self.ops.get_mut(&op) else {
      return;
    };
    op.rounds.end_event();
    if let Some(source) = &mut op.source {
      // A task that is gone has sent the end of its source.
      let _ = source.demand.try_send(());
    }
  }

  fn round_over(&mut self, op: OpId) {
    if let Some(of) = self.ops.get_mut(&op)
      && !core::mem::replace(&mut of.is_over, true)
    {
      self.over.push(op);
    }
  }

  fn ended(&mut self, op: OpId) {
    if let Some(op) = self.ops.remove(&op) {
      quiet_drop(op);
    }
  }

  fn send(&mut self) -> bool {
    for id in core::mem::take(&mut self.over) {
      let mut sent = Vec::new();
      if let Some(op) = self.ops.get_mut(&id)
        && core::mem::take(&mut op.is_over)
      {
        op.rounds.send(|call| sent.push(call));
      }
      for call in sent {
        let of = call.id;
        let task = self.call(id, call);
        if let Some(op) = self.ops.get_mut(&id) {
          op.calls.insert(of, task);
        }
      }
    }
    self.answers.has_ready()
  }

  fn poll_done(&mut self, cx: &mut Context<'_>) -> Poll<Done<Served<R>>> {
    while let Poll::Ready(mut told) = self.answers.poll_next(cx) {
      if let Some(Told { op, what }) = told.take()
        && let Some(done) = self.answer(op, what)
      {
        return Poll::Ready(done);
      }
    }
    Poll::Pending
  }
}

#[cfg(test)]
mod tests;
