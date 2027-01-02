//! GraphQLx SDL field definitions.

use super::{arguments::arguments_definition, *};
use crate::graphqlx::ast::Type;

/// Parses one GraphQLx SDL field definition.
///
/// GraphQLx extends the field's type and constant-value positions, and a field may write a
/// default between its type and its directives, read as an input value's is.
///
/// See the [GraphQL Field Definition specification](https://spec.graphql.org/draft/#FieldDefinition).
#[inline]
pub fn field_definition<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, FieldDefinition<C::Slice, SimpleSpan, C::Alloc>, C> {
  let Some(kind) = inp.peek()? else {
    return Err(unexpected(inp, Expectation::Name));
  };
  field_definition_at(inp, kind, |field| field)
}

// A field definition is large, and a type-system document is mostly fields. Handing each field
// directly to `put` where it is built avoids returning it through a `Result` and copying it once
// more into the enclosing list. Most fields carry no arguments, no default, and no directives;
// keeping those absent parts as literal `None`s on the common path avoids moving uninitialized
// optional carriers across the hot loop.

/// Parses one field definition whose first token has already been classified as `kind`, and hands
/// it to `put`.
#[inline(always)]
fn field_definition_at<'inp, C: GraphqlxContext<'inp>, T>(
  inp: &mut GraphqlxInput<'inp, C>,
  kind: Kind,
  put: impl FnOnce(FieldDefinition<C::Slice, SimpleSpan, C::Alloc>) -> T,
) -> PResult<'inp, T, C> {
  let (start, description, name) = match kind {
    Kind::Identifier => {
      let name = name_at_head(inp);
      (name.span().start(), None, name)
    }
    Kind::InlineString | Kind::BlockString => {
      let desc = string_value(inp)?;
      let start = desc.span().start();
      let name = take_name(inp)?;
      (start, Some(desc), name)
    }
    _ => return Err(unexpected(inp, Expectation::Name)),
  };
  match inp.peek()? {
    Some(Kind::Colon) => {
      inp.take();
      let ty = ty(inp)?;
      match inp.peek()? {
        Some(Kind::Equal) => field_with_default(inp, start, description, name, ty, put),
        Some(Kind::At) => field_with_directives(inp, start, description, name, ty, put),
        _ => {
          let span = inp.since(start);
          Ok(put(Described::new(
            span,
            description,
            FieldDefinitionCore::new(span, name, None, ty, None, None),
          )))
        }
      }
    }
    Some(Kind::LParen) => field_after_arguments(inp, start, description, name, put),
    _ => Err(unexpected(inp, Expectation::Colon)),
  }
}

/// Parses a field's default behind its `=`, which `equal` is. What goes on with an expression
/// behind it is refused where it stands, against the block it offers, as an input value's is. Out
/// of line so a field with no default holds none of this in its frame.
#[inline(never)]
fn field_default_after_equal<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
  equal: SimpleSpan,
) -> PResult<'inp, Box<DefaultInputValue<C::Slice, SimpleSpan, C::Alloc>, C::Alloc>, C> {
  let value = schema_value(inp)?;
  refuse_expression_after(inp)?;
  let default = DefaultInputValue::new(inp.since(equal.start()), value);
  inp.boxed(default)
}

/// Finishes a field definition with no arguments whose `=` default is at the head, along with any
/// directives behind it, and hands it to `put`.
#[inline(never)]
fn field_with_default<'inp, C: GraphqlxContext<'inp>, T>(
  inp: &mut GraphqlxInput<'inp, C>,
  start: usize,
  description: Option<StringValue<C::Slice>>,
  name: Name<C::Slice>,
  ty: Type<C::Slice, SimpleSpan, C::Alloc>,
  put: impl FnOnce(FieldDefinition<C::Slice, SimpleSpan, C::Alloc>) -> T,
) -> PResult<'inp, T, C> {
  let equal = inp.take();
  let default_value = Some(field_default_after_equal(inp, equal)?);
  let directives = eat_schema_directives(inp)?;
  let span = inp.since(start);
  Ok(put(Described::new(
    span,
    description,
    FieldDefinitionCore::new(span, name, None, ty, default_value, directives),
  )))
}

/// Finishes a field definition with no arguments and no default whose `@` directive run is at the
/// head, and hands it to `put`.
#[inline(never)]
fn field_with_directives<'inp, C: GraphqlxContext<'inp>, T>(
  inp: &mut GraphqlxInput<'inp, C>,
  start: usize,
  description: Option<StringValue<C::Slice>>,
  name: Name<C::Slice>,
  ty: Type<C::Slice, SimpleSpan, C::Alloc>,
  put: impl FnOnce(FieldDefinition<C::Slice, SimpleSpan, C::Alloc>) -> T,
) -> PResult<'inp, T, C> {
  let at = inp.take();
  let directives = Some(schema_directives_after_at(inp, at)?);
  let span = inp.since(start);
  Ok(put(Described::new(
    span,
    description,
    FieldDefinitionCore::new(span, name, None, ty, None, directives),
  )))
}

/// Finishes a field definition whose `(` argument list is at the head, and hands it to `put`. Out
/// of line so a field without arguments keeps its frame free of argument state.
#[inline(never)]
fn field_after_arguments<'inp, C: GraphqlxContext<'inp>, T>(
  inp: &mut GraphqlxInput<'inp, C>,
  start: usize,
  description: Option<StringValue<C::Slice>>,
  name: Name<C::Slice>,
  put: impl FnOnce(FieldDefinition<C::Slice, SimpleSpan, C::Alloc>) -> T,
) -> PResult<'inp, T, C> {
  let arguments_definition = arguments_definition(inp)?;
  take(inp, Kind::Colon, Expectation::Colon)?;
  let ty = ty(inp)?;
  let default_value = match inp.eat(Kind::Equal)? {
    Some(equal) => Some(field_default_after_equal(inp, equal)?),
    None => None,
  };
  let directives = eat_schema_directives(inp)?;
  let span = inp.since(start);
  Ok(put(Described::new(
    span,
    description,
    FieldDefinitionCore::new(
      span,
      name,
      Some(arguments_definition),
      ty,
      default_value,
      directives,
    ),
  )))
}

/// Parses a nonempty GraphQLx SDL fields definition.
///
/// See the [GraphQL Fields Definition specification](https://spec.graphql.org/draft/#FieldsDefinition).
pub fn fields_definition<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, FieldsDefinition<C::Slice, SimpleSpan, C::Alloc>, C> {
  let Enclosed {
    span,
    elements,
    closer,
  } = enclosed::<C, Brace, _>(inp, |inp, kind, definitions| {
    field_definition_at(inp, kind, |field| definitions.push(field))?;
    Ok(true)
  })?;
  if elements.is_empty() {
    refuse_empty::<C, Brace>(inp, closer, Expectation::Name)?;
  }
  Ok(FieldsDefinition::new(span, elements))
}

/// Attempts an SDL fields definition without consuming when `{` is absent.
///
/// See the [GraphQL Fields Definition specification](https://spec.graphql.org/draft/#FieldsDefinition).
pub fn try_fields_definition<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, ParseAttempt<FieldsDefinition<C::Slice, SimpleSpan, C::Alloc>>, C> {
  optional(inp, Kind::LBrace, fields_definition).map(ParseAttempt::from)
}

graphqlx_api! {
  /// Parses one GraphQLx SDL field definition.
  ///
  /// GraphQLx extends the field's type and constant-value positions, and a field may write a
  /// default between its type and its directives, read as an input value's is.
  ///
  /// See the [GraphQL Field Definition specification](https://spec.graphql.org/draft/#FieldDefinition).
  S in A, FieldDefinition<S, SimpleSpan, A>, field_definition;

  /// Parses a nonempty GraphQLx SDL fields definition.
  ///
  /// See the [GraphQL Fields Definition specification](https://spec.graphql.org/draft/#FieldsDefinition).
  S in A, FieldsDefinition<S, SimpleSpan, A>, fields_definition;
}
