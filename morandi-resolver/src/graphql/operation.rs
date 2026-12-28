//! One operation, in process.

use core::{
  fmt, mem,
  num::NonZeroU32,
  pin::Pin,
  task::{Context, Poll, Waker},
};
use std::{boxed::Box, string::String, sync::Arc};

use futures_util::{StreamExt as _, stream::FuturesUnordered};
use morandi_proto::{
  Owned, RequestErrorResult, get_operation,
  json::{Tape, write_request_error_result_with, write_response_with},
  session::{
    Flow, OpRequest, OpenRefusal, OperationKinds, Output, Session, SessionAction, SessionLimits,
  },
};
use morandi_parser::graphql::ast::OperationDefinition;

use super::{
  Document, Variable,
  caught::{caught, dropped},
  rounds::{CallId, Rounds},
  value::{Datum, Space, write_leaf},
  variables::Variables,
};
use crate::{Boxed, Held, Holds, Kind, Resolver, Shared, Utf8Bytes, table::Done};

/// How many fields an operation is lent in one poll, so that others of its thread run too.
const TURN: NonZeroU32 = NonZeroU32::MIN.saturating_add(4_095);

/// One operation of a [`Document`], which [`Document::call`] makes. It runs when it is awaited.
///
/// It holds what it needs, so any runtime can take it as a task. Dropping it ends it, with each call
/// that is out. One poll of it lends 4,096 fields at most, and others of its thread run between two.
/// What its calls have answered by then goes in whole.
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
}

impl<R: Resolver, K: Holds<R::Context>> Operation<R, K> {
  fn turn(&mut self, cx: &mut Context<'_>) -> Poll<Response> {
    if let Stage::Asked = self.stage {
      match self.open() {
        Ok(running) => {
          // They were read, and nobody asks for them again.
          self.variables = Variables::new();
          self.stage = Stage::Runs(Box::new(running));
        }
        Err(response) => return Poll::Ready(response),
      }
    }
    let text = &self.document.checked().text;
    match &mut self.stage {
      Stage::Runs(running) => running.poll(text, cx),
      Stage::Asked | Stage::Over => Poll::Pending,
    }
  }

  /// Reads the variables, and opens the operation. What refuses it is its response.
  fn open(&self) -> Result<Running<R, K>, Response> {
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
    let space = Space::new(
      parts.table.clone(),
      parts.resolver.clone(),
      self.context.clone(),
    );
    let mut session = Session::new(SessionLimits::new(1).with_quantum(TURN));
    let op = session.reserve(None).map_err(|_| Response::broken())?;
    let request = OpRequest::new(
      holder,
      self.name.as_deref(),
      &variables,
      space,
      Datum::Root,
      (),
      OperationKinds::QUERY.union(OperationKinds::MUTATION),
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
      rounds: Rounds::new(checked.program.clone(), self.context.clone()),
      out: FuturesUnordered::new(),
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
    let response = match caught(|| this.turn(cx)) {
      Some(Poll::Pending) => return Poll::Pending,
      Some(Poll::Ready(response)) => response,
      // A resolver's panic ends at its field or its call. This is one of a row that the session has
      // dropped, and a session promises nothing behind that. So the operation is over.
      None => Response::broken(),
    };
    dropped(mem::replace(&mut this.stage, Stage::Over));
    Poll::Ready(response)
  }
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
}

impl<R: Resolver, K: Holds<R::Context>> Running<R, K> {
  /// One turn. The places of its errors are counted in `text`.
  fn poll(&mut self, text: &str, cx: &mut Context<'_>) -> Poll<Response> {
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
      if self.session.has_ready_output() {
        return Poll::Ready(self.response(text));
      }
      if left == 0 {
        cx.waker().wake_by_ref();
        return Poll::Pending;
      }
      // What was sent is polled once before this waits for it. What the session can lend now that
      // its abandonments are taken is lent before this waits, too: the round is not over while it
      // can.
      if !has_sent && !self.session.has_ready_work() {
        return match self.rounds.is_idle() {
          false => Poll::Pending,
          // Nobody would wake it any more.
          true => {
            self.rounds.stuck();
            Poll::Ready(Response::broken())
          }
        };
      }
    }
  }

  /// Takes every action of the session, and then sends what was gathered, if a round is over.
  /// Answers whether something was sent.
  fn settle(&mut self) -> bool {
    let mut is_over = false;
    while let Some(action) = self.session.poll_action() {
      match action {
        SessionAction::Abandon(token) => self.rounds.abandon(token),
        SessionAction::RoundOver(_) => is_over = true,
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
      self.rounds.send(|id, future| {
        has_sent = true;
        out.push(Out {
          id,
          future: Some(future),
          waker: None,
        });
      });
    }
    has_sent
  }

  /// The response, which is ready.
  fn response(&mut self, text: &str) -> Response {
    let mut response = None;
    self.session.poll_output(&mut |_, output| {
      if let Output::Next(next) = output {
        let mut json = String::new();
        let written = write_response_with(&mut json, next.response(), text, write_leaf);
        response = written.is_ok().then_some(Response {
          json,
          has_errors: next.response().error_count() > 0,
        });
      }
      Flow::Pause
    });
    response.unwrap_or_else(Response::broken)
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
