//! What goes wrong, and what a client reads of it.

use core::{convert::Infallible, error::Error, fmt};
use std::{
  boxed::Box,
  string::{String, ToString as _},
  sync::Arc,
};

use crate::{Utf8Bytes, caught::dropped};

#[cfg(test)]
mod tests;

/// Why a field has no value.
///
/// **A client reads its message, and the client's program its code.** An application states both, and
/// a transport sends nothing else of a failure. No error becomes one by itself, so the text of a
/// database reaches nobody by accident. What a client is not to read is given to
/// [`internal`](Self::internal).
///
/// ```
/// use morandi_resolver::Failure;
///
/// enum Problem {
///   Disk(std::io::Error),
///   NoSuchProduct,
/// }
///
/// impl From<Problem> for Failure {
///   fn from(problem: Problem) -> Self {
///     match problem {
///       Problem::Disk(error) => Failure::internal(error),
///       Problem::NoSuchProduct => Failure::new("there is no such product").with_code("NOT_FOUND"),
///     }
///   }
/// }
/// ```
///
/// A clone is a count, so the error of a whole level costs no more than that of one parent.
#[derive(Clone)]
pub struct Failure(Arc<Inner>);

#[derive(Clone)]
struct Inner {
  message: Utf8Bytes,
  code: Option<Utf8Bytes>,
  cause: Cause,
}

/// What the application gave, if it gave anything. Its destructor is the application's code, and may
/// panic where the last clone of a failure goes: in the middle of an answer, or of a row beside it.
/// That ends here, and changes nothing of what a client reads.
#[derive(Clone, Default)]
struct Cause(Option<Arc<dyn Error + Send + Sync>>);

impl Drop for Cause {
  fn drop(&mut self) {
    if let Some(cause) = self.0.take() {
      dropped(cause);
    }
  }
}

/// What an error says, and what its sources say.
#[derive(Debug)]
struct Told {
  says: String,
  source: Option<Box<Self>>,
}

impl Told {
  /// `error` with its sources, as many as are left of `most`: an error can be its own source.
  fn of(error: &(dyn Error + '_), most: u32) -> Self {
    let left = most.saturating_sub(1);
    let source = error.source().filter(|_| left > 0);
    Self {
      says: error.to_string(),
      source: source.map(|source| Box::new(Self::of(source, left))),
    }
  }
}

impl fmt::Display for Told {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.says)
  }
}

impl Error for Told {
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    let source = self.source.as_deref()?;
    Some(source)
  }
}

impl Failure {
  /// A failure of which a client reads `message`.
  pub fn new(message: impl Into<Utf8Bytes>) -> Self {
    Self(Arc::new(Inner {
      message: message.into(),
      code: None,
      cause: Cause::default(),
    }))
  }

  /// A failure of which a client reads "internal error", and where it stands if a reader answered it
  /// (as `` `after`: internal error ``). Nothing of `cause` is read by a client:
  /// [`Resolver::report`](crate::Resolver::report) is given `cause`.
  ///
  /// A `Failure` goes to any thread, and so does what is given here. One that stays on its own, as
  /// an error with an `Rc` in it does, is given to [`internal_text`](Self::internal_text).
  pub fn internal(cause: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
    let mut failure = Self::unknown();
    Arc::make_mut(&mut failure.0).cause = Cause(Some(cause.into().into()));
    failure
  }

  /// The same for an error of any type. It may stay on its thread, as one of a
  /// [`Local`](crate::Local) program does, and it may borrow.
  ///
  /// It is kept by what it says: [`Resolver::report`](crate::Resolver::report) is given an error with
  /// its text, whose sources have the texts of its own, up to thirty-two in all.
  ///
  /// ```
  /// use std::rc::Rc;
  ///
  /// use morandi_resolver::Failure;
  ///
  /// #[derive(Debug)]
  /// struct Torn(Rc<str>);
  ///
  /// impl std::fmt::Display for Torn {
  ///   fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
  ///     write!(f, "the disk at {} is gone", self.0)
  ///   }
  /// }
  ///
  /// impl std::error::Error for Torn {}
  ///
  /// let failure = Failure::internal_text(&Torn("/var/shop".into()));
  /// assert_eq!(failure.message(), "internal error");
  /// assert_eq!(failure.cause().unwrap().to_string(), "the disk at /var/shop is gone");
  /// ```
  pub fn internal_text(cause: &(dyn Error + '_)) -> Self {
    Self::internal(Told::of(cause, 32))
  }

  /// An internal error of which nobody knows more.
  pub(crate) fn unknown() -> Self {
    Self::new("internal error")
  }

  /// The same, about what stands at `place` of an input: an argument, a field, or an item of a list.
  /// A reader of a container of your own says by it which item is wrong.
  #[must_use]
  pub fn at(mut self, place: impl fmt::Display) -> Self {
    let inner = Arc::make_mut(&mut self.0);
    inner.message = std::format!("`{place}`: {}", inner.message.as_str()).into();
    self
  }

  /// The same with `code`, by which the program of a client tells it from others.
  #[must_use]
  pub fn with_code(mut self, code: impl Into<Utf8Bytes>) -> Self {
    Arc::make_mut(&mut self.0).code = Some(code.into());
    self
  }

  /// What a client reads.
  pub fn message(&self) -> &str {
    &self.0.message
  }

  /// What the program of a client reads.
  pub fn code(&self) -> Option<&str> {
    self.0.code.as_deref()
  }

  /// What was given to [`internal`](Self::internal). It is for a log, and a transport never sends it.
  pub fn cause(&self) -> Option<&(dyn Error + 'static)> {
    let cause = self.0.cause.0.as_deref()?;
    Some(cause)
  }
}

/// Prints what a client reads, and `..` where there is a cause: an answer that is printed may reach
/// a client.
impl fmt::Debug for Failure {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut shown = f.debug_struct("Failure");
    shown.field("message", &self.message());
    shown.field("code", &self.code());
    match self.cause() {
      Some(_) => shown.finish_non_exhaustive(),
      None => shown.finish(),
    }
  }
}

/// Prints what a client reads.
impl fmt::Display for Failure {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.message())
  }
}

impl Error for Failure {
  /// Its [`cause`](Failure::cause), for a log. A transport never sends it.
  fn source(&self) -> Option<&(dyn Error + 'static)> {
    self.cause()
  }
}

/// For resolvers that never fail: `type Error = Infallible`.
impl From<Infallible> for Failure {
  fn from(never: Infallible) -> Self {
    match never {}
  }
}
