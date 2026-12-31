//! One operation, in process.

use core::{
  fmt, mem,
  num::NonZeroU32,
  pin::Pin,
  task::{Context, Poll, Waker},
};
use std::{boxed::Box, string::String, sync::Arc};

use futures_util::{Stream, StreamExt as _, stream::FuturesUnordered};
use morandi_parser::graphql::ast::OperationDefinition;
use morandi_proto::{
  Owned, RequestErrorResult, get_operation,
  json::{Tape, write_request_error_result_with, write_response_with},
  session::{
    Flow, OpId, OpRequest, OpenRefusal, OperationKinds, Output, Session, SessionAction,
    SessionLimits, SourceEnd,
  },
};

use super::{
  Document, Variable,
  rounds::{CallId, Rounds},
  value::{Datum, Space, write_leaf},
  variables::Variables,
};
use crate::{
  Boxed, Failure, Held, Holds, Kind, Resolver, Shared, Utf8Bytes, Value,
  caught::{caught, dropped},
  table::{Done, Events, Opened},
};

/// How many fields an operation is lent in one poll, so that others of its thread run too.
const TURN: NonZeroU32 = NonZeroU32::MIN.saturating_add(4_095);

/// One operation of a [`Document`], which [`Document::call`] makes. It runs when it is awaited.
///
/// It has one response. A subscription has many, which [`responses`](Self::responses) gives.
///
/// It holds what it needs, so any runtime can take it as a task. Dropping it ends it, with each call
/// that is out. One poll of it asks for 4,096 fields at most, and others of its thread run between
/// two. What its calls have answered by then goes in whole, with all that is read off it.
#[must_use = "an operation runs when it is awaited"]
pub struct Operation<R: Resolver, K: Kind = Shared> {
  document: Document<R, K>,
  context: Held<R::Context, K>,
  name: Option<Utf8Bytes>,
  variables: Variables,
  stage: Stage<R, K>,
}

enum Stage<R: Resolver, K: Kind> {
  /// It was not polled yet.
  Asked,
  Runs(Box<Running<R, K>>),
  Over,
}

impl<R: Resolver, K: Kind> Operation<R, K> {
  pub(super) const fn new(document: Document<R, K>, context: Held<R::Context, K>) -> Self {
    Self {
      document,
      context,
      name: None,
      variables: Variables::new(),
      stage: Stage::Asked,
    }
  }

  /// The same, for the operation `name` of a document that has several.
  pub fn with_name(mut self, name: &str) -> Self {
    self.name = Some(Utf8Bytes::copy_from_str(name));
    self
  }

  /// The same with `value` for the variable `name`, which stands without its `$`.
  ///
  /// The last value of a name counts. A name that the operation does not declare is a mistake, and
  /// its response says so.
  pub fn with(mut self, name: &str, value: impl Into<Variable>) -> Self {
    self.variables.give(name, value.into());
    self
  }

  /// The same with the variables of a JSON object, `{"id": "1"}`, for whoever has them as a text.
  ///
  /// It is read as a server reads what a client sends: a variable that the operation does not
  /// declare is passed over. What [`with`](Self::with) gives goes before what stands here.
  ///
  /// How deep the JSON nests is bounded, and its length is not: whoever takes it from a client bounds
  /// that.
  pub fn with_json(mut self, variables: &str) -> Self {
    self.variables.read(variables);
    self
  }

  /// The same as [`with_json`](Self::with_json), with JSON that [`json::read`](super::json::read) has
  /// read already.
  pub fn with_json_tape(mut self, variables: Tape) -> Self {
    self.variables.give_tape(variables);
    self
  }

  /// Its responses, one after another: one for each event of a subscription, and the one of a query
  /// or a mutation.
  pub const fn responses(self) -> Responses<R, K> {
    Responses(self)
  }
}

impl<R: Resolver, K: Holds<R::Context>> Operation<R, K> {
  /// The next response of an operation of one of `kinds`, or `None` where there is none any more.
  fn next(&mut self, kinds: OperationKinds, cx: &mut Context<'_>) -> Poll<Option<Response>> {
    let next = match caught(|| self.turn(kinds, cx)) {
      Some(Poll::Pending) => return Poll::Pending,
      Some(Poll::Ready(next)) => next,
      // A resolver's panic ends at its field or its call. This is one of a row that the session has
      // dropped, and a session promises nothing behind that. So the operation is over.
      None => Next::Last(Response::broken()),
    };
    let response = match next {
      Next::More(response) => return Poll::Ready(Some(response)),
      Next::Last(response) => Some(response),
      Next::Over => None,
    };
    self.end();
    Poll::Ready(response)
  }

  /// Ends it, with each call that is out.
  fn end(&mut self) {
    dropped(mem::replace(&mut self.stage, Stage::Over));
  }

  fn turn(&mut self, kinds: OperationKinds, cx: &mut Context<'_>) -> Poll<Next> {
    if let Stage::Asked = self.stage {
      match self.open(kinds) {
        Ok(running) => {
          // They were read, and nobody asks for them again.
          self.variables = Variables::new();
          self.stage = Stage::Runs(Box::new(running));
        }
        Err(response) => return Poll::Ready(Next::Last(response)),
      }
    }
    let text = &self.document.checked().text;
    match &mut self.stage {
      Stage::Runs(running) => running.poll(text, cx),
      Stage::Asked | Stage::Over => Poll::Ready(Next::Over),
    }
  }

  /// Reads the variables, and opens the operation. What refuses it is its response.
  fn open(&self, kinds: OperationKinds) -> Result<Running<R, K>, Response> {
    let checked = self.document.checked();
    let parts = checked.program.parts();
    let refused = |errors| Response::refused::<K>(&errors, &checked.text);
    let because = |message: fmt::Arguments<'_>| {
      refused(RequestErrorResult::from_message(&parts.limits, message))
    };

    let variables = self.variables.given();
    let variables =
      variables.map_err(|error| because(format_args!("the variables are not JSON: {error}")))?;
    if let Some(name) = self.undeclared() {
      let message = format_args!("the operation declares no variable \"{name}\"");
      return Err(because(message));
    }

    // The machine wants a text for the places of an error. They are counted in that of the document
    // when a response is written, so nobody reads it here.
    let schema = Arc::clone(&parts.table.schema);
    let holder = Owned::new(schema, Arc::clone(&checked.document), Utf8Bytes::new());
    let holder = holder.map_err(|_| Response::broken())?;
    let space = Space::of(&checked.program, self.context.clone());
    let mut session = Session::new(SessionLimits::new(1).with_quantum(TURN));
    let op = session.reserve(None).map_err(|_| Response::broken())?;
    let request = OpRequest::new(
      holder,
      self.name.as_deref(),
      &variables,
      space,
      Datum::Root,
      (),
      kinds,
      Some(&parts.cost),
      parts.limits,
    );
    let opened = session.open(op, request);
    opened.map_err(|refusal| match refusal {
      OpenRefusal::Request(errors) | OpenRefusal::Variables(errors) | OpenRefusal::Cost(errors) => {
        refused(errors)
      }
      OpenRefusal::KindNotAllowed(_) => {
        because(format_args!("a subscription has more than one response"))
      }
      _ => Response::broken(),
    })?;
    Ok(Running {
      session,
      rounds: Rounds::new(checked.program.clone(), self.context.clone(), None),
      out: FuturesUnordered::new(),
      source: Feed(Source::None),
      op,
    })
  }

  /// The first name that was given by [`with`](Self::with) and that the operation does not declare.
  fn undeclared(&self) -> Option<&str> {
    // The document is searched only where there is a name to look up.
    self.variables.names().next()?;
    let document = &self.document.checked().document;
    // Where there is no such operation, the session says so.
    let operation = get_operation(document, self.name.as_deref()).ok()?;
    let declared = |given: &str| match operation {
      OperationDefinition::Named(operation) => {
        let variables = operation.variable_definitions().into_iter();
        let mut variables = variables.flat_map(|variables| variables.variable_definitions());
        variables.any(|variable| **variable.node().variable().name().source() == *given)
      }
      _ => false,
    };
    self.variables.names().find(|given| !declared(given))
  }
}

/// Nothing in it is pinned: the future of each call stands in a box of its own.
impl<R: Resolver, K: Kind> Unpin for Operation<R, K> {}

impl<R: Resolver, K: Holds<R::Context>> Future for Operation<R, K> {
  type Output = Response;

  fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Response> {
    let this = self.get_mut();
    if let Stage::Over = this.stage {
      return Poll::Pending;
    }
    let kinds = OperationKinds::QUERY.union(OperationKinds::MUTATION);
    let response = core::task::ready!(this.next(kinds, cx));
    this.end();
    Poll::Ready(response.unwrap_or_else(Response::broken))
  }
}

/// The responses of an [`Operation`], one after another, which [`Operation::responses`] gives.
///
/// A subscription has one for each event of its source, in the order of the events. The next event is
/// asked for when the response to the last one was taken, so a slow reader slows its source and
/// nothing is kept for it. Each event is answered in a [new view](Resolver::begin) of the data.
///
/// It ends when the source does. One that ends with an error has a response with that error, and no
/// `data`, as its last, and so has a subscription that cannot be opened. An error of a field below an
/// event is one of its response, and the next event comes.
///
/// Dropping it ends the subscription: the source is dropped, and each call that is out.
#[must_use = "an operation runs when its responses are asked for"]
pub struct Responses<R: Resolver, K: Kind = Shared>(Operation<R, K>);

impl<R: Resolver, K: Holds<R::Context>> Stream for Responses<R, K> {
  type Item = Response;

  /// It answers `None` again and again once it is over.
  fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Response>> {
    self.get_mut().0.next(OperationKinds::ALL, cx)
  }
}

impl<R: Resolver, K: Kind> fmt::Debug for Responses<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_tuple("Responses").field(&self.0).finish()
  }
}

/// What an operation answers next.
enum Next {
  More(Response),
  Last(Response),
  Over,
}

impl<R: Resolver, K: Kind> fmt::Debug for Operation<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Operation")
      .field("document", &self.document)
      .field("name", &self.name)
      .finish_non_exhaustive()
  }
}

/// An operation that was opened.
struct Running<R: Resolver, K: Kind> {
  session: Session<Utf8Bytes, Space<R, K>, ()>,
  rounds: Rounds<R, K>,
  /// The calls that are out.
  out: FuturesUnordered<Out<K>>,
  source: Feed<K>,
  op: OpId,
}

/// Where the events of a subscription come from. The application's code runs in it.
enum Source<K: Kind> {
  /// There is none, or not yet, or it has ended.
  None,
  Opening(Boxed<'static, Opened<K>, K>),
  /// One event is asked for where `is_due`: the response to the last one was taken.
  Open {
    events: Events<K>,
    is_due: bool,
  },
}

impl<K: Kind> Source<K> {
  /// Whether it wakes the operation that waits for it.
  const fn is_awaited(&self) -> bool {
    matches!(self, Self::Opening(_) | Self::Open { is_due: true, .. })
  }
}

/// The source of an operation. A panic of the one that it drops ends here.
struct Feed<K: Kind>(Source<K>);

impl<K: Kind> Feed<K> {
  fn put(&mut self, source: Source<K>) {
    dropped(mem::replace(&mut self.0, source));
  }
}

impl<K: Kind> Drop for Feed<K> {
  fn drop(&mut self) {
    self.put(Source::None);
  }
}

impl<R: Resolver, K: Holds<R::Context>> Running<R, K> {
  /// One turn. The places of its errors are counted in `text`.
  fn poll(&mut self, text: &str, cx: &mut Context<'_>) -> Poll<Next> {
    let mut left = TURN.get() as usize;
    loop {
      // All answers that are there go in before anything is lent, so that what stands on them is
      // one round.
      while let Poll::Ready(Some((call, done))) = self.out.poll_next_unpin(cx) {
        for (token, answer) in self.rounds.answered(call, done) {
          match answer {
            Ok(value) => self.session.handle_resolved(token, value),
            Err(error) => self.session.handle_field_error(token, error),
          }
        }
      }
      let mut has_sent = self.settle();
      let lent = self.session.poll_resolve(&mut self.rounds, left);
      left = left.saturating_sub(lent);
      has_sent |= self.settle();
      if let Some(opening) = self.rounds.opening() {
        self.source.put(Source::Opening(opening.future));
      }
      if self.session.has_ready_output() {
        return Poll::Ready(self.output(text));
      }
      // Behind the actions, one of which may ask for an event, and before this waits.
      has_sent |= self.ask_source(cx);
      if left == 0 {
        cx.waker().wake_by_ref();
        return Poll::Pending;
      }
      // What was sent is polled once before this waits for it. What the session can lend now that
      // its abandonments are taken is lent before this waits, too: the round is not over while it
      // can.
      if !has_sent && !self.session.has_ready_work() {
        return match self.rounds.is_idle() && !self.source.0.is_awaited() {
          false => Poll::Pending,
          // Nobody would wake it any more.
          true => {
            self.rounds.stuck();
            Poll::Ready(Next::Last(Response::broken()))
          }
        };
      }
    }
  }

  /// Polls the source, if somebody waits for it. Answers whether that brought something.
  fn ask_source(&mut self, cx: &mut Context<'_>) -> bool {
    let polled = match &mut self.source.0 {
      Source::Opening(opening) => match caught(|| Pin::new(opening).poll(cx)) {
        Some(Poll::Pending) => return false,
        Some(Poll::Ready(opened)) => opened,
        None => Err(Failure::unknown()),
      },
      Source::Open { events, is_due } if *is_due => {
        let event = match caught(|| events.poll_next_unpin(cx)) {
          Some(Poll::Pending) => return false,
          Some(Poll::Ready(event)) => event,
          None => Some(Err(Failure::unknown())),
        };
        *is_due = false;
        self.event(event);
        return true;
      }
      Source::Open { .. } | Source::None => return false,
    };
    // Its call is over, and the application's future in it is dropped.
    self.source.put(Source::None);
    let opened = match polled {
      Ok(events) => {
        self.source.put(Source::Open {
          events,
          is_due: false,
        });
        Ok(())
      }
      // The call has told the resolver of its cause.
      Err(failure) => Err(self.rounds.error_of(&failure)),
    };
    self.session.handle_source_opened(self.op, opened);
    true
  }

  /// Gives the session what the source has answered. `None` is its end, and so is an error.
  fn event(&mut self, event: Option<Result<Value<K>, Failure>>) {
    let end = match event {
      Some(Ok(event)) => {
        let event = Datum::Event(event);
        return self.session.handle_source_event(self.op, event);
      }
      Some(Err(failure)) => SourceEnd::Error(self.rounds.source_failed(&failure)),
      None => SourceEnd::Complete,
    };
    self.source.put(Source::None);
    self.session.handle_source_ended(self.op, end);
  }

  /// Takes every action of the session, and then sends what was gathered, if a round is over.
  /// Answers whether something was sent.
  fn settle(&mut self) -> bool {
    let mut is_over = false;
    while let Some(action) = self.session.poll_action() {
      match action {
        SessionAction::Abandon(token) => self.rounds.abandon(token),
        SessionAction::RoundOver(_) => is_over = true,
        SessionAction::SourceDemand(_) => {
          if let Source::Open { is_due, .. } = &mut self.source.0 {
            *is_due = true;
          }
        }
        _ => {}
      }
    }
    let unwanted = self.rounds.unwanted();
    if !unwanted.is_empty() {
      let out = self.out.iter_mut();
      for call in out.filter(|call| unwanted.binary_search(&call.id).is_ok()) {
        call.end();
      }
    }
    let mut has_sent = false;
    if is_over {
      let out = &self.out;
      // A call that blocks holds the thread, which is the one that wants its answer.
      self.rounds.send(|call| {
        has_sent = true;
        out.push(Out {
          id: call.id,
          future: Some(call.future),
          waker: None,
        });
      });
    }
    has_sent
  }

  /// What the session has to say, which is ready.
  fn output(&mut self, text: &str) -> Next {
    let mut next = None;
    self.session.poll_output(&mut |_, output| {
      next = Some(match output {
        Output::Next(next) => {
          let answer = next.response();
          // Most of it is written already, and what stands around that is short.
          let mut json = String::new();
          let has_room = json
            .try_reserve(answer.written_len().saturating_add(64))
            .is_ok();
          if has_room && write_response_with(&mut json, answer, text, write_leaf).is_ok() {
            Next::More(Response {
              json,
              has_errors: answer.error_count() > 0,
            })
          } else {
            Next::Last(Response::broken())
          }
        }
        Output::Failed(failed) => Next::Last(Response::refused::<K>(failed.errors(), text)),
        _ => Next::Over,
      });
      Flow::Pause
    });
    self.rounds.end_event();
    next.unwrap_or_else(|| Next::Last(Response::broken()))
  }
}

/// A call that is out. The application's code runs in its future, and a panic of it ends here:
/// where the future is polled, and where it is dropped.
struct Out<K: Kind> {
  id: CallId,
  /// `None` once it has answered, or nobody waits for it.
  future: Option<Boxed<'static, Done<K>, K>>,
  waker: Option<Waker>,
}

impl<K: Kind> Out<K> {
  /// Ends the call, which nobody waits for.
  fn end(&mut self) {
    dropped(self.future.take());
    // It is polled once more, and then it is out no longer.
    if let Some(waker) = self.waker.take() {
      waker.wake();
    }
  }
}

impl<K: Kind> Future for Out<K> {
  /// The call, and what it answered. `None` where it panicked, or was ended.
  type Output = (CallId, Option<Done<K>>);

  fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
    let Some(future) = &mut self.future else {
      return Poll::Ready((self.id, None));
    };
    let done = match caught(|| Pin::new(future).poll(cx)) {
      Some(Poll::Pending) => {
        self.waker = Some(cx.waker().clone());
        return Poll::Pending;
      }
      Some(Poll::Ready(done)) => Some(done),
      None => None,
    };
    dropped(self.future.take());
    Poll::Ready((self.id, done))
  }
}

impl<K: Kind> Drop for Out<K> {
  fn drop(&mut self) {
    dropped(self.future.take());
  }
}

/// What an operation answers: the JSON of a GraphQL response, with `data`, `errors` or both.
///
/// A request that is refused has a response like any other, with `errors` and no `data`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
  json: String,
  has_errors: bool,
}

impl Response {
  /// The response, as JSON.
  pub fn as_str(&self) -> &str {
    &self.json
  }

  /// The same, as a text of its own.
  pub fn into_string(self) -> String {
    self.json
  }

  /// Whether it has `errors`.
  pub const fn has_errors(&self) -> bool {
    self.has_errors
  }

  /// The answer to a request that nothing was run for. The places of `errors` are counted in `text`.
  pub(super) fn refused<K: Kind>(errors: &RequestErrorResult<Datum<K>>, text: &str) -> Self {
    let mut json = String::new();
    let written = write_request_error_result_with(&mut json, errors, text, write_leaf);
    match written {
      Ok(()) => Self {
        json,
        has_errors: true,
      },
      Err(_) => Self::broken(),
    }
  }

  /// The answer where an operation could not go on. Some of it may have run.
  fn broken() -> Self {
    Self {
      json: String::from(r#"{"errors":[{"message":"internal error"}],"data":null}"#),
      has_errors: true,
    }
  }
}

impl fmt::Display for Response {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.json)
  }
}
