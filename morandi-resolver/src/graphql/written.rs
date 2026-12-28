//! What a client wrote, as the types that read it want it.

use std::{string::String, vec::Vec};

use morandi_proto::{
  ArgumentSourceRef, Arguments,
  coerce::{Build, Coerced, Input, InputKind, Literal, LiteralKind, Refusal, coerce_literal},
};
use morandi_compiler::schema::Schema;
use morandi_parser::lexer::{DecimalFloat, NORMALIZED_FLOAT_LEN, Sign, normalize_decimal_float};

use super::value::Datum;
use crate::{Failure, Fields, Items, Kind, Utf8Bytes, Written};

/// The methods of a [`Build`] that keep what they are given as a client wrote it.
macro_rules! writes {
  () => {
    fn null(&mut self) -> Datum<K> {
      Datum::Written(Written::Null)
    }

    fn int(&mut self, value: i32) -> Datum<K> {
      Datum::Written(Written::Int(value.into()))
    }

    fn float(&mut self, value: f64) -> Datum<K> {
      Datum::Written(Written::Float(value))
    }

    fn string(&mut self, text: &str) -> Datum<K> {
      Datum::Written(Written::Text(Utf8Bytes::copy_from_str(text)))
    }

    fn boolean(&mut self, value: bool) -> Datum<K> {
      Datum::Written(Written::Bool(value))
    }

    fn enum_value(&mut self, name: &str) -> Datum<K> {
      Datum::Written(Written::Enum(Utf8Bytes::copy_from_str(name)))
    }

    fn list(&mut self, items: Vec<Datum<K>>) -> Datum<K> {
      let items: Items<K> = items.into_iter().map(Datum::into_written).collect();
      Datum::Written(Written::List(items))
    }

    fn object(&mut self, fields: Vec<(&str, Datum<K>)>) -> Datum<K> {
      let field =
        |(name, value): (&str, Datum<K>)| (Utf8Bytes::copy_from_str(name), value.into_written());
      let fields: Fields<K> = fields.into_iter().map(field).collect();
      Datum::Written(Written::Object(fields))
    }
  };
}
pub(super) use writes;

/// Builds the arguments of a field, whose literals may name variables.
struct Reader<'v, K: Kind> {
  variables: &'v Coerced<Datum<K>>,
}

impl<K: Kind> Build for Reader<'_, K> {
  type Value = Datum<K>;

  writes!();

  /// An argument is written as a literal, so nobody calls this.
  fn custom_scalar(&mut self, _: &str, input: &impl Input) -> Result<Datum<K>, Refusal> {
    of_input(input).map(Datum::Written)
  }

  fn custom_scalar_literal(
    &mut self,
    _: &str,
    literal: &impl Literal,
  ) -> Result<Datum<K>, Refusal> {
    let variable = |name: &str| self.variables.get(name).cloned().map(Datum::into_written);
    of_literal(literal, &variable).map(Datum::Written)
  }
}

/// What a client wrote for the arguments of a field, coerced by `schema`: what the document says,
/// what the request gave for a variable, and the schema's default for what nobody wrote.
pub(crate) fn arguments<S, K>(
  schema: &Schema,
  arguments: Arguments<'_, S, Datum<K>>,
  variables: &Coerced<Datum<K>>,
) -> Result<Fields<K>, Failure>
where
  S: AsRef<[u8]> + 'static,
  K: Kind,
{
  let mut reader = Reader { variables };
  let one = |argument: morandi_proto::ArgumentRef<'_, S, Datum<K>>| {
    let (name, ty) = (argument.name(), argument.ty());
    let coerced = match argument.source() {
      ArgumentSourceRef::Literal(literal) => {
        coerce_literal(schema, ty, &*literal, variables, &mut reader)
      }
      ArgumentSourceRef::SchemaDefault(default) => {
        coerce_literal(schema, ty, &default.root(), variables, &mut reader)
      }
      // The request's variables are coerced when it is opened.
      ArgumentSourceRef::Variable(variable) => Ok(variable.value().clone()),
      // A source that is newer than this. Whoever adds one says here how it is read.
      _ => return Err(Failure::unknown()),
    };
    let coerced = coerced.map_err(|error| Failure::new(String::from(error.message())).at(name))?;
    Ok((Utf8Bytes::copy_from_str(name), coerced.into_written()))
  };
  arguments.iter().map(one).collect()
}

/// What a request gave for a scalar of the schema's own.
pub(super) fn of_input<K: Kind>(input: &impl Input) -> Result<Written<K>, Refusal> {
  Ok(match input.kind() {
    InputKind::Null => Written::Null,
    InputKind::Bool => Written::Bool(input.as_bool().unwrap_or_default()),
    InputKind::Number => number(input.as_number().unwrap_or_default())?,
    InputKind::String => text(input.as_str().unwrap_or_default()),
    InputKind::List => {
      let items = input.elements().into_iter().flatten();
      let items = items.map(|item| of_input(&item));
      Written::List(items.collect::<Result<_, _>>()?)
    }
    InputKind::Object => {
      let members = input.members().into_iter().flatten();
      let members = members.map(|(name, value)| Ok((name_of(name), of_input(&value)?)));
      Written::Object(members.collect::<Result<_, _>>()?)
    }
    // What a transport puts in the place of a file, and no transport is here.
    _ => return Err(Refusal::new("there is no file here")),
  })
}

/// What a document says for a scalar of the schema's own. `variable` answers what the request gave
/// for a variable, and `None` where it gave nothing.
pub(super) fn of_literal<K: Kind>(
  literal: &impl Literal,
  variable: &dyn Fn(&str) -> Option<Written<K>>,
) -> Result<Written<K>, Refusal> {
  Ok(match literal.kind() {
    LiteralKind::Null => Written::Null,
    LiteralKind::Boolean => Written::Bool(literal.as_bool().unwrap_or_default()),
    LiteralKind::Int => number(literal.as_int().unwrap_or_default())?,
    LiteralKind::Float => number(literal.as_float().unwrap_or_default())?,
    LiteralKind::String => text(&literal.as_str().unwrap_or_default()),
    LiteralKind::Enum => Written::Enum(name_of(literal.as_enum().unwrap_or_default())),
    LiteralKind::Variable => {
      let name = literal.as_variable().unwrap_or_default();
      variable(name).unwrap_or(Written::Null)
    }
    LiteralKind::List => {
      let items = literal.elements().into_iter().flatten();
      let items = items.map(|item| of_literal(&item, variable));
      Written::List(items.collect::<Result<_, _>>()?)
    }
    LiteralKind::Object => {
      // A field whose variable the request left out is left out too, and is no `null`.
      let is_there = |value: &_| match Literal::as_variable(value) {
        Some(name) => variable(name).is_some(),
        None => true,
      };
      let fields = literal.fields().into_iter().flatten();
      let fields = fields.filter(|(_, value)| is_there(value));
      let fields = fields.map(|(name, value)| Ok((name_of(name), of_literal(&value, variable)?)));
      Written::Object(fields.collect::<Result<_, _>>()?)
    }
    _ => return Err(Refusal::new("a value of a kind that is not known")),
  })
}

fn name_of(name: &str) -> Utf8Bytes {
  Utf8Bytes::copy_from_str(name)
}

fn text<K: Kind>(text: &str) -> Written<K> {
  Written::Text(Utf8Bytes::copy_from_str(text))
}

/// A number of a scalar of the schema's own. A whole one that does not fit is refused, and never
/// rounded.
fn number<K: Kind>(spelling: &str) -> Result<Written<K>, Refusal> {
  let digits = spelling.strip_prefix('-').unwrap_or(spelling);
  if !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit()) {
    let number = spelling.parse::<i64>();
    let number =
      number.map_err(|_| Refusal::new("a whole number does not fit 64 bits with a sign"))?;
    return Ok(Written::Int(number));
  }
  let mut buffer = [0u8; NORMALIZED_FLOAT_LEN];
  let number = match normalize_decimal_float(spelling.as_bytes(), &mut buffer) {
    Some(DecimalFloat::Zero(Sign::Positive)) => Some(0.0),
    Some(DecimalFloat::Zero(Sign::Negative)) => Some(-0.0),
    Some(DecimalFloat::Spelled(spelled)) => spelled
      .parse::<f64>()
      .ok()
      .filter(|value| value.is_finite()),
    _ => None,
  };
  let number = number.ok_or_else(|| Refusal::new("a number is not finite"))?;
  Ok(Written::Float(number))
}
