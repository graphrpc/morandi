//! Who answers each field of a schema: a table that is put together of values.

use core::{
  any::{Any, TypeId, type_name},
  fmt,
  future::{Ready, ready},
  iter,
  marker::PhantomData,
  num::NonZeroUsize,
  pin::Pin,
  ptr::NonNull,
  task::{Context, Poll},
};
use std::{boxed::Box, collections::BTreeMap, format, string::String, sync::Arc, vec, vec::Vec};

use futures_util::{Stream, StreamExt as _, stream};

use crate::{
  Arguments, Boxed, Boxes, Cx, Each, Failure, Fields, Held, Holds, Kind, Level, Local, Member,
  Object, Output, OutputKind, Resolver, Rows, Shared, Type, Value, Written,
  input::Reads,
  kind::sealed::{TOKEN, Token},
  pin,
  resolver::{Parts, Want, Wanted},
};

pub(crate) mod check;
#[cfg(test)]
mod tests;

/// The parent of a root field, which has no value.
#[derive(Clone, Copy, Debug)]
pub struct Root;

/// The Rust type of the parents that an answer is given.
#[derive(Clone, Copy)]
pub(crate) struct Parent {
  id: TypeId,
  pub(crate) name: &'static str,
}

impl Parent {
  fn of<P: 'static>() -> Self {
    Self {
      id: TypeId::of::<P>(),
      name: type_name::<P>(),
    }
  }

  /// Whether the answer is that of a root field.
  pub(crate) fn is_root(self) -> bool {
    self.is(Self::of::<Root>())
  }

  /// Whether the two are one type.
  pub(crate) fn is(self, other: Self) -> bool {
    self.id == other.id
  }

  /// The Rust `TypeId` of this parent type.
  pub(crate) const fn id(self) -> TypeId {
    self.id
  }
}

fn rows_of<T: Output<K>, K: Kind>() -> Vec<(&'static str, Parent)> {
  let mut rows = Rows::default();
  T::__rows(&mut rows);
  rows
    .into_entries()
    .into_iter()
    .map(|(name, id, type_name)| {
      (
        name,
        Parent {
          id,
          name: type_name,
        },
      )
    })
    .collect()
}

/// A root as a `P`, where `P` is [`Root`]: it has no value, so it is in no row.
fn no_value<'r, P: 'static>() -> Option<&'r P> {
  (&Root as &dyn Any).downcast_ref()
}

/// How one field of an object is answered, whose parents are `P`. Nothing runs until somebody asks
/// for the field.
///
/// The functions of this crate make one, and [`object`] takes it under the name of its field:
///
/// ```
/// use morandi_resolver::{Answer, Failure, Resolver, Utf8Bytes, object, read};
///
/// struct Shop;
/// impl Resolver for Shop {
///   type Context = ();
///   type Error = Failure;
/// }
///
/// struct Product {
///   id: Utf8Bytes,
/// }
///
/// let id: Answer<Shop, Product> = read(|product: &Product| product.id.clone());
/// let product = object("Product", [("id", id)]);
/// assert_eq!(format!("{product:?}"), r#"Product(["id"])"#);
/// ```
pub struct Answer<R: Resolver, P, K: Kind = Shared> {
  way: Way<R, K>,
  gives: Type,
  gives_kind: Option<OutputKind>,
  gives_rows: Vec<(&'static str, Parent)>,
  takes: Vec<Member<K>>,
  parent: PhantomData<fn(P) -> P>,
}

/// What a field gives that is answered at once.
type Now<K> = Result<Value<K>, Failure>;

/// What the arguments of one place in an operation were read into, whose type is put away. The first
/// parent of the place reads them, and each parent is lent them.
pub enum Read<K: Kind> {
  Not,
  /// Their reader was called. It has panicked, if anybody sees this.
  Begun,
  Args(Held<K::Any, K>),
  Failed(Failure),
}

impl<K: Kind> Read<K> {
  fn args<A: Arguments<K>>(&mut self, written: &Fields<K>) -> Result<&A, Failure>
  where
    K: Holds<A>,
  {
    if let Self::Not = self {
      *self = Self::Begun;
      *self = match A::read(written) {
        Ok(args) => Self::Args(Held::new(args).part(<K as Holds<A>>::erase)),
        Err(failure) => Self::Failed(failure),
      };
    }
    match self {
      Self::Args(args) => K::plain(args.get())
        .downcast_ref()
        .ok_or_else(Failure::unknown),
      Self::Failed(failure) => Err(failure.clone()),
      Self::Not | Self::Begun => Err(Failure::unknown()),
    }
  }
}

pub(crate) enum Way<R: Resolver, K: Kind> {
  /// It needs nothing but the parent, so whoever holds one can read the field.
  Off(Box<K::OffParent>),
  AtOnce {
    answer: Box<K::AtOnce<R>>,
    /// Whether it reads arguments, which are kept from one parent to the next.
    has_args: bool,
  },
  Later(Box<K::Calls<R, Done<K>>>),
  Blocks(Box<K::Calls<R, Done<K>>>),
  Events {
    open: Box<K::Calls<R, Opened<K>>>,
    /// Whether to open the source and to ask it for an event blocks.
    blocks: bool,
  },
}

/// The answers of a call, one for each parent.
pub type Done<K> = Vec<Result<Value<K>, Failure>>;

/// The events of a subscription, each the value of its root field.
pub type Events<K> = <K as Kind>::Stream<'static, Result<Value<K>, Failure>>;

/// The answer of a call that opens a source.
pub type Opened<K> = Result<Events<K>, Failure>;

// ---- at once

/// A kind of program whose table can keep the closure `F`. There is nothing to implement: the table
/// of a [`Shared`] program goes to every thread, and keeps what is `Send` and `Sync`. That of a
/// [`Local`] one stays on its thread, and keeps all.
pub trait Keeps<F: 'static>: Kind {
  /// `way` answers a parent by `answer`. It captures nothing of the application's.
  #[doc(hidden)]
  fn at_once<R: Resolver>(
    answer: F,
    way: impl for<'c> Fn(
      &'c F,
      &'c R,
      &'c Object<Self>,
      &'c Fields<Self>,
      &'c mut Read<Self>,
      Cx<'c, R>,
    ) -> Now<Self>
    + Send
    + Sync
    + 'static,
    _: Token,
  ) -> Box<Self::AtOnce<R>>;

  /// The same for an `answer` that needs nothing but the parent.
  #[doc(hidden)]
  fn off_parent(
    answer: F,
    way: impl for<'c> Fn(&'c F, &'c Object<Self>) -> Now<Self> + Send + Sync + 'static,
    _: Token,
  ) -> Box<Self::OffParent>;
}

macro_rules! keeps {
  ($kind:ty $(, $bound:ident)*) => {
    impl<F: $($bound +)* 'static> Keeps<F> for $kind {
      fn at_once<R: Resolver>(
        answer: F,
        way: impl for<'c> Fn(
          &'c F,
          &'c R,
          &'c Object<Self>,
          &'c Fields<Self>,
          &'c mut Read<Self>,
          Cx<'c, R>,
        ) -> Now<Self>
        + Send
        + Sync
        + 'static,
        _: Token,
      ) -> Box<Self::AtOnce<R>> {
        Box::new(move |resolver, parent, written, read, cx| {
          way(&answer, resolver, parent, written, read, cx)
        })
      }

      fn off_parent(
        answer: F,
        way: impl for<'c> Fn(&'c F, &'c Object<Self>) -> Now<Self> + Send + Sync + 'static,
        _: Token,
      ) -> Box<Self::OffParent> {
        Box::new(move |parent| way(&answer, parent))
      }
    }
  };
}

keeps!(Shared, Send, Sync);
keeps!(Local);

fn off_parent<R: Resolver, P: 'static, T: Output<K>, K: Keeps<F>, F: 'static>(
  answer: F,
  way: impl for<'c> Fn(&'c F, &'c Object<K>) -> Now<K> + Send + Sync + 'static,
) -> Answer<R, P, K> {
  Answer {
    way: Way::Off(K::off_parent(answer, way, TOKEN)),
    gives: T::describe(),
    gives_kind: T::__kind(),
    gives_rows: rows_of::<T, K>(),
    takes: Vec::new(),
    parent: PhantomData,
  }
}

fn at_once<R: Resolver, P: 'static, T: Output<K>, K: Keeps<F>, F: 'static>(
  takes: Vec<Member<K>>,
  has_args: bool,
  answer: F,
  way: impl for<'c> Fn(&'c F, &'c R, &'c Object<K>, &'c Fields<K>, &'c mut Read<K>, Cx<'c, R>) -> Now<K>
  + Send
  + Sync
  + 'static,
) -> Answer<R, P, K> {
  Answer {
    way: Way::AtOnce {
      answer: K::at_once(answer, way, TOKEN),
      has_args,
    },
    gives: T::describe(),
    gives_kind: T::__kind(),
    gives_rows: rows_of::<T, K>(),
    takes,
    parent: PhantomData,
  }
}

/// The parent, which is a `P` wherever the table was given the rows that it was written for.
///
/// Any object stands for a root, which has no value. A field can be of a root's type, as `relay:
/// Query!` is, and answers a row of its own.
fn parent<P: 'static, K: Kind>(object: &Object<K>) -> Result<&P, Failure> {
  object
    .get()
    .or_else(no_value)
    .ok_or_else(|| foreign::<P, K>(object))
}

fn foreign<P: 'static, K: Kind>(object: &Object<K>) -> Failure {
  let (name, wanted) = (object.name(), type_name::<P>());
  Failure::internal(format!(
    "this `{name}` is not the `{wanted}` that its fields are read off"
  ))
}

/// Makes the field's value of its parent: `read(|product: &Product| product.id.clone())`.
///
/// A field that is read like this, or in one of the four ways behind it, needs nothing but its
/// parent. So it is read as soon as that is there. The closure may be called again for one parent, as
/// often as this crate likes, and has to come to the same each time: one that takes its value out of
/// a cell does not, and what a client reads then is not specified. One that panics is heard by the
/// panic hook each time.
pub fn read<R, P, T, K, F>(read: F) -> Answer<R, P, K>
where
  R: Resolver,
  P: 'static,
  T: Output<K>,
  K: Keeps<F>,
  F: Fn(&P) -> T + 'static,
{
  off_parent::<R, P, T, K, F>(read, |read, object| Ok(read(parent(object)?).into_value()))
}

/// The same for a row that may not decode.
pub fn try_read<R, P, T, E, K, F>(read: F) -> Answer<R, P, K>
where
  R: Resolver,
  P: 'static,
  T: Output<K>,
  E: Into<Failure>,
  K: Keeps<F>,
  F: Fn(&P) -> Result<T, E> + 'static,
{
  off_parent::<R, P, T, K, F>(read, |read, object| {
    read(parent(object)?).map(T::into_value).map_err(Into::into)
  })
}

/// Lends a part of the parent, which is shared and not copied: `lend(|product: &Product|
/// &product.price)`.
pub fn lend<R, P, T, K, F>(part: F) -> Answer<R, P, K>
where
  R: Resolver,
  P: 'static,
  T: Output<K>,
  K: Keeps<F>,
  F: for<'x> Fn(&'x P) -> &'x T + 'static,
{
  off_parent::<R, P, T, K, F>(part, |part, object| {
    let lent = object.lend().try_part(|any| {
      K::plain(any)
        .downcast_ref::<P>()
        .or_else(no_value)
        .map(part)
    });
    lent.map(T::view).ok_or_else(|| foreign::<P, K>(object))
  })
}

/// Lends a part that may not be there, in whose place the field is `null`:
/// `lend_option(|product: &Product| product.prices.first())`.
pub fn lend_option<R, P, T, K, F>(part: F) -> Answer<R, P, K>
where
  R: Resolver,
  P: 'static,
  T: Output<K>,
  K: Keeps<F>,
  F: for<'x> Fn(&'x P) -> Option<&'x T> + 'static,
{
  off_parent::<R, P, Option<T>, K, F>(part, |part, object| {
    let lent = object
      .lend()
      .try_part(|any| part(K::plain(any).downcast_ref().or_else(no_value)?));
    match lent {
      Some(lent) => Ok(T::view(lent)),
      None => parent::<P, K>(object).map(|_| Value::Null),
    }
  })
}

/// [`lend`] for a row that may not decode.
pub fn try_lend<R, P, T, E, K, F>(part: F) -> Answer<R, P, K>
where
  R: Resolver,
  P: 'static,
  T: Output<K>,
  E: Into<Failure>,
  K: Keeps<F>,
  F: for<'x> Fn(&'x P) -> Result<&'x T, E> + 'static,
{
  off_parent::<R, P, T, K, F>(part, |part, object| {
    let mut failure = None;
    let lent = object.lend().try_part(|any| {
      let part = part(K::plain(any).downcast_ref::<P>().or_else(no_value)?);
      part.map_err(|error| failure = Some(error.into())).ok()
    });
    lent
      .map(T::view)
      .ok_or_else(|| failure.unwrap_or_else(|| foreign::<P, K>(object)))
  })
}

/// Answers one parent at once, by a plain function that is given the arguments too.
///
/// The arguments are read once for each place where the field stands in an operation, when its first
/// parent is answered, and every parent is lent the same `A`. The operation keeps it until it ends.
/// So in a [`Shared`] program `A` is `Send` and `Sync`, as it is for [`level`], and in a [`Local`]
/// one it may be anything.
///
/// A field that takes nothing has `()` for its `A`, and nothing is kept for it.
pub fn now<R, P, A, T, E, K, F>(answer: F) -> Answer<R, P, K>
where
  R: Resolver,
  P: 'static,
  A: Arguments<K>,
  T: Output<K>,
  E: Into<Failure>,
  K: Holds<A> + Keeps<F>,
  F: for<'c> Fn(&'c R, &'c P, &'c A, Cx<'c, R>) -> Result<T, E> + 'static,
{
  // Any type but this one is read, though it describes nothing: what its reader does is its own.
  let has_args = TypeId::of::<A>() != TypeId::of::<()>();
  at_once::<R, P, T, K, F>(
    A::describe(),
    has_args,
    answer,
    move |answer, resolver, object, written, read, cx| {
      let parent = parent(object)?;
      let nothing: A;
      // Whoever asks keeps nothing for a field that takes nothing.
      let args = match has_args {
        true => read.args(written)?,
        false => {
          nothing = A::read(written)?;
          &nothing
        }
      };
      answer(resolver, parent, args, cx)
        .map(T::into_value)
        .map_err(Into::into)
    },
  )
}

// ---- later, for a whole level

/// What answers a level: one of the three below, each around a closure.
pub trait Asks<R: Resolver, P, A, T, E, K: Kind> {
  #[doc(hidden)]
  fn ask<'l>(
    &'l self,
    resolver: &'l R,
    parents: Level<'l, P>,
    args: &'l A,
    cx: Cx<'l, R>,
    _: Token,
  ) -> Boxed<'l, Result<Each<T>, E>, K>;
}

/// A closure that answers a level by a future.
pub struct Later<F>(F);

impl<R, P, A, T, E, K, F> Asks<R, P, A, T, E, K> for Later<F>
where
  R: Resolver,
  K: Kind,
  F: for<'l> Fn(&'l R, Level<'l, P>, &'l A, Cx<'l, R>) -> Boxed<'l, Result<Each<T>, E>, K>,
{
  fn ask<'l>(
    &'l self,
    resolver: &'l R,
    parents: Level<'l, P>,
    args: &'l A,
    cx: Cx<'l, R>,
    _: Token,
  ) -> Boxed<'l, Result<Each<T>, E>, K> {
    (self.0)(resolver, parents, args, cx)
  }
}

/// A closure that answers a level by itself, and may block.
pub struct Plain<F, E>(F, PhantomData<fn() -> E>);

impl<R, P, A, T, E, K, F> Asks<R, P, A, T, Failure, K> for Plain<F, E>
where
  R: Resolver,
  E: Into<Failure>,
  K: for<'l> Boxes<'l, Ready<Result<Each<T>, Failure>>>,
  F: for<'l> Fn(&'l R, Level<'l, P>, &'l A, Cx<'l, R>) -> Result<Each<T>, E>,
{
  fn ask<'l>(
    &'l self,
    resolver: &'l R,
    parents: Level<'l, P>,
    args: &'l A,
    cx: Cx<'l, R>,
    _: Token,
  ) -> Boxed<'l, Result<Each<T>, Failure>, K> {
    pin(ready(
      (self.0)(resolver, parents, args, cx).map_err(Into::into),
    ))
  }
}

/// A closure that answers a root field, which has one parent and no value of it.
pub struct Alone<F>(F);

impl<R, A, T, E, K, F> Asks<R, Root, A, T, E, K> for Alone<F>
where
  R: Resolver,
  K: for<'l> Boxes<'l, One<'l, T, E, K>>,
  F: for<'l> Fn(&'l R, &'l A, Cx<'l, R>) -> Boxed<'l, Result<T, E>, K>,
{
  fn ask<'l>(
    &'l self,
    resolver: &'l R,
    _: Level<'l, Root>,
    args: &'l A,
    cx: Cx<'l, R>,
    _: Token,
  ) -> Boxed<'l, Result<Each<T>, E>, K> {
    pin(One((self.0)(resolver, args, cx)))
  }
}

/// The answer of a root field, as an [`Each`] of one: it is that of all its parents.
pub struct One<'l, T, E, K: Kind>(Boxed<'l, Result<T, E>, K>);

impl<T, E, K: Kind> Future for One<'_, T, E, K> {
  type Output = Result<Each<T>, E>;

  fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
    let answer = core::task::ready!(Pin::new(&mut self.0).poll(cx));
    Poll::Ready(answer.map(Each::one))
  }
}

/// A closure that answers a level, with the types that its table does not show.
pub struct LevelOf<P, A, T, E, W> {
  asks: W,
  types: Types<P, A, T, E>,
}

/// The parents, the arguments, the answer and the error of a level.
type Types<P, A, T, E> = PhantomData<fn(P, A) -> (T, E)>;

/// A kind of program that can run the calls of `L`. There is nothing to implement: a [`Shared`]
/// program runs those whose resolver, arguments, parents and answers can cross threads, and a
/// [`Local`] one runs all.
pub trait Runs<L, R: Resolver>: Kind {
  #[doc(hidden)]
  fn calls(level: L, _: Token) -> Box<Self::Calls<R, Done<Self>>>;
}

/// Everything that one call owns.
pub struct Call<R: Resolver, K: Kind> {
  pub(crate) resolver: Held<R, K>,
  pub(crate) context: Held<R::Context, K>,
  /// The parents of the level. A call with no parents asks nobody, for a root field too: a root's
  /// field is called with exactly one parent, which has no value.
  pub(crate) parents: Vec<Object<K>>,
  pub(crate) written: Fields<K>,
  pub(crate) want: Arc<dyn Wanted + Send + Sync>,
  pub(crate) parts: Arc<dyn Parts + Send + Sync>,
}

/// `Product.reviews`.
#[derive(Clone, Copy)]
pub struct Name {
  of: &'static str,
  field: &'static str,
}

impl fmt::Debug for Name {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{}.{}", self.of, self.field)
  }
}

impl<R: Resolver, K: Kind> Call<R, K> {
  fn cx(&self) -> Cx<'_, R> {
    Cx::new(self.context.get(), &*self.parts, Want::new(&*self.want))
  }

  fn lent<P: 'static>(&self) -> Result<Vec<&P>, Failure> {
    // Collected into a `Result`, the length would not be known, and the list would grow by
    // doubling.
    let mut lent = Vec::with_capacity(self.parents.len());
    for object in &self.parents {
      lent.push(parent(object)?);
    }
    Ok(lent)
  }

  /// One answer for each parent, and a report of what went wrong inside.
  fn done<P: 'static, T: Output<K>>(
    self,
    field: Name,
    of: Option<NonZeroUsize>,
    answer: Result<Each<T>, Failure>,
  ) -> Done<K>
  where
    K: Holds<Each<T>>,
  {
    let parents = self.parents.len();
    let done: Done<K> = match answer {
      Ok(each) if of.is_some_and(|of| each.is_from(of)) && each.len() == parents => {
        each.into_values().collect()
      }
      // A root field has one answer, whoever asks for it.
      Ok(each) if each.is_one() && Parent::of::<P>().is_root() && each.len() == 1 => {
        let answers = each.into_values();
        answers
          .flat_map(|answer| iter::repeat_n(answer, parents))
          .collect()
      }
      Ok(_) => vec![Err(Failure::internal("an `Each` of another level was answered")); parents],
      Err(failure) => vec![Err(failure); parents],
    };
    let mut failures = done.iter().filter_map(|answer| answer.as_ref().err());
    if let Some(cause) = failures.find_map(Failure::cause) {
      report(self.resolver.get(), self.context.get(), field, cause);
    }
    done
  }
}

pub(crate) fn report<R: Resolver>(
  resolver: &R,
  context: &R::Context,
  field: Name,
  cause: &(dyn core::error::Error + 'static),
) {
  resolver.report(context, &format!("{field:?}"), cause);
}

/// Owns a level, and lends it. It says nothing of threads.
async fn one_level<R, P, A, T, E, W, K>(
  level: Held<LevelOf<P, A, T, E, W>, K>,
  field: Name,
  call: Call<R, K>,
) -> Done<K>
where
  R: Resolver,
  P: 'static,
  A: Arguments<K>,
  T: Output<K>,
  E: Into<Failure>,
  W: Asks<R, P, A, T, E, K>,
  K: Holds<Each<T>>,
{
  if call.parents.is_empty() {
    return Vec::new();
  }
  let read = A::read(&call.written).and_then(|args| Ok((args, call.lent::<P>()?)));
  let (of, answer) = match read {
    Ok((args, parents)) => {
      // `parents` is non-empty (`call.parents.is_empty()` returned above) and holds non-zero-sized
      // `&P` references, so its base address stays unique while `answer` is polled.
      let of = NonNull::from(parents.as_slice()).addr();
      let answer = level.get().asks.ask(
        call.resolver.get(),
        Level::of(&parents),
        &args,
        call.cx(),
        TOKEN,
      );
      (Some(of), answer.await.map_err(Into::into))
    }
    Err(failure) => (None, Err(failure)),
  };
  call.done::<P, T>(field, of, answer)
}

impl<R, P, A, T, E, W> Runs<LevelOf<P, A, T, E, W>, R> for Shared
where
  R: Resolver<Context: Send + Sync> + Send + Sync,
  P: Send + Sync + 'static,
  A: Arguments<Shared> + Send + Sync,
  T: Output<Shared> + Send + Sync,
  E: Into<Failure> + 'static,
  W: Asks<R, P, A, T, E, Shared> + Send + Sync + 'static,
{
  fn calls(level: LevelOf<P, A, T, E, W>, _: Token) -> Box<Self::Calls<R, Done<Self>>> {
    let level: Held<_, Self> = Held::new(level);
    Box::new(move |field, call| pin(one_level(level.clone(), field, call)))
  }
}

impl<R, P, A, T, E, W> Runs<LevelOf<P, A, T, E, W>, R> for Local
where
  R: Resolver,
  P: 'static,
  A: Arguments<Local>,
  T: Output<Local>,
  E: Into<Failure> + 'static,
  W: Asks<R, P, A, T, E, Local> + 'static,
{
  fn calls(level: LevelOf<P, A, T, E, W>, _: Token) -> Box<Self::Calls<R, Done<Self>>> {
    let level: Held<_, Self> = Held::new(level);
    Box::new(move |field, call| pin(one_level(level.clone(), field, call)))
  }
}

fn later<R, P, A, T, E, W, K>(
  asks: W,
  way: impl FnOnce(Box<K::Calls<R, Done<K>>>) -> Way<R, K>,
) -> Answer<R, P, K>
where
  R: Resolver,
  A: Arguments<K>,
  T: Output<K>,
  K: Runs<LevelOf<P, A, T, E, W>, R>,
{
  let level = LevelOf {
    asks,
    types: PhantomData,
  };
  Answer {
    way: way(K::calls(level, TOKEN)),
    gives: T::describe(),
    gives_kind: T::__kind(),
    gives_rows: rows_of::<T, K>(),
    takes: A::describe(),
    parent: PhantomData,
  }
}

/// Answers a whole level by a future.
pub fn level<R, P, A, T, E, K, F>(answer: F) -> Answer<R, P, K>
where
  R: Resolver,
  A: Arguments<K>,
  T: Output<K>,
  K: Runs<LevelOf<P, A, T, E, Later<F>>, R>,
  F: for<'l> Fn(&'l R, Level<'l, P>, &'l A, Cx<'l, R>) -> Boxed<'l, Result<Each<T>, E>, K>,
{
  later(Later(answer), Way::Later)
}

/// Answers a whole level by a plain function, which may block.
pub fn blocking<R, P, A, T, E, K, F>(answer: F) -> Answer<R, P, K>
where
  R: Resolver,
  A: Arguments<K>,
  T: Output<K>,
  K: Runs<LevelOf<P, A, T, Failure, Plain<F, E>>, R>,
  F: for<'l> Fn(&'l R, Level<'l, P>, &'l A, Cx<'l, R>) -> Result<Each<T>, E>,
{
  later(Plain(answer, PhantomData), Way::Blocks)
}

/// Answers a root field by a future. A root's field is called with exactly one parent, which has no
/// value; a call with no parents asks nobody.
pub fn root<R, A, T, E, K, F>(answer: F) -> Answer<R, Root, K>
where
  R: Resolver,
  A: Arguments<K>,
  T: Output<K>,
  K: Runs<LevelOf<Root, A, T, E, Alone<F>>, R>,
  F: for<'l> Fn(&'l R, &'l A, Cx<'l, R>) -> Boxed<'l, Result<T, E>, K>,
{
  later(Alone(answer), Way::Later)
}

// ---- the events of a subscription

/// What opens the source of a subscription: one of the two below, each around a closure.
pub trait Opens<R: Resolver, A, S, E, K: Kind> {
  #[doc(hidden)]
  fn open<'l>(
    &'l self,
    resolver: &'l R,
    args: &'l A,
    cx: Cx<'l, R>,
    _: Token,
  ) -> Boxed<'l, Result<S, E>, K>;
}

impl<R, A, S, E, K, F> Opens<R, A, S, E, K> for Later<F>
where
  R: Resolver,
  K: Kind,
  F: for<'l> Fn(&'l R, &'l A, Cx<'l, R>) -> Boxed<'l, Result<S, E>, K>,
{
  fn open<'l>(
    &'l self,
    resolver: &'l R,
    args: &'l A,
    cx: Cx<'l, R>,
    _: Token,
  ) -> Boxed<'l, Result<S, E>, K> {
    (self.0)(resolver, args, cx)
  }
}

impl<R, A, I, E, K, F> Opens<R, A, stream::Iter<I::IntoIter>, Failure, K> for Plain<F, E>
where
  R: Resolver,
  I: IntoIterator,
  E: Into<Failure>,
  K: for<'l> Boxes<'l, Ready<Result<stream::Iter<I::IntoIter>, Failure>>>,
  F: for<'l> Fn(&'l R, &'l A, Cx<'l, R>) -> Result<I, E>,
{
  fn open<'l>(
    &'l self,
    resolver: &'l R,
    args: &'l A,
    cx: Cx<'l, R>,
    _: Token,
  ) -> Boxed<'l, Result<stream::Iter<I::IntoIter>, Failure>, K> {
    let events = (self.0)(resolver, args, cx);
    pin(ready(events.map(stream::iter).map_err(Into::into)))
  }
}

/// A closure that opens a source, with the types that its table does not show.
pub struct SourceOf<A, S, E, W> {
  opens: W,
  types: PhantomData<fn(A) -> (S, E)>,
}

/// A kind of program that can run the source of `L`. There is nothing to implement, as in
/// [`Runs`].
pub trait Streams<L, R: Resolver>: Kind {
  #[doc(hidden)]
  fn sources(source: L, _: Token) -> Box<Self::Calls<R, Opened<Self>>>;
}

/// Opens a source, and says nothing of threads. The source keeps nothing of the call: what the view
/// of its resolver holds, as a snapshot of the database is, ends with this.
async fn one_source<R, A, S, T, X, E, W, K>(
  source: Held<SourceOf<A, S, E, W>, K>,
  field: Name,
  call: Call<R, K>,
) -> Result<impl Stream<Item = Result<Value<K>, Failure>> + use<R, A, S, T, X, E, W, K>, Failure>
where
  R: Resolver,
  A: Arguments<K>,
  S: Stream<Item = Result<T, X>>,
  T: Output<K>,
  X: Into<Failure>,
  E: Into<Failure>,
  W: Opens<R, A, S, E, K>,
  K: Kind,
{
  let opened = match A::read(&call.written) {
    Ok(args) => {
      let opens = &source.get().opens;
      let events = opens.open(call.resolver.get(), &args, call.cx(), TOKEN);
      events.await.map_err(Into::into)
    }
    Err(failure) => Err(failure),
  };
  if let Some(cause) = opened.as_ref().err().and_then(Failure::cause) {
    report(call.resolver.get(), call.context.get(), field, cause);
  }
  let events = opened?;
  Ok(events.map(|event| event.map(T::into_value).map_err(Into::into)))
}

impl<R, A, S, T, X, E, W> Streams<SourceOf<A, S, E, W>, R> for Shared
where
  R: Resolver<Context: Send + Sync> + Send + Sync,
  A: Arguments<Shared> + Send + Sync,
  S: Stream<Item = Result<T, X>> + Send + 'static,
  T: Output<Shared>,
  X: Into<Failure> + 'static,
  E: Into<Failure> + 'static,
  W: Opens<R, A, S, E, Shared> + Send + Sync + 'static,
{
  fn sources(source: SourceOf<A, S, E, W>, _: Token) -> Box<Self::Calls<R, Opened<Self>>> {
    let source: Held<_, Self> = Held::new(source);
    Box::new(move |field, call| {
      let opened = one_source(source.clone(), field, call);
      pin(async move { Ok(Box::pin(opened.await?) as Events<Self>) })
    })
  }
}

impl<R, A, S, T, X, E, W> Streams<SourceOf<A, S, E, W>, R> for Local
where
  R: Resolver,
  A: Arguments<Local>,
  S: Stream<Item = Result<T, X>> + 'static,
  T: Output<Local>,
  X: Into<Failure> + 'static,
  E: Into<Failure> + 'static,
  W: Opens<R, A, S, E, Local> + 'static,
{
  fn sources(source: SourceOf<A, S, E, W>, _: Token) -> Box<Self::Calls<R, Opened<Self>>> {
    let source: Held<_, Self> = Held::new(source);
    Box::new(move |field, call| {
      let opened = one_source(source.clone(), field, call);
      pin(async move { Ok(Box::pin(opened.await?) as Events<Self>) })
    })
  }
}

fn events<R, A, S, T, X, E, W, K>(opens: W, blocks: bool) -> Answer<R, Root, K>
where
  R: Resolver,
  A: Arguments<K>,
  S: Stream<Item = Result<T, X>>,
  T: Output<K>,
  K: Streams<SourceOf<A, S, E, W>, R>,
{
  let source = SourceOf {
    opens,
    types: PhantomData,
  };
  Answer {
    way: Way::Events {
      open: K::sources(source, TOKEN),
      blocks,
    },
    gives: T::describe(),
    gives_kind: T::__kind(),
    gives_rows: rows_of::<T, K>(),
    takes: A::describe(),
    parent: PhantomData,
  }
}

/// Answers a field of a subscription's root: a future opens its source, a stream that gives one
/// event after another.
///
/// It takes any stream of `Result`s that owns what it needs, [`Source`](crate::Source) among them.
/// Each `Ok` is the value of the field for one event, and what is selected below is answered as
/// anywhere else. The first `Err` ends the subscription, and a client reads it. One event is asked
/// for at a time, and the next one when the response to it was taken.
pub fn source<R, A, S, T, X, E, K, F>(open: F) -> Answer<R, Root, K>
where
  R: Resolver,
  A: Arguments<K>,
  S: Stream<Item = Result<T, X>>,
  T: Output<K>,
  K: Streams<SourceOf<A, S, E, Later<F>>, R>,
  F: for<'l> Fn(&'l R, &'l A, Cx<'l, R>) -> Boxed<'l, Result<S, E>, K>,
{
  events(Later(open), false)
}

/// The same by a plain function, whose events are an iterator. To open it and to ask it for the next
/// one may block.
///
/// Either has to come back from time to time. Nobody can end it from outside: until it returns it has
/// its thread, also when nobody waits for the event any more, and a server that stops waits for it. So a
/// step waits with a limit, and ends the source there, or gives an event or an error:
///
/// ```
/// use std::{iter, sync::mpsc, time::Duration};
///
/// let (sender, changes) = mpsc::channel();
/// let mut events = iter::from_fn(move || {
///   match changes.recv_timeout(Duration::from_millis(10)) {
///     Ok(change) => Some(Ok::<i32, String>(change)),
///     // Nothing for so long: a client that still wants it subscribes again.
///     Err(_) => None,
///   }
/// });
/// sender.send(1).unwrap();
/// assert_eq!(events.next(), Some(Ok(1)));
/// assert_eq!(events.next(), None);
/// ```
///
/// In a call without a server the thread that polls the operation is the one that waits.
pub fn blocking_source<R, A, I, T, X, E, K, F>(open: F) -> Answer<R, Root, K>
where
  R: Resolver,
  A: Arguments<K>,
  I: IntoIterator<Item = Result<T, X>>,
  T: Output<K>,
  E: Into<Failure>,
  K: Streams<SourceOf<A, stream::Iter<I::IntoIter>, Failure, Plain<F, E>>, R>
    + for<'l> Boxes<'l, Ready<Result<stream::Iter<I::IntoIter>, Failure>>>,
  F: for<'l> Fn(&'l R, &'l A, Cx<'l, R>) -> Result<I, E>,
{
  events(Plain(open, PhantomData), true)
}

// ---- objects, and the table of them

/// The answers of one object type.
pub struct ObjectAnswers<R: Resolver, K: Kind = Shared> {
  name: &'static str,
  parent: Parent,
  fields: Vec<(&'static str, Field<R, K>)>,
}

/// An [`Answer`] whose parents' type is put away.
pub(crate) struct Field<R: Resolver, K: Kind> {
  way: Way<R, K>,
  pub(crate) gives: Type,
  pub(crate) gives_kind: Option<OutputKind>,
  pub(crate) gives_rows: Vec<(&'static str, Parent)>,
  pub(crate) takes: Vec<Member<K>>,
}

impl<R: Resolver, K: Kind> Field<R, K> {
  /// Whether it gives one event after another.
  pub(crate) const fn is_source(&self) -> bool {
    matches!(self.way, Way::Events { .. })
  }
}

/// The answers of the object type `name`, each by the name of its field.
pub fn object<R: Resolver, P: 'static, K: Holds<P>>(
  name: &'static str,
  fields: impl IntoIterator<Item = (&'static str, Answer<R, P, K>)>,
) -> ObjectAnswers<R, K> {
  let fields = fields.into_iter().map(|(name, answer)| {
    let Answer {
      way,
      gives,
      gives_kind,
      gives_rows,
      takes,
      ..
    } = answer;
    (
      name,
      Field {
        way,
        gives,
        gives_kind,
        gives_rows,
        takes,
      },
    )
  });
  ObjectAnswers {
    name,
    parent: Parent::of::<P>(),
    fields: fields.collect(),
  }
}

/// Who answers each field of a schema, collected from objects.
///
/// A type may come in several objects, so that answers written by hand stand beside others:
///
/// ```
/// use morandi_resolver::{Answers, Failure, Resolver, object, read};
///
/// struct Shop;
/// impl Resolver for Shop {
///   type Context = ();
///   type Error = Failure;
/// }
///
/// struct Product {
///   stars: i32,
/// }
///
/// let shop: Answers<Shop> = [
///   object("Product", [("stars", read(|product: &Product| product.stars))]),
///   object(
///     "Product",
///     [("rated", read(|product: &Product| product.stars > 0))],
///   ),
/// ]
/// .into_iter()
/// .collect();
/// assert_eq!(
///   format!("{shop:?}"),
///   r#"[Product(["stars"]), Product(["rated"])]"#
/// );
/// ```
pub struct Answers<R: Resolver, K: Kind = Shared>(Vec<ObjectAnswers<R, K>>);

impl<R: Resolver, K: Kind> FromIterator<ObjectAnswers<R, K>> for Answers<R, K> {
  fn from_iter<I: IntoIterator<Item = ObjectAnswers<R, K>>>(objects: I) -> Self {
    Self(objects.into_iter().collect())
  }
}

impl<R: Resolver, P, K: Kind> fmt::Debug for Answer<R, P, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Answer")
      .field("gives", &self.gives)
      .finish_non_exhaustive()
  }
}

impl<R: Resolver, K: Kind> fmt::Debug for ObjectAnswers<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let fields = self.fields.iter().map(|(name, _)| name);
    f.debug_tuple(self.name)
      .field(&fields.collect::<Vec<_>>())
      .finish()
  }
}

impl<R: Resolver, K: Kind> fmt::Debug for Answers<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_list().entries(&self.0).finish()
  }
}

/// A table that agrees with a schema, by the numbers that the schema's fields have there.
pub(crate) struct Table<R: Resolver, K: Kind> {
  fields: Vec<Option<(Name, Field<R, K>)>>,
  /// Everything that reads a scalar of the schema's own, by its name there.
  scalars: BTreeMap<String, Vec<Reads<K>>>,
}

impl<R: Resolver, K: Kind> fmt::Debug for Table<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_list()
      .entries(self.fields.iter().flatten().map(|(name, _)| name))
      .finish()
  }
}

/// What a field has to be asked with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Asked {
  /// [`Table::read`], one parent at a time. The field takes nothing, so there is nothing to keep.
  AtOnce,
  /// The same, for a field with arguments: what they are [`Read`] into is kept from one parent to
  /// the next.
  WithArgs,
  /// [`Table::call`], and its future is awaited.
  Later,
  /// The same, and its future blocks the thread that polls it, and is ready then.
  Blocks,
  /// [`Table::open`], for the subscription that the field is the root of. Where it `blocks`, so do
  /// the future and the stream that it gives.
  Events { blocks: bool },
}

impl<R: Resolver, K: Kind> Table<R, K> {
  fn field(&self, number: u32) -> Option<&(Name, Field<R, K>)> {
    self.fields.get(usize::try_from(number).ok()?)?.as_ref()
  }

  /// Reads what a client wrote for the scalar `name` of the schema's own, for its failure alone, as
  /// everything reads it that is given one. A transport asks before it runs anything, so that a
  /// value that is none refuses the request, and not a field of it.
  pub(crate) fn accepts(&self, name: &str, written: &Written<K>) -> Result<(), Failure> {
    let mut readers = self.scalars.get(name).into_iter().flatten();
    readers.try_for_each(|reads| reads(written))
  }

  /// How the field of this number is asked, or `None` where nothing answers it.
  pub(crate) fn asked(&self, number: u32) -> Option<Asked> {
    self.field(number).map(|(_, field)| match field.way {
      Way::Off(_) => Asked::AtOnce,
      Way::AtOnce {
        has_args: false, ..
      } => Asked::AtOnce,
      Way::AtOnce { has_args: true, .. } => Asked::WithArgs,
      Way::Later(_) => Asked::Later,
      Way::Blocks(_) => Asked::Blocks,
      Way::Events { blocks, .. } => Asked::Events { blocks },
    })
  }

  /// Answers one parent at once. `read` is what `written` was read into for the parents before it.
  pub(crate) fn read(
    &self,
    number: u32,
    resolver: &R,
    parent: &Object<K>,
    written: &Fields<K>,
    read: &mut Read<K>,
    cx: Cx<'_, R>,
  ) -> Result<Value<K>, Failure> {
    let nobody = || Failure::internal(format!("nothing answers the field {number} at once"));
    let (name, field) = self.field(number).ok_or_else(nobody)?;
    let answer = match &field.way {
      Way::Off(answer) => written.only(&[]).and_then(|()| answer(parent)),
      Way::AtOnce { answer, .. } => answer(resolver, parent, written, read, cx),
      Way::Later(_) | Way::Blocks(_) | Way::Events { .. } => return Err(nobody()),
    };
    if let Some(cause) = answer.as_ref().err().and_then(Failure::cause) {
      report(resolver, cx.context(), *name, cause);
    }
    answer
  }

  /// Whether the field of this number needs nothing but its parent.
  #[cfg(feature = "graphql")]
  pub(crate) fn is_off_parent(&self, number: u32) -> bool {
    matches!(self.field(number), Some((_, field)) if matches!(field.way, Way::Off(_)))
  }

  /// Reads such a field off `parent`. `None` where it is no such field, or fails:
  /// [`read`](Self::read) has the failure, and reports it.
  #[cfg(feature = "graphql")]
  #[inline]
  pub(crate) fn off_parent(&self, number: u32, parent: &Object<K>) -> Option<Value<K>> {
    let (_, field) = self.field(number)?;
    match &field.way {
      Way::Off(answer) => answer(parent).ok(),
      _ => None,
    }
  }

  /// Asks for a whole level.
  pub(crate) fn call(&self, number: u32, call: Call<R, K>) -> Option<Boxed<'static, Done<K>, K>> {
    match self.field(number)? {
      (
        name,
        Field {
          way: Way::Later(level) | Way::Blocks(level),
          ..
        },
      ) => Some(level(*name, call)),
      _ => None,
    }
  }

  /// Opens the source of a subscription's root field.
  pub(crate) fn open(&self, number: u32, call: Call<R, K>) -> Option<Boxed<'static, Opened<K>, K>> {
    match self.field(number)? {
      (
        name,
        Field {
          way: Way::Events { open, .. },
          ..
        },
      ) => Some(open(*name, call)),
      _ => None,
    }
  }

  /// The name of the field of this number.
  #[cfg(feature = "graphql")]
  pub(crate) fn name(&self, number: u32) -> Option<Name> {
    self.field(number).map(|&(name, _)| name)
  }
}
