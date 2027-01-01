//! What an argument is given: a constant in a schema, and in a document a value that can hold
//! variables.
//!
//! The two are read into the same trees, for the same coercion: a document's value has a node more,
//! the variable, and none of the forms that stand in a schema alone. An application and its
//! arguments are lowered once for both, over the traits here.

use std::{vec, vec::Vec};

use morandi_lexer::graphqlx::{FloatSuffix, LitFloat, LitInt};
use morandi_parser::graphqlx::ast::{
  Argument, ConstArgument, ConstDirective, ConstInputValue, Directive, EnumValue, FloatValue,
  InputValue, IntValue, Name, TypePath,
};
use tokora::{SimpleSpan, diagnostic::Location, span::AsSpan};

use crate::graphqlx::{
  id::dense,
  model::{IntPrimitive, Primitive},
  raw::{FloatSpelling, FloatSuffixKind, IntSpelling, Radix, RawKind, RawVariable},
  resolve,
};

use super::{Lowering, Site};

/// A directive as it is applied.
pub(super) trait Applied<S> {
  /// One of its arguments.
  type Argument: Gives<S>;

  /// The whole of it.
  fn at(&self) -> SimpleSpan;
  /// The directive's path, with its type arguments.
  fn directive(&self) -> &TypePath<S>;
  /// What it is given.
  fn given(&self) -> &[Self::Argument];
}

/// One argument that is given.
pub(super) trait Gives<S> {
  /// Its value.
  type Value: Reads<S>;

  /// Its name.
  fn name(&self) -> &Name<S>;
  /// Its value.
  fn value(&self) -> &Self::Value;
}

/// A value as it is written.
pub(super) trait Reads<S> {
  /// Reads it where `site` says, as [`Lowering::value`] does: its tree.
  fn read(&self, lowering: &mut Lowering<'_, '_, '_>, site: Site<'_>, leans: bool) -> Option<u32>;
  /// Whether a variable stands in it.
  fn holds_variable(&self) -> bool;
}

macro_rules! applied {
  ($directive:ident, $argument:ident, $value:ident) => {
    impl<S: AsRef<[u8]>> Applied<S> for $directive<S> {
      type Argument = $argument<S>;

      fn at(&self) -> SimpleSpan {
        *self.span()
      }

      fn directive(&self) -> &TypePath<S> {
        self.name()
      }

      fn given(&self) -> &[Self::Argument] {
        self
          .arguments()
          .map_or(&[], |arguments| arguments.arguments())
      }
    }

    impl<S: AsRef<[u8]>> Gives<S> for $argument<S> {
      type Value = $value<S>;

      fn name(&self) -> &Name<S> {
        self.name()
      }

      fn value(&self) -> &Self::Value {
        self.value()
      }
    }
  };
}

applied!(ConstDirective, ConstArgument, ConstInputValue);
applied!(Directive, Argument, InputValue);

impl<S: AsRef<[u8]>> Reads<S> for ConstInputValue<S> {
  fn read(&self, lowering: &mut Lowering<'_, '_, '_>, site: Site<'_>, leans: bool) -> Option<u32> {
    lowering.value(site, self, leans)
  }

  fn holds_variable(&self) -> bool {
    false
  }
}

impl<S: AsRef<[u8]>> Reads<S> for InputValue<S> {
  fn read(&self, lowering: &mut Lowering<'_, '_, '_>, site: Site<'_>, _: bool) -> Option<u32> {
    lowering.document_value(site, self)
  }

  fn holds_variable(&self) -> bool {
    let mut pending: Vec<&Self> = vec![self];
    while let Some(value) = pending.pop() {
      if matches!(value, Self::Variable(_)) {
        return true;
      }
      push_held(value, &mut pending);
    }
    false
  }
}

/// What the walk of one value has still to do.
enum Step<'v, S> {
  /// Read this value into the next node.
  Enter(&'v InputValue<S>),
  /// Close the node at this index: everything under it is read.
  Leave(u32),
}

impl Lowering<'_, '_, '_> {
  /// Reads `value`, which a document gives an argument where `site` says, as [`value`](Self::value)
  /// reads a constant one, charged and refused as that is: its tree. A variable is a node with its
  /// name and with the definition's own variable that it is, when the definition declares one.
  pub(super) fn document_value<S: AsRef<[u8]>>(
    &mut self,
    site: Site<'_>,
    value: &InputValue<S>,
  ) -> Option<u32> {
    if self.builder.names_refused() {
      return None;
    }
    let source = site.source.get();
    let left = self.values.budget.left();
    let Some(count) = nodes(value, left) else {
      self.values.unread.extend(site.owner);
      return Some(self.refused_value(site, *value.as_span(), left, false));
    };
    self.values.budget.take(count);
    let root = dense(self.values.nodes.len());
    let mut pending: Vec<Step<'_, S>> = vec![Step::Enter(value)];
    while let Some(next) = pending.pop() {
      let value = match next {
        Step::Enter(value) => value,
        Step::Leave(at) => {
          self.values.close_node(at);
          continue;
        }
      };
      let span = *value.as_span();
      let kind = match value {
        InputValue::Variable(variable) => {
          let name = self.intern(variable.name())?;
          RawKind::Variable(self.values.push_variable(RawVariable {
            def: site.owner?,
            name,
            declared: self.variables.get(&name).copied(),
            at: Location::new(source, span),
            wanted: None,
          }))
        }
        InputValue::Boolean(boolean) => RawKind::Boolean(boolean.value()),
        InputValue::String(_) => RawKind::String,
        InputValue::Float(float) => self.float_kind(source, span, float),
        InputValue::Int(int) => self.int_kind(site, span, int),
        InputValue::Enum(path) => self.path_kind(site, span, path)?,
        InputValue::Null(_) => RawKind::Null,
        InputValue::Char(ch) => RawKind::Char(ch.value().value()),
        InputValue::List(_) => RawKind::List,
        InputValue::Set(_) => RawKind::Set,
        InputValue::Map(_) => RawKind::Map,
        InputValue::Object(object) => {
          let names = object.fields().iter().map(|field| field.name());
          RawKind::Object(self.object_fields(site.source, names))
        }
      };
      let at = self.values.push_node(kind, span);
      // What a value holds is entered after it, in written order, so it is pushed in reverse over
      // the entry that closes it.
      match value {
        InputValue::List(list) => {
          pending.push(Step::Leave(at));
          pending.extend(list.values().iter().rev().map(Step::Enter));
        }
        InputValue::Set(set) => {
          pending.push(Step::Leave(at));
          pending.extend(set.values().iter().rev().map(Step::Enter));
        }
        InputValue::Map(map) => {
          pending.push(Step::Leave(at));
          for entry in map.entries().iter().rev() {
            pending.push(Step::Enter(entry.value()));
            pending.push(Step::Enter(entry.key()));
          }
        }
        InputValue::Object(object) => {
          pending.push(Step::Leave(at));
          let fields = object.fields().iter().rev();
          pending.extend(fields.map(|field| Step::Enter(field.value())));
        }
        InputValue::Variable(_)
        | InputValue::Boolean(_)
        | InputValue::String(_)
        | InputValue::Float(_)
        | InputValue::Int(_)
        | InputValue::Enum(_)
        | InputValue::Null(_)
        | InputValue::Char(_) => {}
      }
    }
    let tree = self
      .values
      .push_tree(root, source, site.module, site.owner, false);
    self.values.set_in_braces(tree);
    Some(tree)
  }

  /// The node of `float`, written at `span` in the source `source`.
  pub(super) fn float_kind<S: AsRef<[u8]>>(
    &mut self,
    source: u32,
    span: SimpleSpan,
    float: &FloatValue<S>,
  ) -> RawKind {
    let hex = matches!(float.source(), LitFloat::Hex(_));
    let suffix_len = u8::try_from(float.source().suffix_len()).unwrap_or(0);
    match float.source().suffix() {
      None => RawKind::Float(FloatSpelling {
        hex,
        suffix_len: 0,
        suffix: None,
      }),
      Some(FloatSuffix::F32) => RawKind::Float(FloatSpelling {
        hex,
        suffix_len,
        suffix: Some(FloatSuffixKind::F32),
      }),
      Some(FloatSuffix::F64) => RawKind::Float(FloatSpelling {
        hex,
        suffix_len,
        suffix: Some(FloatSuffixKind::F64),
      }),
      Some(_) => {
        self.unknown(source, span);
        RawKind::Refused
      }
    }
  }

  /// The node of `int`, written at `span` where `site` says: a refused one, and reported, when its
  /// suffix names a width that the package may not have.
  pub(super) fn int_kind<S: AsRef<[u8]>>(
    &mut self,
    site: Site<'_>,
    span: SimpleSpan,
    int: &IntValue<S>,
  ) -> RawKind {
    let radix = match int.source() {
      LitInt::Decimal(_) => Radix::Decimal,
      LitInt::Hex(_) => Radix::Hex,
      LitInt::Octal(_) => Radix::Octal,
      LitInt::Binary(_) => Radix::Binary,
    };
    let Some(suffix) = int.source().suffix() else {
      return RawKind::Int(IntSpelling {
        radix,
        suffix_len: 0,
      });
    };
    let primitive = Primitive::Int(IntPrimitive::new(suffix.is_signed(), suffix.width()));
    let available = self.scopes.check_width(
      site.module,
      site.source.get(),
      span,
      primitive,
      self.reporter,
    );
    if !available {
      return RawKind::Refused;
    }
    // A suffix is at most `_` + `i`/`u` + 10 digits of `u32::MAX` (12 bytes).
    let suffix_len = u8::try_from(int.source().suffix_len()).unwrap_or(0);
    RawKind::Int(IntSpelling { radix, suffix_len })
  }

  /// The node of `path`, a name or a path in place of a value, written at `span` where `site` says:
  /// `None` when the name arena refused one of its segments.
  pub(super) fn path_kind<S: AsRef<[u8]>>(
    &mut self,
    site: Site<'_>,
    span: SimpleSpan,
    path: &EnumValue<S>,
  ) -> Option<RawKind> {
    let path = path.source();
    let written = self.written_path(path);
    if self.builder.names_refused() {
      return None;
    }
    // `PathRoot` is `#[non_exhaustive]`: a root of a kind lowering does not know is reported, and
    // the path is kept without it.
    if written.is_none() {
      self.unknown(site.source.get(), span);
    }
    let start = resolve::root(path, site.source);
    let param = match (start, path.segments().first()) {
      (resolve::Root::Relative, Some(first)) => {
        resolve::param(site.params, first.source().as_ref())
      }
      _ => None,
    };
    let spans = path.segments().iter().map(|name: &Name<S>| *name.as_span());
    Some(RawKind::Path(self.values.push_path(
      written,
      start,
      param,
      self.segments.iter().copied().zip(spans),
    )))
  }
}

/// How many nodes `value` is read into: `None` when they are more than `most`.
fn nodes<S>(value: &InputValue<S>, most: u32) -> Option<u32> {
  let mut count: u32 = 0;
  let mut pending: Vec<&InputValue<S>> = vec![value];
  while let Some(value) = pending.pop() {
    count = count.saturating_add(1);
    if count > most {
      return None;
    }
    push_held(value, &mut pending);
  }
  Some(count)
}

/// Pushes what `value` holds itself onto `pending`.
fn push_held<'v, S>(value: &'v InputValue<S>, pending: &mut Vec<&'v InputValue<S>>) {
  match value {
    InputValue::List(list) => pending.extend(list.values()),
    InputValue::Set(set) => pending.extend(set.values()),
    InputValue::Map(map) => {
      for entry in map.entries() {
        pending.extend([entry.key(), entry.value()]);
      }
    }
    InputValue::Object(object) => {
      pending.extend(object.fields().iter().map(|field| field.value()));
    }
    InputValue::Variable(_)
    | InputValue::Boolean(_)
    | InputValue::String(_)
    | InputValue::Float(_)
    | InputValue::Int(_)
    | InputValue::Enum(_)
    | InputValue::Null(_)
    | InputValue::Char(_) => {}
  }
}
