//! What a GraphQL server answers.

use core::fmt;
use std::{string::String, vec::Vec};

use serde::{
  Deserialize, Deserializer,
  de::{self, IgnoredAny},
};

/// The answer of a GraphQL server to one request, and one event of a subscription:
/// `{"data", "errors", "extensions"}`.
///
/// **An answer can have both,** data and errors: a field that fails is a null, and an error says
/// which. [`into_result`](Self::into_result) takes the data where nothing failed, and the parts are
/// there for who wants what came. JSON with neither is no answer, and reading it is an error.
///
/// `E` is the type of what a server adds under `extensions`, here and in an error. It is passed over
/// unless it is named.
///
/// ```
/// use morandi_client::Response;
///
/// let answer: Response<u8> = serde_json::from_str(r#"{"data":1}"#).unwrap();
/// assert_eq!(answer.into_result(), Ok(1));
///
/// let answer: Response<u8> =
///   serde_json::from_str(r#"{"data":null,"errors":[{"message":"no","path":["a",0]}]}"#).unwrap();
/// assert_eq!(answer.data(), None);
/// assert!(answer.was_executed());
/// assert_eq!(answer.errors()[0].to_string(), "a.0: no");
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Response<T, E = IgnoredAny> {
  data: Option<T>,
  executed: bool,
  errors: Vec<Error<E>>,
  extensions: Option<E>,
}

impl<'de, T: Deserialize<'de>, E: Deserialize<'de>> Deserialize<'de> for Response<T, E> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    let parts: Parts<T, E> = crate::object(deserializer)?;
    Self::try_from(parts).map_err(de::Error::custom)
  }
}

/// The parts of an answer as they come.
#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>, E: Deserialize<'de>"))]
struct Parts<T, E> {
  #[serde(default = "nothing", deserialize_with = "present")]
  data: Option<Option<T>>,
  #[serde(default, deserialize_with = "list")]
  errors: Vec<Error<E>>,
  #[serde(default = "nothing")]
  extensions: Option<E>,
}

/// serde asks `T: Default` of a field with a bare `default`.
fn nothing<T>() -> Option<T> {
  None
}

/// Reads a present `data` member, keeping a null apart from its absence.
fn present<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
  from: D,
) -> Result<Option<Option<T>>, D::Error> {
  Option::deserialize(from).map(Some)
}

/// Reads a list, and a null as an empty one.
fn list<'de, T: Deserialize<'de>, D: Deserializer<'de>>(from: D) -> Result<Vec<T>, D::Error> {
  Option::deserialize(from).map(Option::unwrap_or_default)
}

/// Why an answer is none.
struct Neither;

impl fmt::Display for Neither {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("an answer of a GraphQL server has `data`, or `errors` that say why it has none")
  }
}

impl<T, E> TryFrom<Parts<T, E>> for Response<T, E> {
  type Error = Neither;

  fn try_from(parts: Parts<T, E>) -> Result<Self, Neither> {
    let Parts {
      data,
      errors,
      extensions,
    } = parts;
    let executed = data.is_some();
    let data = data.flatten();
    if data.is_none() && errors.is_empty() {
      return Err(Neither);
    }
    Ok(Self {
      data,
      executed,
      errors,
      extensions,
    })
  }
}

impl<T, E> Response<T, E> {
  /// The data; `None` where the request failed as a whole.
  pub const fn data(&self) -> Option<&T> {
    self.data.as_ref()
  }

  /// Whether the server executed the request: `true` where the member `data` stood in the answer,
  /// also as a null.
  ///
  /// Where this is `false`, nothing was executed and the request may be sent again.
  pub const fn was_executed(&self) -> bool {
    self.executed
  }

  /// Takes the data, whatever failed beside it.
  pub fn into_data(self) -> Option<T> {
    self.data
  }

  /// What failed.
  pub const fn errors(&self) -> &[Error<E>] {
    self.errors.as_slice()
  }

  /// What the server adds.
  pub const fn extensions(&self) -> Option<&E> {
    self.extensions.as_ref()
  }

  /// Takes the data where nothing failed.
  ///
  /// # Errors
  ///
  /// The answer itself where something did, with the data that came all the same.
  pub fn into_result(self) -> Result<T, Self> {
    match self {
      Self {
        data: Some(data),
        errors,
        ..
      } if errors.is_empty() => Ok(data),
      answer => Err(answer),
    }
  }
}

/// One error of an answer.
#[derive(Clone, Debug, PartialEq)]
pub struct Error<E = IgnoredAny> {
  message: String,
  locations: Vec<Location>,
  path: Vec<PathSegment>,
  extensions: Option<E>,
}

#[derive(Deserialize)]
#[serde(bound(deserialize = "E: Deserialize<'de>"))]
struct ErrorParts<E> {
  message: String,
  #[serde(default, deserialize_with = "list")]
  locations: Vec<Location>,
  #[serde(default, deserialize_with = "list")]
  path: Vec<PathSegment>,
  #[serde(default = "nothing")]
  extensions: Option<E>,
}

impl<'de, E: Deserialize<'de>> Deserialize<'de> for Error<E> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    let ErrorParts {
      message,
      locations,
      path,
      extensions,
    } = crate::object(deserializer)?;
    Ok(Self {
      message,
      locations,
      path,
      extensions,
    })
  }
}

impl<E> Error<E> {
  /// What went wrong, in the server's words.
  pub const fn message(&self) -> &str {
    self.message.as_str()
  }

  /// Where in the text of the request.
  pub const fn locations(&self) -> &[Location] {
    self.locations.as_slice()
  }

  /// Where in the answer: keys, and places in lists. Empty where the request failed as a whole.
  pub const fn path(&self) -> &[PathSegment] {
    self.path.as_slice()
  }

  /// What the server adds.
  pub const fn extensions(&self) -> Option<&E> {
    self.extensions.as_ref()
  }
}

/// The path, if there is one, and the message: `products.items.0.name: ...`.
impl<E> fmt::Display for Error<E> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    for (at, segment) in self.path.iter().enumerate() {
      if at > 0 {
        f.write_str(".")?;
      }
      fmt::Display::fmt(segment, f)?;
    }
    if !self.path.is_empty() {
      f.write_str(": ")?;
    }
    f.write_str(&self.message)
  }
}

impl<E: fmt::Debug> core::error::Error for Error<E> {}

/// A place in the text of a request, both counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
  line: u32,
  column: u32,
}

#[derive(Deserialize)]
struct LocationParts {
  line: u32,
  column: u32,
}

impl<'de> Deserialize<'de> for Location {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    let LocationParts { line, column } = crate::object(deserializer)?;
    Ok(Self { line, column })
  }
}

impl Location {
  /// The line.
  pub const fn line(self) -> u32 {
    self.line
  }

  /// The column.
  pub const fn column(self) -> u32 {
    self.column
  }
}

/// One step on the way to a field of an answer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(untagged)]
pub enum PathSegment {
  /// A place in a list, from 0.
  Index(u64),
  /// The key of a field: its alias, or its name.
  Key(String),
}

impl fmt::Display for PathSegment {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Index(index) => fmt::Display::fmt(index, f),
      Self::Key(key) => f.write_str(key),
    }
  }
}
