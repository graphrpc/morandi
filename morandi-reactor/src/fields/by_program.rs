//! Fields that a program answers a level at a time: each call that is late is a task, and all that
//! it answers comes in one step.

use core::{
  marker::PhantomData,
  panic::AssertUnwindSafe,
  task::{Context, Poll},
};
use std::{collections::HashMap, fmt, net::SocketAddr, panic::catch_unwind, sync::Arc, vec::Vec};

use agnostic_lite::RuntimeLite;
use bytes_1::Bytes;
use futures_channel::{mpsc, oneshot};
use futures_util::{FutureExt as _, StreamExt as _};
use graphql_http_proto::{App, Principal, RequestContext, SchemaClass, WriteLeaf};
use morandi_proto::{
  FieldRequest, Leaf, Owned, SourceField,
  coerce::{Build, Input, Literal, Refusal},
  json::{Error as JsonError, Json},
  session::{self, FieldCx, OpId, Resolution, Resolve, ResolveToken, SourceCx, SourceEnd},
};
use morandi_resolver::{
  Failure, Held, Resolver, Shared, Value,
  graphql::{
    Program,
    drive::{self, CallId, Datum, Opened, Opening, Rounds, Sent},
  },
};

use super::{Fields, Inbox, Sender, send};
use crate::{
  Uploads,
  conn::host::Done,
  running::Running,
  task::{Blocking, First, Guarded, Task, caught, hand_over, poll_once, quiet_drop},
};

/// The [`App`] of a program whose resolver is `R`.
pub(crate) struct Served<R>(PhantomData<fn() -> R>);

impl<R> App for Served<R>
where
  R: Resolver<Context: Send + Sync> + Send + Sync,
{
  type Value = Datum<Shared>;
  type Space = Space<R>;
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

/// Where the values of an operation live: the program's own space, whose leaves this writes.
pub(crate) struct Space<R: Resolver>(drive::Space<R, Shared>);

impl<R: Resolver> Build for Space<R> {
  type Value = Datum<Shared>;

  fn null(&mut self) -> Self::Value {
    self.0.null()
  }

  fn int(&mut self, value: i32) -> Self::Value {
    self.0.int(value)
  }

  fn float(&mut self, value: f64) -> Self::Value {
    self.0.float(value)
  }

  fn string(&mut self, value: &str) -> Self::Value {
    self.0.string(value)
  }

  fn boolean(&mut self, value: bool) -> Self::Value {
    self.0.boolean(value)
  }

  fn enum_value(&mut self, name: &str) -> Self::Value {
    self.0.enum_value(name)
  }

  fn list(&mut self, items: Vec<Self::Value>) -> Self::Value {
    self.0.list(items)
  }

  fn object(&mut self, fields: Vec<(&str, Self::Value)>) -> Self::Value {
    self.0.object(fields)
  }

  fn custom_scalar(&mut self, name: &str, input: &impl Input) -> Result<Self::Value, Refusal> {
    self.0.custom_scalar(name, input)
  }

  fn custom_scalar_literal(
    &mut self,
    name: &str,
    literal: &impl Literal,
  ) -> Result<Self::Value, Refusal> {
    self.0.custom_scalar_literal(name, literal)
  }
}

impl<R: Resolver> session::Space for Space<R> {
  fn is_null(&self, value: &Self::Value) -> bool {
    self.0.is_null(value)
  }

  fn as_bool(&self, value: &Self::Value) -> Option<bool> {
    self.0.as_bool(value)
  }

  fn as_str<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str> {
    self.0.as_str(value)
  }

  fn list_len(&self, value: &Self::Value) -> Option<usize> {
    self.0.list_len(value)
  }

  fn list_item(&mut self, value: &Self::Value, index: usize) -> Self::Value {
    self.0.list_item(value, index)
  }

  fn type_name<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str> {
    self.0.type_name(value)
  }

  fn coerce_leaf(&mut self, value: Self::Value, leaf: Leaf<'_>) -> Option<Self::Value> {
    self.0.coerce_leaf(value, leaf)
  }
}

impl<R: Resolver> WriteLeaf for Space<R> {
  fn write_leaf<W: fmt::Write>(
    &self,
    value: &Self::Value,
    json: &mut Json<W>,
  ) -> Result<(), JsonError> {
    drive::write_leaf(value, json)
  }
}

/// A program, and all that runs for the operations of one connection.
pub(crate) struct ByProgram<R: Resolver, T: RuntimeLite> {
  program: Program<R>,
  ops: HashMap<OpId, Op<R, T>>,
  /// The operations whose round is over since the last [`send`](Fields::send), in that order.
  over: Vec<OpId>,
  answers: Inbox<Told>,
  /// Runs what blocks.
  blocking: Blocking,
  /// Each task holds one, and each job that blocks.
  running: Running,
}

/// One operation.
struct Op<R: Resolver, T: RuntimeLite> {
  rounds: Rounds<R, Shared>,
  /// Its round is over, and nothing was gathered since. What was gathered can go out.
  is_over: bool,
  /// The calls that are out. One that blocks has no task, and runs to its end whoever waits.
  calls: HashMap<CallId, Option<Task<T>>>,
  source: Option<Source<T>>,
}

/// The source of a subscription, until it has ended.
struct Source<T: RuntimeLite> {
  /// Asks for one event.
  demand: mpsc::Sender<()>,
  _task: Task<T>,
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
  /// `blocking` runs what blocks, on a thread that may.
  pub(crate) fn new(program: Program<R>, blocking: Blocking, running: Running) -> Self {
    Self {
      program,
      ops: HashMap::new(),
      over: Vec::new(),
      answers: Inbox::new(),
      blocking,
      running,
    }
  }

  fn op(&mut self, id: OpId, asked: &RequestContext<Served<R>>) -> &mut Op<R, T> {
    let program = &self.program;
    self.ops.entry(id).or_insert_with(|| {
      let context = asked.principal().context.clone();
      Op {
        rounds: Rounds::new(program.clone(), context),
        is_over: false,
        calls: HashMap::new(),
        source: None,
      }
    })
  }

  /// Makes one call: where it is ready at its first poll nothing is spawned for it.
  fn call(&mut self, op: OpId, sent: Sent<Shared>) -> Option<Task<T>> {
    let Sent { id, future, blocks } = sent;
    let answering = self.answers.sender();
    let tell = move |done| {
      let what = What::Call(id, done);
      send(&answering, Told { op, what });
    };
    let mut future = Guarded::new(future);
    if blocks {
      hand_over(self.blocking, self.running.clone(), move || {
        // It is ready, since it blocks. A future that is not has no answer, as one that panicked.
        tell(match poll_once(&mut future) {
          First::Ready(done) => Some(done),
          First::Waits | First::Panicked => None,
        });
      });
      return None;
    }
    let done = match poll_once(&mut future) {
      First::Waits => {
        let task = async move { tell(caught(future).await) };
        return Some(Task::spawn(self.running.clone(), task));
      }
      First::Ready(done) => Some(done),
      First::Panicked => None,
    };
    let what = What::Call(id, done);
    self.answers.put(Told { op, what });
    None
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

/// Has `work` done where it may block. `None` where it panicked, or the runtime stops.
async fn done_there<V: Send + 'static>(
  blocking: Blocking,
  running: Running,
  work: impl FnOnce() -> V + Send + 'static,
) -> Option<V> {
  let (sender, receiver) = oneshot::channel();
  hand_over(blocking, running, move || {
    match catch_unwind(AssertUnwindSafe(work)) {
      // Nobody may wait for it any more. Then it is dropped here, guarded.
      Ok(value) => drop(sender.send(Guarded::new(value))),
      Err(payload) => quiet_drop(payload),
    }
  });
  receiver.await.ok()?.take()
}

/// Opens a source, and pulls one event of it for each demand, until it ends.
async fn pull(
  op: OpId,
  opening: Opening<Shared>,
  mut demands: mpsc::Receiver<()>,
  answering: Sender<Told>,
  blocking: Blocking,
  running: Running,
) {
  let tell = |what| send(&answering, Told { op, what });
  let unknown = || Failure::new("internal error");
  let Opening { future, blocks } = opening;
  let call = Guarded::new(future);
  let opened: Option<Opened<Shared>> = if blocks {
    let work = move || caught(call).now_or_never().flatten();
    done_there(blocking, running.clone(), work).await.flatten()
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
      let Some((left, event)) = done_there(blocking, running.clone(), work).await else {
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

type Cx<'c, R> = FieldCx<'c, Bytes, Space<R>, RequestContext<Served<R>>>;
type SourceContext<'c, R> = SourceCx<'c, Bytes, Space<R>, RequestContext<Served<R>>>;

impl<R, T> Resolve<'static, Bytes, Space<R>, RequestContext<Served<R>>, Owned<Bytes>>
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
    let (answering, blocking) = (self.answers.sender(), self.blocking);
    let running = self.running.clone();
    let id = cx.op();
    let op = self.op(id, cx.context());
    let answer = op.rounds.source(cx, field);
    if let Some(opening) = op.rounds.opening() {
      // One demand is out at a time, and a channel holds one for each of its senders.
      let (demand, demands) = mpsc::channel(0);
      let task = Task::spawn(
        running.clone(),
        pull(id, opening, demands, answering, blocking, running),
      );
      op.source = Some(Source {
        demand,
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
  fn begin(&mut self, cx: &RequestContext<Served<R>>, _: &Uploads) -> (Space<R>, Datum<Shared>) {
    let context = cx.principal().context.clone();
    (Space(drive::Space::of(&self.program, context)), Datum::Root)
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
