//! The two kinds of program: the values and futures of one move between threads, and those of the
//! other stay on theirs.

use core::{
  any::Any,
  fmt,
  pin::Pin,
  task::{Context, Poll},
};
use std::{boxed::Box, rc::Rc, sync::Arc};

use futures_util::Stream;
use sealed::{TOKEN, Token};

use crate::{
  Cx, Failure, Fields, Object, Resolver, Value,
  table::{Call, Name, Read},
};

#[cfg(test)]
mod tests;

pub(crate) mod sealed {
  //! What keeps the traits of this crate to its two kinds.

  /// What a kind is, and nothing else.
  pub trait Sealed {}

  impl Sealed for super::Shared {}
  impl Sealed for super::Local {}

  /// An argument of each function that this crate alone calls. Nobody else can name its type, so
  /// nobody else can implement a trait that has such a function.
  pub struct Token(());

  /// The one that this crate gives.
  pub(crate) const TOKEN: Token = Token(());
}

/// What a program does with its values and its futures: [`Shared`] or [`Local`], and no third.
pub trait Kind: sealed::Sealed + Copy + fmt::Debug + 'static {
  /// Keeps a value alive, whatever its type.
  #[doc(hidden)]
  type Owner: Clone + 'static;

  /// Any value that a program of this kind can hold.
  #[doc(hidden)]
  type Any: ?Sized + 'static;

  /// A future in a box.
  #[doc(hidden)]
  type Dyn<'f, T>: Future<Output = T> + Unpin;

  /// A stream in a box.
  #[doc(hidden)]
  type Stream<'s, T>: Stream<Item = T> + Unpin;

  /// What reads a value off one parent.
  #[doc(hidden)]
  type OffParent: ?Sized + for<'c> Fn(&'c Object<Self>) -> Result<Value<Self>, Failure>;

  /// What answers one parent at once.
  #[doc(hidden)]
  type AtOnce<R: Resolver>: ?Sized
    + for<'c> Fn(
      &'c R,
      &'c Object<Self>,
      &'c Fields<Self>,
      &'c mut Read<Self>,
      Cx<'c, R>,
    ) -> Result<Value<Self>, Failure>;

  /// What answers a call by a future of `T`.
  #[doc(hidden)]
  type Calls<R: Resolver, T: 'static>: ?Sized + Fn(Name, Call<R, Self>) -> Boxed<'static, T, Self>;

  /// The same value, without what the kind knows of it.
  #[doc(hidden)]
  fn plain(value: &Self::Any) -> &dyn Any;
}

/// Values and futures move between threads: a server whose tasks run where there is room.
///
/// A program is of this kind if nobody says otherwise.
#[derive(Clone, Copy, Debug)]
pub struct Shared;

/// Values and futures stay on one thread, and may hold an `Rc` or a `RefCell`: a server with a
/// program of its own on each core, and a program that blocks.
#[derive(Clone, Copy, Debug)]
pub struct Local;

impl Kind for Shared {
  type Owner = Arc<dyn Any + Send + Sync>;
  type Any = dyn Any + Send + Sync;
  type Dyn<'f, T> = Pin<Box<dyn Future<Output = T> + Send + 'f>>;
  type Stream<'s, T> = Pin<Box<dyn Stream<Item = T> + Send + 's>>;
  type OffParent = dyn for<'c> Fn(&'c Object<Self>) -> Result<Value<Self>, Failure> + Send + Sync;
  type AtOnce<R: Resolver> = dyn for<'c> Fn(
      &'c R,
      &'c Object<Self>,
      &'c Fields<Self>,
      &'c mut Read<Self>,
      Cx<'c, R>,
    ) -> Result<Value<Self>, Failure>
    + Send
    + Sync;
  type Calls<R: Resolver, T: 'static> =
    dyn Fn(Name, Call<R, Self>) -> Boxed<'static, T, Self> + Send + Sync;

  fn plain(value: &Self::Any) -> &dyn Any {
    value
  }
}

impl Kind for Local {
  type Owner = Rc<dyn Any>;
  type Any = dyn Any;
  type Dyn<'f, T> = Pin<Box<dyn Future<Output = T> + 'f>>;
  type Stream<'s, T> = Pin<Box<dyn Stream<Item = T> + 's>>;
  type OffParent = dyn for<'c> Fn(&'c Object<Self>) -> Result<Value<Self>, Failure>;
  type AtOnce<R: Resolver> = dyn for<'c> Fn(
    &'c R,
    &'c Object<Self>,
    &'c Fields<Self>,
    &'c mut Read<Self>,
    Cx<'c, R>,
  ) -> Result<Value<Self>, Failure>;
  type Calls<R: Resolver, T: 'static> = dyn Fn(Name, Call<R, Self>) -> Boxed<'static, T, Self>;

  fn plain(value: &Self::Any) -> &dyn Any {
    value
  }
}

/// A future in a box, as the kind of its program asks: one that can go to another thread, or any.
///
/// [`pin`] makes one. It is a type of its own and no projection of the kind, so rustc infers the
/// kind through it.
#[must_use = "a future does nothing until it is awaited"]
pub struct Boxed<'f, T, K: Kind = Shared>(K::Dyn<'f, T>);

impl<T, K: Kind> Future for Boxed<'_, T, K> {
  type Output = T;

  fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
    Pin::new(&mut self.0).poll(cx)
  }
}

impl<T, K: Kind> fmt::Debug for Boxed<'_, T, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Boxed").finish_non_exhaustive()
  }
}

/// A kind of program that can run the future `F`. There is nothing to implement: a [`Shared`]
/// program runs what is `Send`, and a [`Local`] one runs all.
pub trait Boxes<'f, F: Future>: Kind {
  /// Puts `future` into a box.
  #[doc(hidden)]
  fn boxed(future: F, _: Token) -> Self::Dyn<'f, F::Output>;
}

impl<'f, F: Future + Send + 'f> Boxes<'f, F> for Shared {
  fn boxed(future: F, _: Token) -> Self::Dyn<'f, F::Output> {
    Box::pin(future)
  }
}

impl<'f, F: Future + 'f> Boxes<'f, F> for Local {
  fn boxed(future: F, _: Token) -> Self::Dyn<'f, F::Output> {
    Box::pin(future)
  }
}

/// Puts `future` into a box, as `Box::pin` does, for the kind that the box is wanted by.
pub fn pin<'f, F: Future, K: Boxes<'f, F>>(future: F) -> Boxed<'f, F::Output, K> {
  Boxed(K::boxed(future, TOKEN))
}

/// The events of a subscription, one after another, in a box: `futures`' own `BoxStream` in a
/// [`Shared`] program and its `LocalBoxStream` in a [`Local`] one. So `StreamExt` makes one of any
/// stream, by `boxed` or by `boxed_local`, and `TryStreamExt::map_err` says what its error means.
///
/// It owns what it needs. The first `Err` in it is its last item: a client reads it, and the
/// subscription is over.
///
/// [`source`](crate::source) takes any stream, so this is a name for a signature and nothing more.
pub type Source<T, E = Failure, K = Shared> = <K as Kind>::Stream<'static, Result<T, E>>;
