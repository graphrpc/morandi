//! What one operation asks of its resolvers: a field that is answered at once, and a level, which is
//! gathered and sent as one call.

use core::{fmt, mem, ptr};
use std::{
  boxed::Box,
  collections::{BTreeMap, HashMap},
  error::Error,
  sync::Arc,
  vec::Vec,
};

use morandi_proto::{
  Extensions, FieldRequest, Limits, Owned, SourceField,
  coerce::Coerced,
  session::{FieldCx, FieldError, Resolution, Resolve, ResolveToken, SourceCx, Space},
};

use super::{Lends, Parts, Program, value::Datum, written::arguments};
use crate::{
  Boxed, Cx, Failure, Fields, Held, Holds, Kind, Object, Resolver, Utf8Bytes, Value, Want,
  caught::{caught, dropped},
  resolver::Everything,
  table::{Asked, Done, Opened, Read, report},
};

#[cfg(test)]
mod tests;

/// What a driver holds for one operation beside its session: it answers what can be answered at
/// once, gathers the rest by level, and knows who waits for each call.
///
/// It is one for each operation. The driver gives it to the session as what resolves the operation's
/// fields, and tells it of each action.
///
/// A driver keeps the two rules of [`RoundOver`](morandi_proto::session::SessionAction::RoundOver).
/// It takes the session's actions before it lends again, and it takes all of them before it
/// [sends](Self::send).
/// And it waits only where the session has no
/// [ready work](morandi_proto::session::Session::has_ready_work): taking an action can make room.
pub struct Rounds<R: Resolver, K: Kind> {
  program: Program<R, K>,
  /// The context that the caller gave. No resolver is lent it.
  given: Held<R::Context, K>,
  /// What the transport has beside the calls.
  parts: Lends,
  /// The context of the view of the data that what is lent now belongs to.
  view: Option<Held<R::Context, K>>,
  positions: Positions<K>,
  gathered: Vec<Gathered<R, K>>,
  waits: Waits,
  /// The calls that are out, and who waits for each.
  calls: BTreeMap<CallId, Waiting>,
  next: CallId,
  /// The calls that nobody waits for any more, and that the driver has still to hear of.
  unwanted: Vec<CallId>,
  /// The call that opens the source of a subscription, until the driver takes it.
  opening: Option<Opening<K>>,
  /// The row of the field whose events these are.
  events_of: Option<u32>,
}

/// The call that opens a source.
pub struct Opening<K: Kind> {
  /// Its future.
  pub future: Boxed<'static, Opened<K>, K>,
  /// The future blocks the thread that polls it, and so does the source that it gives. Each is ready
  /// at its first poll.
  pub blocks: bool,
}

/// A call that goes out.
pub struct Sent<K: Kind> {
  /// By which [`Rounds::answered`] knows it.
  pub id: CallId,
  /// What it answers.
  pub future: Boxed<'static, Done<K>, K>,
  /// The future blocks the thread that polls it, and is ready at its first poll.
  pub blocks: bool,
}

impl<K: Kind> fmt::Debug for Opening<K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Opening")
      .field("blocks", &self.blocks)
      .finish_non_exhaustive()
  }
}

impl<K: Kind> fmt::Debug for Sent<K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Sent")
      .field("id", &self.id)
      .field("blocks", &self.blocks)
      .finish_non_exhaustive()
  }
}

impl<R: Resolver, K: Kind> fmt::Debug for Rounds<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Rounds")
      .field("gathered", &self.gathered.len())
      .field("out", &self.calls.len())
      .finish_non_exhaustive()
  }
}

/// Which call of an operation.
pub type CallId = u64;

/// Who waits for a call.
struct Waiting {
  /// The field of each parent, in the order of the call's parents.
  tokens: Vec<ResolveToken>,
  /// How many of them were not given up.
  left: usize,
}

/// The parents of one level, for as long as its round lasts.
struct Gathered<R: Resolver, K: Kind> {
  row: u32,
  written: Fields<K>,
  context: Held<R::Context, K>,
  parents: Vec<Object<K>>,
  tokens: Vec<ResolveToken>,
}

impl<R: Resolver, K: Kind> Rounds<R, K> {
  /// Nothing is asked yet. `parts` is what the transport has beside the calls, or `None` where it has
  /// nothing.
  pub fn new(program: Program<R, K>, given: Held<R::Context, K>, parts: Option<Lends>) -> Self {
    let parts = parts.unwrap_or_else(|| program.parts().everything.clone());
    Self {
      program,
      given,
      parts,
      view: None,
      positions: Positions::default(),
      gathered: Vec::new(),
      waits: Waits::default(),
      calls: BTreeMap::new(),
      next: 0,
      unwanted: Vec::new(),
      opening: None,
      events_of: None,
    }
  }

  /// The call that opens the source of a subscription, once it is there. A driver asks behind each
  /// time that the session has lent, and gives the session what it answers.
  pub fn opening(&mut self) -> Option<Opening<K>> {
    self.opening.take()
  }

  /// A response was taken, and with it all that its event was: the view of the data that it read in
  /// ends here. What is lent from here on is of the next event, and begins one of its own.
  ///
  /// A driver calls it behind the abandonments of the response, or where the session asks for the
  /// next event, which is behind them too. So nobody waits for a call. What was gathered and not
  /// sent by then was given up, and is of the older view: it is forgotten, and nothing joins it.
  pub fn end_event(&mut self) {
    // The next event would read in an old view else. The operation ends by this, as by any panic.
    assert!(
      self.calls.is_empty(),
      "a response was taken while a call below it was out"
    );
    self.end_levels();
    dropped(self.view.take());
  }

  /// Forgets what was gathered, all of which was given up, and lets nothing join it.
  fn end_levels(&mut self) {
    let is_wanted = |token: &ResolveToken| self.waits.has(*token);
    assert!(
      !self
        .gathered
        .iter()
        .any(|level| level.tokens.iter().any(is_wanted)),
      "a level was forgotten that a field waits for"
    );
    self.gathered.clear();
    self.positions.round = self.positions.round.wrapping_add(1);
  }

  /// `failure`, by which a source ended, as a client reads it. The resolver is told its cause.
  pub fn source_failed(&self, failure: &Failure) -> FieldError<Datum<K>> {
    let program = self.program.parts();
    let name = self.events_of.and_then(|row| program.table.rows.name(row));
    if let (Some(cause), Some(name)) = (failure.cause(), name) {
      // Whether the resolver panics as it is told changes nothing of what a client reads.
      caught(|| report(program.resolver.get(), self.given.get(), name, cause));
    }
    self.error_of(failure)
  }

  /// `failure` as a client reads it.
  pub fn error_of(&self, failure: &Failure) -> FieldError<Datum<K>> {
    error_of(&self.program.parts().limits, failure)
  }

  /// Whether no call is out.
  pub fn is_idle(&self) -> bool {
    self.calls.is_empty()
  }

  /// Tells the resolver that its operation cannot go on, which is a defect of this crate: no call is
  /// out, and the session has nothing to lend.
  pub fn stuck(&self) {
    let cause: Box<dyn Error> = "no call is out, and no field can be asked for".into();
    let resolver = self.program.parts().resolver.get();
    resolver.report(self.given.get(), "the operation", &*cause);
  }

  /// Forgets a field that the session gave up.
  pub fn abandon(&mut self, token: ResolveToken) {
    let wait = self.waits.take(token);
    self.give_up(wait);
  }

  fn give_up(&mut self, wait: Option<Wait>) {
    // One that is gathered is left out when its round is sent.
    let Some(call) = wait.and_then(|wait| wait.call) else {
      return;
    };
    let Some(waiting) = self.calls.get_mut(&call) else {
      return;
    };
    waiting.left = waiting.left.saturating_sub(1);
    if waiting.left == 0 {
      self.calls.remove(&call);
      self.unwanted.push(call);
    }
  }

  /// The calls that nobody waits for since this was asked last, sorted. The driver drops them.
  pub fn unwanted(&mut self) -> Vec<CallId> {
    let mut unwanted = mem::take(&mut self.unwanted);
    unwanted.sort_unstable();
    unwanted
  }

  /// Sends what was gathered: `out` is given one call for each level that has a parent left.
  pub fn send(&mut self, mut out: impl FnMut(Sent<K>)) {
    self.positions.round = self.positions.round.wrapping_add(1);
    let mut gathered = mem::take(&mut self.gathered);
    for mut level in gathered.drain(..) {
      level.leave_out(|token| self.waits.has(token));
      if level.tokens.is_empty() {
        continue;
      }
      let program = self.program.parts();
      let call = program.call(
        level.context,
        Arc::clone(&self.parts),
        level.parents,
        level.written,
      );
      let Some(future) = program.table.rows.call(level.row, call) else {
        continue;
      };
      let blocks = program.table.rows.asked(level.row) == Some(Asked::Blocks);
      let id = self.next;
      self.next = id.wrapping_add(1);
      for &token in &level.tokens {
        self.waits.put(token, Some(id));
      }
      let waiting = Waiting {
        left: level.tokens.len(),
        tokens: level.tokens,
      };
      self.calls.insert(id, waiting);
      out(Sent { id, future, blocks });
    }
    // For its room.
    self.gathered = gathered;
  }

  /// What `call` answered, for each field that still waits for it. `None` where it panicked.
  pub fn answered(
    &mut self,
    call: CallId,
    done: Option<Done<K>>,
  ) -> impl Iterator<Item = (ResolveToken, Result<Datum<K>, FieldError<Datum<K>>>)> {
    let waiting = self.calls.remove(&call);
    let tokens = waiting.map_or_else(Vec::new, |waiting| waiting.tokens);
    let mut done = done.into_iter().flatten();
    tokens.into_iter().filter_map(move |token| {
      // One for each parent, whether it was given up or not.
      let answer = done.next().unwrap_or_else(|| Err(Failure::unknown()));
      self.waits.take(token)?;
      let limits = &self.program.parts().limits;
      let answer = answer.map(Datum::Answered);
      Some((token, answer.map_err(|failure| error_of(limits, &failure))))
    })
  }
}

impl<R: Resolver, K: Kind> Gathered<R, K> {
  /// Leaves out each parent whose field does not wait any more.
  fn leave_out(&mut self, waits: impl Fn(ResolveToken) -> bool) {
    if self.tokens.iter().all(|&token| waits(token)) {
      return;
    }
    let mut tokens = self.tokens.iter();
    let parents = &mut self.parents;
    parents.retain(|_| tokens.next().is_some_and(|&token| waits(token)));
    self.tokens.retain(|&token| waits(token));
  }
}

impl<R: Resolver, K: Holds<R::Context>> Rounds<R, K> {
  /// Answers `field` at once, or gathers it and answers `None`.
  fn ask<S, Sp, C>(
    &mut self,
    cx: &FieldCx<'_, S, Sp, C>,
    field: &FieldRequest<'_, 'static, S, Datum<K>, Owned<S>>,
  ) -> Result<Option<Value<K>>, Failure>
  where
    S: AsRef<[u8]> + 'static,
    Sp: Space<Value = Datum<K>>,
  {
    let program = self.program.parts();
    let row = field.row().get();
    let (parent, is_root) = match field.parent_value() {
      // The root's one field, whose value the event is.
      Datum::Event(event) => return Ok(Some(event.clone())),
      Datum::Answered(Value::Object(object)) => (object, false),
      Datum::Root => (&program.root, true),
      // Nobody asks a leaf for a field.
      _ => return Err(Failure::unknown()),
    };
    let begin = || Held::new(program.resolver.get().begin(self.given.get()));
    // A root field of a mutation has a view of its own, in which it writes. It leaves none behind,
    // so what is selected below it begins another, which sees what was written.
    let alone = (is_root && program.writes.contains(&row)).then(|| {
      self.view = None;
      // What was gathered before stood below the root field before this one, and all of it was
      // given up, or this one would not be lent. Drop its views before opening the next one, and
      // join none of it.
      self.gathered.clear();
      self.positions.round = self.positions.round.wrapping_add(1);
      begin()
    });
    let view = match &alone {
      Some(alone) => alone,
      None => self.view.get_or_insert_with(begin),
    };

    let rows = &program.table.rows;
    match rows.asked(row) {
      // What most fields are: read off their parent, and nothing is remembered of them.
      Some(Asked::AtOnce) => {
        let cx = Cx::new(view.get(), &*self.parts, Want::new(&Everything));
        let (resolver, none) = (program.resolver.get(), &program.none);
        let answer = rows.read(row, resolver, parent, none, &mut Read::Not, cx);
        answer.map(Some)
      }
      Some(Asked::WithArgs) => {
        let position = self.positions.of(program, cx.variables(), field)?;
        let written = position.written.as_ref().map_err(Failure::clone)?;
        let read = &mut position.read.0;
        let cx = Cx::new(view.get(), &*self.parts, Want::new(&Everything));
        let answer = rows.read(row, program.resolver.get(), parent, written, read, cx);
        answer.map(Some)
      }
      Some(Asked::Later | Asked::Blocks) => {
        let round = self.positions.round;
        let position = self.positions.of(program, cx.variables(), field)?;
        let at = match position.level {
          Some((of, at)) if of == round => at,
          // The first parent of a level. Where its arguments cannot be read there is no level, and
          // each parent has that error.
          _ => {
            let written = position.written()?.clone();
            let at = self.gathered.len();
            position.level = Some((round, at));
            self.gathered.push(Gathered {
              row,
              written,
              context: view.clone(),
              parents: Vec::new(),
              tokens: Vec::new(),
            });
            at
          }
        };
        let level = self.gathered.get_mut(at).ok_or_else(Failure::unknown)?;
        level.parents.push(parent.clone());
        level.tokens.push(cx.token());
        let before = self.waits.put(cx.token(), None);
        self.give_up(before);
        Ok(None)
      }
      // The root's type is that of another field too, below which nobody opens a source.
      Some(Asked::Events { .. }) => Err(Failure::unknown()),
      // A table that agrees with its schema answers every field that can be asked for.
      None => Err(Failure::unknown()),
    }
  }

  /// The call that opens the source of `field`, in a view of its own.
  fn open<S>(
    &mut self,
    variables: &Coerced<Datum<K>>,
    field: &SourceField<'_, 'static, S, Datum<K>, Owned<S>>,
  ) -> Result<Boxed<'static, Opened<K>, K>, Failure>
  where
    S: AsRef<[u8]> + 'static,
  {
    let program = self.program.parts();
    let row = field.row().get();
    self.events_of = Some(row);
    let written = match field.arguments() {
      written if written.is_empty() => program.none.clone(),
      written => arguments(&program.table.schema, written, variables)?,
    };
    let context = Held::new(program.resolver.get().begin(self.given.get()));
    let call = program.call(context, Arc::clone(&self.parts), Vec::new(), written);
    let rows = &program.table.rows;
    // `Answers::check` has seen to it that a source answers the field.
    rows.open(row, call).ok_or_else(Failure::unknown)
  }
}

impl<S, Sp, C, R, K> Resolve<'static, S, Sp, C, Owned<S>> for Rounds<R, K>
where
  S: AsRef<[u8]> + 'static,
  Sp: Space<Value = Datum<K>>,
  R: Resolver,
  K: Holds<R::Context>,
{
  fn field(
    &mut self,
    cx: &mut FieldCx<'_, S, Sp, C>,
    field: &FieldRequest<'_, 'static, S, Datum<K>, Owned<S>>,
  ) -> Resolution<Datum<K>> {
    // The application's code runs in here. A panic of it is this field's error, and does not cross
    // the session.
    let asked = caught(|| self.ask(cx, field));
    match asked.unwrap_or_else(|| Err(Failure::unknown())) {
      Ok(Some(value)) => Resolution::Value(Datum::Answered(value)),
      Ok(None) => Resolution::Pending,
      Err(failure) => {
        let limits = &self.program.parts().limits;
        Resolution::Error(error_of(limits, &failure))
      }
    }
  }

  fn source(
    &mut self,
    cx: &mut SourceCx<'_, S, Sp, C>,
    field: &SourceField<'_, 'static, S, Datum<K>, Owned<S>>,
  ) -> Resolution<(), Datum<K>> {
    // As in `field`, a panic of the application's code does not cross the session.
    let opened = caught(|| self.open(cx.variables(), field));
    match opened.unwrap_or_else(|| Err(Failure::unknown())) {
      Ok(future) => {
        let asked = self.program.parts().table.rows.asked(field.row().get());
        let blocks = asked == Some(Asked::Events { blocks: true });
        self.opening = Some(Opening { future, blocks });
        Resolution::Pending
      }
      Err(failure) => Resolution::Error(self.error_of(&failure)),
    }
  }
}

/// `failure` as a client reads it: its message, and its code in the error's `extensions`. Its cause
/// is not among them.
fn error_of<K: Kind>(limits: &Limits, failure: &Failure) -> FieldError<Datum<K>> {
  let error = FieldError::new(failure.message());
  let Some(code) = failure.code() else {
    return error;
  };
  let code = Value::Text(Utf8Bytes::copy_from_str(code));
  let mut extensions = Extensions::new(limits);
  match extensions.insert("code", Datum::Answered(code)) {
    Ok(_) => error.with_extensions(extensions),
    Err(_) => error,
  }
}

/// What is known of each field of the document that was lent.
struct Positions<K: Kind> {
  /// Which levels may still be joined: those of this number. A round that is sent ends it, and so
  /// does a root field of a mutation that is lent.
  round: u64,
  /// The execution that gave the numbers of `by_site`. Each event of a subscription is another one.
  epoch: u64,
  /// Where in `known` the position of a field is, by the field's number in this execution, or
  /// [`NOT_LENT`]. The parents that a list has of one type have one number for a field, and each of
  /// them costs one look here.
  by_site: Vec<u32>,
  /// Where in `known` the position of a field is, by its key: its row in the schema, and where in
  /// the document each field stands that merged into it. Fields of one key are of one level, and
  /// have the same arguments, though they can have several numbers.
  index: HashMap<Box<[usize]>, u32>,
  known: Vec<Position<K>>,
}

/// Where the position of a field is that was not lent yet: nowhere.
const NOT_LENT: u32 = u32::MAX;

struct Position<K: Kind> {
  /// What was written for its arguments, or why that cannot be read.
  written: Result<Fields<K>, Failure>,
  /// What a field that is answered at once has read them into.
  read: Kept<K>,
  /// The round that it was gathered in last, and its level among those of that round.
  level: Option<(u64, usize)>,
}

/// Arguments of the application's own type, whose destructor may panic. It ends here, so that those
/// of two positions do not meet.
struct Kept<K: Kind>(Read<K>);

impl<K: Kind> Drop for Kept<K> {
  fn drop(&mut self) {
    dropped(mem::replace(&mut self.0, Read::Not));
  }
}

impl<K: Kind> Position<K> {
  fn written(&self) -> Result<&Fields<K>, Failure> {
    self.written.as_ref().map_err(Failure::clone)
  }
}

impl<K: Kind> Default for Positions<K> {
  fn default() -> Self {
    Self {
      round: 0,
      epoch: 0,
      by_site: Vec::new(),
      index: HashMap::new(),
      known: Vec::new(),
    }
  }
}

impl<K: Kind> Positions<K> {
  /// What is known of `field`, whose arguments are read the first time.
  fn of<S, R>(
    &mut self,
    program: &Parts<R, K>,
    variables: &Coerced<Datum<K>>,
    field: &FieldRequest<'_, 'static, S, Datum<K>, Owned<S>>,
  ) -> Result<&mut Position<K>, Failure>
  where
    S: AsRef<[u8]> + 'static,
    R: Resolver,
  {
    let epoch = field.id().epoch();
    if self.epoch != epoch {
      self.epoch = epoch;
      self.by_site.clear();
    }
    let site = field.site().get() as usize;
    let mut at = self.by_site.get(site).copied().unwrap_or(NOT_LENT);
    if at == NOT_LENT {
      at = self.join(program, variables, field);
      if site >= self.by_site.len() {
        self.by_site.resize(site.saturating_add(1), NOT_LENT);
      }
      if let Some(place) = self.by_site.get_mut(site) {
        *place = at;
      }
    }
    self.known.get_mut(at as usize).ok_or_else(Failure::unknown)
  }

  /// Where in `known` the position of `field` is, by its key. It is made where the key is new.
  fn join<S, R>(
    &mut self,
    program: &Parts<R, K>,
    variables: &Coerced<Datum<K>>,
    field: &FieldRequest<'_, 'static, S, Datum<K>, Owned<S>>,
  ) -> u32
  where
    S: AsRef<[u8]> + 'static,
    R: Resolver,
  {
    let merged = field.merged();
    let mut key = Vec::with_capacity(merged.len().saturating_add(1));
    // Both are only compared. A field of the document stands where it is as long as its operation.
    key.push(field.row().get() as usize);
    key.extend(merged.iter().map(|field| ptr::from_ref(&*field).addr()));
    if let Some(&at) = self.index.get(&*key) {
      return at;
    }
    let written = match field.arguments() {
      written if written.is_empty() => Ok(program.none.clone()),
      written => arguments(&program.table.schema, written, variables),
    };
    let at = u32::try_from(self.known.len()).unwrap_or(NOT_LENT);
    self.index.insert(key.into_boxed_slice(), at);
    self.known.push(Position {
      written,
      read: Kept(Read::Not),
      level: None,
    });
    at
  }
}

/// Where each field is that waits for its answer, by the number that the session has for it.
///
/// The session gives a number to another field as soon as it has given the first one up, and that
/// may be before it says so.
#[derive(Default)]
struct Waits(Vec<Option<Wait>>);

/// A field that waits.
#[derive(Clone, Copy)]
struct Wait {
  token: ResolveToken,
  /// The call that it waits for, or `None` while it is gathered.
  call: Option<CallId>,
}

impl Waits {
  /// `token` waits for `call`. Answers what had its number before, and was given up in silence.
  fn put(&mut self, token: ResolveToken, call: Option<CallId>) -> Option<Wait> {
    let at = token.req().index() as usize;
    if at >= self.0.len() {
      self.0.resize(at.saturating_add(1), None);
    }
    let before = self.0.get_mut(at)?.replace(Wait { token, call });
    before.filter(|before| before.token != token)
  }

  /// `token` waits no longer. `None` where it did not.
  fn take(&mut self, token: ResolveToken) -> Option<Wait> {
    let wait = self.0.get_mut(token.req().index() as usize)?;
    wait.take_if(|wait| wait.token == token)
  }

  /// Whether `token` still waits.
  fn has(&self, token: ResolveToken) -> bool {
    let wait = self.0.get(token.req().index() as usize).copied().flatten();
    wait.is_some_and(|wait| wait.token == token)
  }
}
