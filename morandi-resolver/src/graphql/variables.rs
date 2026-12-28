//! What a caller gives for the variables of an operation, as the coercion reads it.

use std::{string::String, vec::Vec};

use morandi_proto::{
  coerce::{Input, InputKind},
  json::{self, DEFAULT_MAX_DEPTH, ReadError, Tape},
};
use packvec_0_3::format_utf8bytes;

use crate::Utf8Bytes;

#[cfg(test)]
mod tests;

/// A value for a variable of an operation, which [`Operation::with`](super::Operation::with) takes.
///
/// It is made of what Rust has: `true`, `3`, `1.5`, `"tea"`, a list of any of these, and an `Option`,
/// whose `None` is [`NULL`](Self::NULL). [`object`](Self::object) makes an input object. A value of an
/// enum is given by its name.
///
/// What becomes of it is the schema's to say, as it is for what a client sends: a whole number may be
/// an `ID` or a `Float`, and one value a list.
///
/// ```
/// use morandi_resolver::graphql::Variable;
///
/// let values: [Variable; 6] = [
///   "tea".into(),
///   3.into(),
///   1.5.into(),
///   Variable::NULL,
///   ["a", "b"].into(),
///   Variable::object([("min", 3.into()), ("of", "tea".into())]),
/// ];
/// assert_eq!(values.len(), 6);
/// ```
#[derive(Clone, Debug)]
pub struct Variable(Form);

#[derive(Clone, Debug)]
enum Form {
  Null,
  Bool(bool),
  /// A number, by its digits: the coercion reads those, of whatever type the number was.
  Number(Utf8Bytes),
  Text(Utf8Bytes),
  List(Vec<Variable>),
  Object(Vec<(Utf8Bytes, Variable)>),
}

impl Variable {
  /// `null`, which is not the same as a variable that nobody gives.
  pub const NULL: Self = Self(Form::Null);

  /// An input object of these fields. Where two have one name, the request is refused for an input
  /// object; a scalar of the schema's own is given both.
  pub fn object<N: AsRef<str>>(fields: impl IntoIterator<Item = (N, Self)>) -> Self {
    let fields = fields.into_iter();
    let fields = fields.map(|(name, value)| (Utf8Bytes::copy_from_str(name.as_ref()), value));
    Self(Form::Object(fields.collect()))
  }
}

impl From<bool> for Variable {
  fn from(value: bool) -> Self {
    Self(Form::Bool(value))
  }
}

macro_rules! whole_numbers {
  ($($number:ty),+) => {
    $(impl From<$number> for Variable {
      fn from(value: $number) -> Self {
        Self(Form::Number(format_utf8bytes!("{value}")))
      }
    })+
  };
}

whole_numbers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

/// One that is not finite is a value of no type, and the request is refused.
impl From<f64> for Variable {
  fn from(value: f64) -> Self {
    // With an exponent it has 24 bytes at most, and as few digits as give the same number again.
    Self(Form::Number(format_utf8bytes!("{value:e}")))
  }
}

impl From<&str> for Variable {
  fn from(value: &str) -> Self {
    Self(Form::Text(Utf8Bytes::copy_from_str(value)))
  }
}

impl From<String> for Variable {
  fn from(value: String) -> Self {
    Self(Form::Text(value.into()))
  }
}

impl From<Utf8Bytes> for Variable {
  fn from(value: Utf8Bytes) -> Self {
    Self(Form::Text(value))
  }
}

impl<T: Into<Self>> From<Option<T>> for Variable {
  fn from(value: Option<T>) -> Self {
    value.map_or(Self::NULL, Into::into)
  }
}

impl<T: Into<Self>> From<Vec<T>> for Variable {
  fn from(items: Vec<T>) -> Self {
    Self(Form::List(items.into_iter().map(Into::into).collect()))
  }
}

impl<T: Into<Self>, const N: usize> From<[T; N]> for Variable {
  fn from(items: [T; N]) -> Self {
    Self(Form::List(items.into_iter().map(Into::into).collect()))
  }
}

/// All that a caller has given for the variables of one operation.
#[derive(Clone, Debug)]
pub(super) struct Variables {
  /// What was given by name, each once.
  named: Vec<(Utf8Bytes, Variable)>,
  /// The JSON that was given beside them, or why it cannot be read.
  json: Result<Option<Tape>, ReadError>,
}

impl Variables {
  pub(super) const fn new() -> Self {
    Self {
      named: Vec::new(),
      json: Ok(None),
    }
  }

  /// Gives `value` for `name`, in the place of what it had.
  pub(super) fn give(&mut self, name: &str, value: Variable) {
    match self.named.iter_mut().find(|(given, _)| **given == *name) {
      Some((_, given)) => *given = value,
      None => self.named.push((Utf8Bytes::copy_from_str(name), value)),
    }
  }

  /// Gives the JSON object `text`, in the place of the JSON before it.
  pub(super) fn read(&mut self, text: &str) {
    self.json = json::read(text, DEFAULT_MAX_DEPTH).map(Some);
  }

  /// Gives JSON that was read already.
  pub(super) fn give_tape(&mut self, tape: Tape) {
    self.json = Ok(Some(tape));
  }

  /// The names that were given one by one.
  pub(super) fn names(&self) -> impl Iterator<Item = &str> {
    self.named.iter().map(|(name, _)| &**name)
  }

  /// All of it as one object.
  pub(super) fn given(&self) -> Result<Given<'_>, ReadError> {
    let json = self.json.as_ref().map_err(|error| *error)?;
    Ok(Given::All(&self.named, json.as_ref().map(Tape::root)))
  }
}

/// What a caller has given, as the coercion walks it.
#[derive(Clone)]
pub(super) enum Given<'v> {
  /// The object of all variables: what was given by name, and then what the JSON has beside that.
  All(&'v [(Utf8Bytes, Variable)], Option<json::Value<'v>>),
  One(&'v Variable),
  /// It is read as the server reads it.
  Json(json::Value<'v>),
}

impl Input for Given<'_> {
  fn kind(&self) -> InputKind {
    match self {
      // JSON that is no object is refused as it is over HTTP, whatever stands beside it.
      Self::All(_, Some(json)) if !json.is_null() => json.kind(),
      Self::All(..) => InputKind::Object,
      Self::One(Variable(form)) => match form {
        Form::Null => InputKind::Null,
        Form::Bool(_) => InputKind::Bool,
        Form::Number(_) => InputKind::Number,
        Form::Text(_) => InputKind::String,
        Form::List(_) => InputKind::List,
        Form::Object(_) => InputKind::Object,
      },
      Self::Json(json) => json.kind(),
    }
  }

  fn as_bool(&self) -> Option<bool> {
    match self {
      Self::One(Variable(Form::Bool(value))) => Some(*value),
      Self::Json(json) => json.as_bool(),
      _ => None,
    }
  }

  fn as_number(&self) -> Option<&str> {
    match self {
      Self::One(Variable(Form::Number(digits))) => Some(digits),
      Self::Json(json) => json.as_number(),
      _ => None,
    }
  }

  fn as_str(&self) -> Option<&str> {
    match self {
      Self::One(Variable(Form::Text(text))) => Some(text),
      Self::Json(json) => json.as_str(),
      _ => None,
    }
  }

  fn elements(&self) -> Option<impl Iterator<Item = Self> + '_> {
    let (own, json) = match self {
      Self::One(Variable(Form::List(items))) => (&**items, None),
      Self::Json(json::Value::Array(items)) => (&[][..], Some(items.clone())),
      _ => return None,
    };
    let own = own.iter().map(Self::One);
    Some(own.chain(json.into_iter().flatten().map(Self::Json)))
  }

  fn members(&self) -> Option<impl Iterator<Item = (&str, Self)> + '_> {
    let (own, json) = match self {
      Self::All(named, Some(json::Value::Object(members))) => (*named, Some(members.clone())),
      Self::All(named, _) => (*named, None),
      Self::One(Variable(Form::Object(fields))) => (&**fields, None),
      Self::Json(json::Value::Object(members)) => (&[][..], Some(members.clone())),
      _ => return None,
    };
    let is_new = move |name: &str| own.iter().all(|(given, _)| **given != *name);
    let json = json.into_iter().flatten();
    let json = json.filter(move |(name, _)| is_new(name));
    let own = own.iter().map(|(name, value)| (&**name, Self::One(value)));
    Some(own.chain(json.map(|(name, value)| (name, Self::Json(value)))))
  }
}
