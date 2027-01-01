//! What a text is made of.

use std::{borrow::Cow, boxed::Box, string::String};

use crate::{Presence, Utf8Bytes};

/// Whatever a [`Utf8Bytes`] is made of: what `new`, `set_x` and `with_x` of a generated type take
/// for a text.
///
/// ```
/// use morandi_resolver::{IntoText, Utf8Bytes};
///
/// struct Product {
///   id: Utf8Bytes,
/// }
///
/// impl Product {
///   fn new(id: impl IntoText) -> Self {
///     Self { id: id.into_text() }
///   }
/// }
///
/// let asked = String::from("tea");
/// let (of_a_slice, of_a_text) = (Product::new(&*asked), Product::new(asked));
/// assert_eq!(of_a_slice.id, of_a_text.id);
/// ```
///
/// A `&str` is copied. A `String` and a `Utf8Bytes` are taken over, and a `&Utf8Bytes` is shared.
///
/// A literal is a `&str` too, so `Product::new("tea")` copies it. Whoever wants it kept as it is passes
/// `Utf8Bytes::from_static("tea")`.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is no text",
  note = "a `&str`, a `String` and a `Utf8Bytes` are texts"
)]
pub trait IntoText {
  /// The text.
  fn into_text(self) -> Utf8Bytes;

  /// The text, for a member that tells one that is absent from `null`.
  fn into_present(self) -> Presence<Utf8Bytes>
  where
    Self: Sized,
  {
    Presence::Value(self.into_text())
  }
}

impl IntoText for Utf8Bytes {
  fn into_text(self) -> Utf8Bytes {
    self
  }
}

impl IntoText for &Utf8Bytes {
  fn into_text(self) -> Utf8Bytes {
    self.clone()
  }
}

impl IntoText for &str {
  fn into_text(self) -> Utf8Bytes {
    Utf8Bytes::copy_from_str(self)
  }
}

impl IntoText for String {
  fn into_text(self) -> Utf8Bytes {
    Utf8Bytes::from(self)
  }
}

impl IntoText for &String {
  fn into_text(self) -> Utf8Bytes {
    Utf8Bytes::copy_from_str(self)
  }
}

impl IntoText for Box<str> {
  fn into_text(self) -> Utf8Bytes {
    Utf8Bytes::from(String::from(self))
  }
}

impl IntoText for Cow<'_, str> {
  fn into_text(self) -> Utf8Bytes {
    match self {
      Cow::Borrowed(text) => text.into_text(),
      Cow::Owned(text) => text.into_text(),
    }
  }
}
