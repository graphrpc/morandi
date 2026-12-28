//! The request errors of one step, listed as they are found.

use core::{fmt, ops::ControlFlow};
use std::string::String;

use morandi_compiler::schema::diagnostic::Diagnose;
use morandi_parser::layer::Report;

use super::{RequestError, RequestErrorResult};
use crate::{Limits, StartError};

#[cfg(all(test, feature = "std"))]
mod tests;

/// The request errors that one step of a request finds, in the order that it finds them.
///
/// It is for a driver that parses and validates a document before it opens an operation. It lists
/// as many errors as its [`Limits`] admit, and asks its step to stop once it is full. An error that
/// is too long for them says as much as fits, and one that points at too many places points at its
/// first.
///
/// It is a [`Report`], so a parse fills it. A validator's sink hands each finding to
/// [`list`](Self::list).
pub struct RequestErrors<'l, V> {
  limits: &'l Limits,
  listed: Option<RequestErrorResult<V>>,
}

impl<'l, V> RequestErrors<'l, V> {
  /// A list without an error, under `limits`.
  pub const fn new(limits: &'l Limits) -> Self {
    Self {
      limits,
      listed: None,
    }
  }

  /// Lists `diagnostic`. [`Break`](ControlFlow::Break) once there is no room for another.
  pub fn list<D>(&mut self, diagnostic: &D) -> ControlFlow<()>
  where
    D: Diagnose + ?Sized,
  {
    let Some(error) = request_error(self.limits, diagnostic) else {
      return ControlFlow::Continue(());
    };
    let Some(listed) = &mut self.listed else {
      self.listed = RequestErrorResult::from_driver(self.limits, error).ok();
      return ControlFlow::Continue(());
    };
    match listed.push(error) {
      Ok(()) => ControlFlow::Continue(()),
      Err(_) => ControlFlow::Break(()),
    }
  }

  /// The errors that were listed, or one that says `otherwise` where none was.
  pub fn finish(self, otherwise: &str) -> RequestErrorResult<V> {
    match self.listed {
      Some(listed) => listed,
      None => RequestErrorResult::from_message(self.limits, format_args!("{otherwise}")),
    }
  }
}

impl<E, V> Report<E> for RequestErrors<'_, V>
where
  E: Diagnose + ?Sized,
{
  fn error(&mut self, error: &E) -> ControlFlow<()> {
    self.list(error)
  }
}

impl<V> fmt::Debug for RequestErrors<'_, V> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("RequestErrors")
      .field("listed", &self.listed)
      .finish_non_exhaustive()
  }
}

impl<V> RequestErrorResult<V> {
  /// One request error under `limits` that says `message`, or as much of it as they admit.
  pub fn from_message(limits: &Limits, message: fmt::Arguments<'_>) -> Self {
    RequestError::new(limits, &clip(limits, message), &[])
      .ok()
      .and_then(|error| Self::from_driver(limits, error).ok())
      // A clipped message with no location is over no limit, so this is not reached. It keeps the
      // answer a refusal without a path that panics.
      .unwrap_or_else(|| Self::new(limits, StartError::NoOperation))
  }
}

/// `diagnostic` as one request error under `limits`.
///
/// One that quotes a name too long for the limits, or points at more places than they admit, says
/// as much as fits and points at its first place.
fn request_error<V, D>(limits: &Limits, diagnostic: &D) -> Option<RequestError<V>>
where
  D: Diagnose + ?Sized,
{
  if let Ok(error) = RequestError::from_diagnose(limits, diagnostic) {
    return Some(error);
  }
  let message = clip(limits, format_args!("{diagnostic}"));
  RequestError::new(limits, &message, diagnostic.primary().span().as_slice()).ok()
}

/// As much of `message` as one request error may carry under `limits`, cut between two characters.
fn clip(limits: &Limits, message: fmt::Arguments<'_>) -> String {
  struct Clipped {
    kept: String,
    room: usize,
  }

  impl fmt::Write for Clipped {
    fn write_str(&mut self, s: &str) -> fmt::Result {
      let fits = s
        .get(..s.floor_char_boundary(self.room))
        .unwrap_or_default();
      self.kept.push_str(fits);
      self.room = self.room.saturating_sub(fits.len());
      if fits.len() == s.len() {
        Ok(())
      } else {
        Err(fmt::Error)
      }
    }
  }

  let room = limits.max_request_error_message_bytes().get();
  let mut clipped = Clipped {
    kept: String::new(),
    room: usize::try_from(room).unwrap_or(usize::MAX),
  };
  // An error is the end of the room, which stops the rendering there.
  let _ = fmt::write(&mut clipped, message);
  clipped.kept
}
