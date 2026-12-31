//! The values of an operation: what a resolver answered, and what a client wrote.

use core::fmt;
use std::{boxed::Box, format, vec::Vec};

use morandi_proto::{
  EnumLeaf, Leaf,
  coerce::{Build, Input, InputKind, Literal, Refusal},
  json::{self, Json},
  session,
};
use morandi_compiler::schema::{FieldRow, Schema};

use super::{
  Program, Table,
  written::{self, writes},
};
use crate::{Fields, Held, Items, Kind, Resolver, Utf8Bytes, Value, Written, caught::caught};

/// One value of an operation.
#[derive(Clone, Debug)]
pub enum Datum<K: Kind> {
  /// What stands for the object of a root, which has no value. No resolver answers it, so a field
  /// whose parent is this one is a root field of the operation.
  Root,
  /// What stands for the object of a subscription's root while one event is answered: the value of
  /// the root's one field.
  Event(Value<K>),
  /// What a resolver answered, or a part of it.
  Answered(Value<K>),
  /// What a client wrote, coerced by the schema.
  Written(Written<K>),
}

impl<K: Kind> Datum<K> {
  /// What a client wrote. Nothing else is given to a builder of what it wrote.
  pub(super) fn into_written(self) -> Written<K> {
    match self {
      Self::Written(written) => written,
      Self::Root | Self::Event(_) | Self::Answered(_) => Written::Null,
    }
  }
}

/// Where the values of one operation live. It answers what execution asks about them.
pub struct Space<R: Resolver, K: Kind> {
  table: Table<R, K>,
  resolver: Held<R, K>,
  /// The context that the caller gave, for a report.
  context: Held<R::Context, K>,
  files: Option<Files<K>>,
}

/// The files of a request, each by the number that stands for it in the variables.
pub type Files<K> = Box<dyn Fn(u32) -> Option<Written<K>> + Send + Sync>;

impl<R: Resolver, K: Kind> Space<R, K> {
  /// That of one operation of `program`, which `context` asks.
  pub fn of(program: &Program<R, K>, context: Held<R::Context, K>) -> Self {
    let parts = program.parts();
    Self::new(parts.table.clone(), parts.resolver.clone(), context)
  }

  pub(super) fn new(
    table: Table<R, K>,
    resolver: Held<R, K>,
    context: Held<R::Context, K>,
  ) -> Self {
    Self {
      table,
      resolver,
      context,
      files: None,
    }
  }

  /// The same for a request that brought `files`.
  pub fn with_files(mut self, files: Files<K>) -> Self {
    self.files = Some(files);
    self
  }

  /// Refuses what a client wrote for the scalar `name` of the schema's own, where something that
  /// is given one could not read it.
  fn accepted(&self, name: &str, written: Written<K>) -> Result<Datum<K>, Refusal> {
    match self.table.rows.accepts(name, &written) {
      Ok(()) => Ok(Datum::Written(written)),
      Err(failure) => {
        if let Some(cause) = failure.cause() {
          let (resolver, context) = (self.resolver.get(), self.context.get());
          resolver.report(context, name, cause);
        }
        Err(Refusal::new(failure.message()))
      }
    }
  }
}

/// Builds the values of variables, before anything runs.
impl<R: Resolver, K: Kind> Build for Space<R, K> {
  type Value = Datum<K>;

  writes!();

  fn custom_scalar(&mut self, name: &str, input: &impl Input) -> Result<Datum<K>, Refusal> {
    // What a transport puts in the place of a file, and only as the whole of a scalar. A client writes
    // JSON, and cannot.
    let written = match (input.kind(), &self.files) {
      (InputKind::Opaque(number), Some(files)) => {
        files(number).ok_or_else(|| Refusal::new("there is no file here"))?
      }
      _ => written::of_input(input)?,
    };
    self.accepted(name, written)
  }

  fn custom_scalar_literal(
    &mut self,
    name: &str,
    literal: &impl Literal,
  ) -> Result<Datum<K>, Refusal> {
    // It is the default of a variable, and no variable stands in one.
    self.accepted(name, written::of_literal(literal, &|_| None)?)
  }
}

impl<R: Resolver, K: Kind> session::Space for Space<R, K> {
  fn is_null(&self, value: &Datum<K>) -> bool {
    matches!(
      value,
      Datum::Answered(Value::Null) | Datum::Written(Written::Null)
    )
  }

  fn as_bool(&self, value: &Datum<K>) -> Option<bool> {
    match value {
      Datum::Written(Written::Bool(value)) => Some(*value),
      _ => None,
    }
  }

  fn as_str<'a>(&'a self, value: &'a Datum<K>) -> Option<&'a str> {
    match value {
      Datum::Written(Written::Text(text)) => Some(text),
      _ => None,
    }
  }

  fn list_len(&self, value: &Datum<K>) -> Option<usize> {
    match value {
      Datum::Answered(Value::List(list)) => Some(list.len()),
      _ => None,
    }
  }

  fn list_item(&mut self, value: &Datum<K>, index: usize) -> Datum<K> {
    let item = match value {
      Datum::Answered(Value::List(list)) => list.item(index),
      _ => None,
    };
    Datum::Answered(item.unwrap_or(Value::Null))
  }

  fn type_name<'a>(&'a self, value: &'a Datum<K>) -> Option<&'a str> {
    match value {
      Datum::Answered(Value::Object(object)) => Some(object.name()),
      _ => None,
    }
  }

  fn coerce_leaf(&mut self, value: Datum<K>, leaf: Leaf<'_>) -> Option<Datum<K>> {
    match value {
      Datum::Answered(value) => leaf_of(&self.table.schema, value, leaf).map(Datum::Answered),
      Datum::Root | Datum::Event(_) | Datum::Written(_) => None,
    }
  }

  fn reads(&self, field: FieldRow) -> bool {
    self.table.rows.is_off_parent(field.get())
  }

  fn read(&mut self, field: FieldRow, parent: &Datum<K>) -> Option<Datum<K>> {
    let Datum::Answered(Value::Object(parent)) = parent else {
      return None;
    };
    // A panic of the application's code is no value. The field is asked for once more then, and its
    // panic there is the field's error.
    let value = caught(|| self.table.rows.off_parent(field.get(), parent))??;
    Some(Datum::Answered(value))
  }

  fn write_leaf<W: fmt::Write>(
    &self,
    value: &Datum<K>,
    json: &mut Json<W>,
  ) -> Result<(), json::Error> {
    write_leaf(value, json)
  }
}

/// `value` as the response has it where the schema says `leaf`, or `None` where it may not stand
/// there.
pub(super) fn leaf_of<K: Kind>(
  schema: &Schema,
  value: Value<K>,
  leaf: Leaf<'_>,
) -> Option<Value<K>> {
  let is_one = match (leaf, &value) {
    (Leaf::Int, Value::Int(value)) => i32::try_from(*value).is_ok(),
    (Leaf::Float | Leaf::Scalar(_), Value::Float(value)) => value.is_finite(),
    (Leaf::String | Leaf::Id | Leaf::Scalar(_), Value::Text(_)) => true,
    (Leaf::Boolean | Leaf::Scalar(_), Value::Bool(_)) => true,
    (Leaf::Enum(of), Value::Enum(name)) => is_value_of(schema, of, name),
    (Leaf::Scalar(_), Value::Int(_) | Value::Enum(_)) => true,
    // The two that a schema lets stand for another, and a response writes as that. An `Int` that
    // a `Float` does not hold exactly is none of them: it would be written as another number.
    (Leaf::Float, Value::Int(value)) if value.unsigned_abs() <= 1 << f64::MANTISSA_DIGITS => {
      return Some(Value::Float(*value as f64));
    }
    (Leaf::Id, Value::Int(value)) => return Some(Value::Text(format!("{value}").into())),
    _ => false,
  };
  is_one.then_some(value)
}

/// Whether the enum `of` of `schema` has the value `name`.
fn is_value_of(schema: &Schema, of: EnumLeaf<'_>, name: &str) -> bool {
  schema
    .sym(name.as_bytes())
    .is_some_and(|value| schema.has_enum_value(of.id(), value))
}

/// Writes a leaf that [`Space`] let stand, or a part of an error's `extensions`.
pub(super) fn write_leaf<K: Kind, W: fmt::Write>(
  value: &Datum<K>,
  json: &mut Json<W>,
) -> Result<(), json::Error> {
  match value {
    Datum::Answered(Value::Bool(value)) => json.bool(*value),
    Datum::Answered(Value::Int(value)) => json.int_leaf(*value),
    Datum::Answered(Value::Float(value)) => json.double(*value),
    Datum::Answered(Value::Text(text)) => json.string(text),
    Datum::Answered(Value::Enum(name)) => json.string(name),
    _ => json.null(),
  }
}
