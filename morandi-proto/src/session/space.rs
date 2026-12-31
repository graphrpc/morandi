//! A session operation's value space: the application's [`Space`] paired with its coerced
//! variables in [`OpSpace`].
//!
//! All that [`Values`] asks about an operation's values is about the driver's representation, but
//! for one question: [`Values::variable`] is about the operation's draft §6.1 coerced variable map.
//! Inside a [`Session`](super::Session), variable coercion runs once at
//! [`Session::open`](super::Session::open) into a [`Coerced`] map, so [`Space`] carries only the
//! methods of the representation plus [`Build`] for constructing coerced values, and [`OpSpace`]
//! pairs an application's `Space` with its coerced map to implement [`Values`].

use core::fmt;

use morandi_compiler::schema::FieldRow;

use crate::{
  Leaf, Values,
  coerce::{Build, Coerced},
  json::{self, Json},
};

/// The driver's value representation for an operation run inside a [`Session`](super::Session).
///
/// Extends [`Build`] (which builds values during draft §6.1 variable coercion) with the methods of
/// [`Values`] that describe values during draft §6 execution. Variable
/// lookup is deliberately omitted: [`OpSpace`] answers [`Values::variable`] from the operation's
/// [`Coerced`] map so that §6.1's coerced results and §6.4.1's reads are the same values.
pub trait Space: Build {
  /// Returns whether `value` is GraphQL `null`.
  ///
  /// See [`Values::is_null`] for the full contract.
  fn is_null(&self, value: &Self::Value) -> bool;

  /// Returns `value` as a boolean, or `None` when it is not one.
  ///
  /// See [`Values::as_bool`] for the full contract.
  fn as_bool(&self, value: &Self::Value) -> Option<bool>;

  /// Returns `value` as a string, or `None` when it is not one.
  ///
  /// See [`Values::as_str`] for the full contract.
  fn as_str<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str>;

  /// Returns the number of elements when `value` is a list, and `None` when it is not.
  ///
  /// See [`Values::list_len`] for the full contract.
  fn list_len(&self, value: &Self::Value) -> Option<usize>;

  /// Returns the element at `index` (always below the length reported by [`list_len`](Self::list_len)).
  ///
  /// See [`Values::list_item`] for the full contract.
  fn list_item(&mut self, value: &Self::Value, index: usize) -> Self::Value;

  /// Returns the name of `value`'s concrete object type for abstract-type resolution.
  ///
  /// See [`Values::type_name`] for the full contract.
  fn type_name<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str>;

  /// Serialises a non-null leaf value against `leaf`, returning `None` on coercion failure.
  ///
  /// See [`Values::coerce_leaf`] for the full contract.
  fn coerce_leaf(&mut self, value: Self::Value, leaf: Leaf<'_>) -> Option<Self::Value>;

  /// Returns whether the value of `field` is read off its parent, and off nothing else.
  ///
  /// See [`Values::reads`] for the full contract.
  #[inline]
  fn reads(&self, field: FieldRow) -> bool {
    let _ = field;
    false
  }

  /// Returns the value of `field` on `parent`, or `None` where that fails and the field is lent.
  ///
  /// See [`Values::read`] for the full contract.
  #[inline]
  fn read(&mut self, field: FieldRow, parent: &Self::Value) -> Option<Self::Value> {
    let _ = (field, parent);
    None
  }

  /// Writes a leaf, or a value of an `extensions` map, as exactly one JSON value.
  ///
  /// Whoever writes a response of the session does it with this. A leaf that [`read`](Self::read)
  /// answered is written while the operation runs, and once more with the response where that
  /// failed.
  ///
  /// # Errors
  ///
  /// Whatever `json` reports: the sink refused the write, or a floating-point value is not finite.
  fn write_leaf<W: fmt::Write>(
    &self,
    value: &Self::Value,
    json: &mut Json<W>,
  ) -> Result<(), json::Error>;
}

/// An operation's [`Values`] adapter: the application's [`Space`] paired with the operation's
/// coerced variable map.
///
/// Every method delegates to the inner [`Space`] but [`Values::variable`], which clones from the
/// [`Coerced`] table produced during draft §6.1 coercion.
pub struct OpSpace<Sp: Space> {
  app: Sp,
  variables: Coerced<Sp::Value>,
}

impl<Sp: Space> OpSpace<Sp> {
  /// Pairs an application's value space with the operation's coerced variable map.
  #[inline]
  pub const fn new(app: Sp, variables: Coerced<Sp::Value>) -> Self {
    Self { app, variables }
  }

  /// Returns a shared reference to the application's value space.
  #[inline]
  pub const fn app(&self) -> &Sp {
    &self.app
  }

  /// Returns a mutable reference to the application's value space.
  #[inline]
  pub const fn app_mut(&mut self) -> &mut Sp {
    &mut self.app
  }

  /// Returns the operation's coerced variable map.
  #[inline]
  pub const fn variables(&self) -> &Coerced<Sp::Value> {
    &self.variables
  }

  /// Borrows the application's value space mutably and the coerced variable map immutably at once.
  #[inline]
  pub(crate) fn split_mut(&mut self) -> (&mut Sp, &Coerced<Sp::Value>) {
    (&mut self.app, &self.variables)
  }

  /// Drops all coerced variable values once the operation can no longer evaluate field arguments.
  #[inline]
  pub(crate) fn clear_variables(&mut self) {
    self.variables = Coerced::new();
  }

  /// Unwraps this adapter into the application's value space and coerced variable map.
  #[inline]
  pub fn into_parts(self) -> (Sp, Coerced<Sp::Value>) {
    (self.app, self.variables)
  }
}

impl<Sp: Space + fmt::Debug> fmt::Debug for OpSpace<Sp> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("OpSpace")
      .field("app", &self.app)
      .field("variables", &self.variables)
      .finish()
  }
}

impl<Sp: Space> Values for OpSpace<Sp>
where
  Sp::Value: Clone,
{
  type Value = Sp::Value;

  #[inline]
  fn is_null(&self, value: &Self::Value) -> bool {
    self.app.is_null(value)
  }

  #[inline]
  fn as_bool(&self, value: &Self::Value) -> Option<bool> {
    self.app.as_bool(value)
  }

  #[inline]
  fn as_str<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str> {
    self.app.as_str(value)
  }

  #[inline]
  fn list_len(&self, value: &Self::Value) -> Option<usize> {
    self.app.list_len(value)
  }

  #[inline]
  fn list_item(&mut self, value: &Self::Value, index: usize) -> Self::Value {
    self.app.list_item(value, index)
  }

  #[inline]
  fn type_name<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str> {
    self.app.type_name(value)
  }

  #[inline]
  fn coerce_leaf(&mut self, value: Self::Value, leaf: Leaf<'_>) -> Option<Self::Value> {
    self.app.coerce_leaf(value, leaf)
  }

  #[inline]
  fn variable(&mut self, name: &str) -> Option<Self::Value> {
    self.variables.get(name).cloned()
  }

  #[inline]
  fn reads(&self, field: FieldRow) -> bool {
    self.app.reads(field)
  }

  #[inline]
  fn read(&mut self, field: FieldRow, parent: &Self::Value) -> Option<Self::Value> {
    self.app.read(field, parent)
  }

  #[inline]
  fn write_leaf<W: fmt::Write>(&self, value: &Self::Value, json: &mut Json<W>) -> bool {
    self.app.write_leaf(value, json).is_ok()
  }
}
