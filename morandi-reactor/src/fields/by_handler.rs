//! Fields that a handler answers one at a time: each one that is late is a task.

use core::{
  panic::AssertUnwindSafe,
  task::{Context, Poll},
};
use std::{collections::HashMap, panic::catch_unwind, sync::Arc};

use agnostic_lite::RuntimeLite;
use bytes_1::Bytes;
use futures_channel::mpsc;
use futures_util::{FutureExt as _, StreamExt as _};
use graphql_http_proto::{App, RequestContext};
use morandi_proto::{
  FieldRequest, Owned, SourceField,
  session::{FieldCx, FieldError, OpId, Resolution, Resolve, ResolveToken, SourceCx, SourceEnd},
};

use super::{Fields, Receiver, Sender, send};
use crate::{
  Answer, AsyncHandler, ServerApp, SourceAnswer, SourceStream, Uploads,
  conn::host::Done,
  running::Running,
  task::{Guarded, Task, caught, quiet_drop},
};

/// An [`AsyncHandler`], and the tasks that run for its answers. The guard of each is here, so that
/// it ends when the machine has no more use for it.
pub(crate) struct ByHandler<A: App, H, R: RuntimeLite> {
  handler: Arc<H>,
  /// The tasks of each operation that has any.
  ops: HashMap<OpId, Tasks<R>>,
  answers: Receiver<Done<A>>,
  answering: Sender<Done<A>>,
  /// Each task holds one.
  running: Running,
}

impl<A: App, H, R: RuntimeLite> ByHandler<A, H, R> {
  pub(crate) fn new(handler: Arc<H>, running: Running) -> Self {
    let (answering, answers) = mpsc::unbounded();
    Self {
      handler,
      ops: HashMap::new(),
      answers,
      answering,
      running,
    }
  }

  fn keep_source(&mut self, op: OpId, demand: mpsc::Sender<()>, task: Task<R>) {
    self.ops.entry(op).or_default().source = Some(Source {
      demand,
      _task: task,
    });
  }

  /// Whether the machine still waits for `done`. What was answered has no guard from here on.
  fn is_wanted(&mut self, done: &Done<A>) -> bool {
    match done {
      Done::Resolved { token, .. } => {
        let tasks = self.ops.get_mut(&token.op());
        tasks.is_some_and(|tasks| tasks.fields.remove(token).is_some())
      }
      Done::SourceOpened { op, answer: Ok(()) } | Done::SourceEvent { op, .. } => {
        self.ops.get(op).is_some_and(|tasks| tasks.source.is_some())
      }
      Done::SourceOpened { op, answer: Err(_) } | Done::SourceEnded { op, .. } => {
        let tasks = self.ops.get_mut(op);
        tasks.is_some_and(|tasks| tasks.source.take().is_some())
      }
      // It sends no other.
      _ => false,
    }
  }
}

/// The tasks of one operation.
struct Tasks<R: RuntimeLite> {
  fields: HashMap<ResolveToken, Task<R>>,
  source: Option<Source<R>>,
}

/// The source of a subscription, until it has ended.
struct Source<R: RuntimeLite> {
  /// Asks for one item.
  demand: mpsc::Sender<()>,
  _task: Task<R>,
}

impl<R: RuntimeLite> Default for Tasks<R> {
  fn default() -> Self {
    Self {
      fields: HashMap::new(),
      source: None,
    }
  }
}

/// What a panic of a resolver or of a source is to the client. Its text is for the process's own
/// log.
fn internal<V>() -> FieldError<V> {
  FieldError::new("internal error")
}

/// Pulls one item of `events` for each demand, until they end.
async fn pull<A: App>(
  op: OpId,
  mut events: Guarded<SourceStream<A::Value>>,
  mut demands: mpsc::Receiver<()>,
  answering: Sender<Done<A>>,
) {
  while demands.next().await.is_some() {
    let item = {
      let Some(stream) = events.as_mut() else {
        return;
      };
      AssertUnwindSafe(stream.next()).catch_unwind().await
    };
    let end = match item {
      Ok(Some(Ok(value))) => {
        send(&answering, Done::SourceEvent { op, value });
        continue;
      }
      Ok(Some(Err(error))) => SourceEnd::Error(error),
      Ok(None) => SourceEnd::Complete,
      Err(payload) => {
        quiet_drop(payload);
        SourceEnd::Error(internal())
      }
    };
    let dropped = match events.take() {
      Some(events) => catch_unwind(AssertUnwindSafe(move || drop(events))),
      None => Ok(()),
    };
    let end = match dropped {
      Ok(()) => end,
      Err(payload) => {
        quiet_drop(end);
        quiet_drop(payload);
        SourceEnd::Error(internal())
      }
    };
    send(&answering, Done::SourceEnded { op, end });
    return;
  }
}

type Cx<'c, A> = FieldCx<'c, Bytes, <A as App>::Space, RequestContext<A>>;
type SourceContext<'c, A> = SourceCx<'c, Bytes, <A as App>::Space, RequestContext<A>>;

impl<A, H, R> Resolve<'static, Bytes, A::Space, RequestContext<A>, Owned<Bytes>>
  for ByHandler<A, H, R>
where
  A: ServerApp,
  H: AsyncHandler<A>,
  R: RuntimeLite,
{
  fn field(
    &mut self,
    cx: &mut Cx<'_, A>,
    field: &FieldRequest<'_, 'static, Bytes, A::Value, Owned<Bytes>>,
  ) -> Resolution<A::Value> {
    // Caught here and not further out, so that this unwinding does not cross the machine: the other
    // operations of the connection, a mutation that has begun among them, go on.
    let handler = &self.handler;
    let answer = match catch_unwind(AssertUnwindSafe(|| handler.field(cx, field))) {
      Ok(answer) => answer,
      Err(payload) => {
        quiet_drop(payload);
        Answer::Now(Err(internal()))
      }
    };
    let answer = match answer {
      Answer::Now(Ok(value)) => return Resolution::Value(value),
      Answer::Now(Err(error)) => return Resolution::Error(error),
      Answer::Later(answer) => Guarded::new(answer),
    };
    let token = cx.token();
    let answering = self.answering.clone();
    let task = Task::spawn(self.running.clone(), async move {
      let answer = caught(answer).await.unwrap_or_else(|| Err(internal()));
      send(&answering, Done::Resolved { token, answer });
    });
    let tasks = self.ops.entry(cx.op()).or_default();
    tasks.fields.insert(token, task);
    Resolution::Pending
  }

  fn source(
    &mut self,
    cx: &mut SourceContext<'_, A>,
    field: &SourceField<'_, 'static, Bytes, A::Value, Owned<Bytes>>,
  ) -> Resolution<(), A::Value> {
    // As in `field`.
    let handler = &self.handler;
    let answer = match catch_unwind(AssertUnwindSafe(|| handler.source(cx, field))) {
      Ok(answer) => answer,
      Err(payload) => {
        quiet_drop(payload);
        SourceAnswer::Now(Err(internal()))
      }
    };
    match answer {
      SourceAnswer::Now(Ok(events)) => {
        let op = cx.op();
        let answering = self.answering.clone();
        // One demand is out at a time, and a channel holds one for each of its senders.
        let (demand, demands) = mpsc::channel(0);
        let events = Guarded::new(events);
        let task = Task::spawn(self.running.clone(), pull(op, events, demands, answering));
        self.keep_source(op, demand, task);
        Resolution::Value(())
      }
      SourceAnswer::Now(Err(error)) => Resolution::Error(error),
      SourceAnswer::Later(opening) => {
        let op = cx.op();
        let answering = self.answering.clone();
        let (demand, demands) = mpsc::channel(0);
        let opening = Guarded::new(opening);
        let task = Task::spawn(self.running.clone(), async move {
          match caught(opening).await.unwrap_or_else(|| Err(internal())) {
            Ok(events) => {
              let events = Guarded::new(events);
              send(&answering, Done::SourceOpened { op, answer: Ok(()) });
              pull(op, events, demands, answering).await;
            }
            Err(error) => {
              let answer = Err(error);
              send(&answering, Done::SourceOpened { op, answer });
            }
          }
        });
        self.keep_source(op, demand, task);
        Resolution::Pending
      }
    }
  }
}

impl<A, H, R> Fields<A> for ByHandler<A, H, R>
where
  A: ServerApp,
  H: AsyncHandler<A>,
  R: RuntimeLite,
{
  fn begin(&mut self, cx: &RequestContext<A>, uploads: &Uploads) -> (A::Space, A::Value) {
    self.handler.begin(cx, uploads)
  }

  fn abandon(&mut self, token: ResolveToken) {
    if let Some(tasks) = self.ops.get_mut(&token.op()) {
      tasks.fields.remove(&token);
    }
  }

  fn demand(&mut self, op: OpId) {
    let source = self
      .ops
      .get_mut(&op)
      .and_then(|tasks| tasks.source.as_mut());
    if let Some(Source { demand, .. }) = source {
      // A task that is gone has sent the end of its source.
      let _ = demand.try_send(());
    }
  }

  /// Each field went out as it was asked for.
  fn round_over(&mut self, _: OpId) {}

  fn ended(&mut self, op: OpId) {
    self.ops.remove(&op);
  }

  fn send(&mut self) -> bool {
    false
  }

  fn poll_done(&mut self, cx: &mut Context<'_>) -> Poll<Done<A>> {
    while let Poll::Ready(Some(mut done)) = self.answers.poll_next_unpin(cx) {
      if done.as_ref().is_some_and(|done| self.is_wanted(done))
        && let Some(done) = done.take()
      {
        return Poll::Ready(done);
      }
    }
    Poll::Pending
  }
}
