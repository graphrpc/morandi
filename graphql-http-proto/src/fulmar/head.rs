//! `OwnedHead` retention: a request head kept past the call that read it.

use ::fulmar::proto::h1::{FieldsIter, HeadView, OwnedHead};

use self::fields::{Fields, Records};

mod fields;

/// A request head kept past the call that read it.
///
/// An exchange keeps one, and the application is handed one with each authentication request, each
/// operation's context and each download. It copies the head block once, when the exchange's head is
/// read, so it outlives the connection's input buffer, and finds its field lines in the same step, so
/// that a question about a field does not have to read the block again.
///
/// `Debug` prints the method and the path and never a field value, since a request head carries
/// `Authorization` and `Cookie`. The query is not printed either: it can carry a credential.
pub struct RequestHead {
  inner: OwnedHead,
  /// `None` when there was no memory for them. Then each question walks the block, and has the same
  /// answer.
  fields: Option<Fields>,
}

impl RequestHead {
  /// Copies `view`'s head block.
  pub(crate) fn keep(view: &HeadView<'_>) -> Self {
    Self {
      inner: OwnedHead::from(*view),
      fields: Fields::of(view),
    }
  }

  /// The head as a view, for the upgrade and for preconditions.
  pub(crate) fn view(&self) -> HeadView<'_> {
    self.inner.view()
  }

  /// The first value of the field `name`, matched ASCII case-insensitively.
  pub fn header(&self, name: &str) -> Option<&[u8]> {
    self
      .lines()
      .find_map(|(field, value)| field.eq_ignore_ascii_case(name.as_bytes()).then_some(value))
  }

  /// Every value of the field `name`, in arrival order, matched ASCII case-insensitively.
  pub fn headers<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a [u8]> + 'a {
    self.lines().filter_map(move |(field, value)| {
      field.eq_ignore_ascii_case(name.as_bytes()).then_some(value)
    })
  }

  /// Every field line's name and value, in arrival order.
  fn lines(&self) -> Lines<'_> {
    match &self.fields {
      Some(fields) => Lines::Found(fields.iter()),
      None => Lines::Walked(self.inner.view().headers()),
    }
  }

  /// The request method, case-sensitive as sent.
  ///
  /// Empty if the head were not a request's, which a head this crate keeps never is.
  pub fn method(&self) -> &str {
    self
      .inner
      .view()
      .request_line()
      .map_or("", |line| line.method)
  }

  /// The request-target's path and query, as sent.
  ///
  /// `None` for asterisk-form (`OPTIONS *`) and authority-form targets. `Some("")` for an
  /// absolute-form target with no path (`http://h`), which routes as `/` (RFC 9110 §4.2.3).
  pub fn path_and_query(&self) -> Option<&str> {
    self
      .inner
      .view()
      .request_line()
      .and_then(|line| line.target.path_and_query())
  }
}

impl Clone for RequestHead {
  fn clone(&self) -> Self {
    Self::keep(&self.view())
  }
}

impl core::fmt::Debug for RequestHead {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    let path = self
      .path_and_query()
      .map(|target| target.split_once('?').map_or(target, |(path, _)| path));
    f.debug_struct("RequestHead")
      .field("method", &self.method())
      .field("path", &path)
      .finish_non_exhaustive()
  }
}

/// The field lines of a [`RequestHead`].
enum Lines<'a> {
  /// As they were found when the head was kept.
  Found(Records<'a>),
  /// Found now, by a walk of the block.
  Walked(FieldsIter<'a>),
}

impl<'a> Iterator for Lines<'a> {
  type Item = (&'a [u8], &'a [u8]);

  #[inline]
  fn next(&mut self) -> Option<Self::Item> {
    match self {
      Self::Found(records) => records.next(),
      Self::Walked(fields) => fields.next().map(|(name, value)| (name.as_bytes(), value)),
    }
  }
}

#[cfg(all(test, feature = "std"))]
mod tests;
