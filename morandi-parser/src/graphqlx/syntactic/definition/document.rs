//! GraphQLx type-system definition and inline module productions, and those of the two documents
//! that hold them: a type-system document, and a package's, where operations and fragments stand
//! beside the type system.
//!
//! # What bounds a module's nesting, and what bounds its body
//!
//! A module's body is the one recursive position here: it holds the items of the document around
//! it, [`type_system_item`]s or [`package_item`]s, and a module is one. The body is entered only
//! once its `{` has been seen, so every nested module consumes a `{` before its items are read —
//! under an emitter that goes on, a list would tell of a missing opener and read items anyway, with
//! nothing counting the level. The lexer counts every such `{` against the nesting ceiling. Each
//! turn of the body's loop runs one item, whose head the item's own dispatch consumes, or refuses
//! with an `Err`, so the body makes progress on every turn it takes.

use super::{
  directive::directive_after_keyword, schema::schema_after_keyword,
  type_definition::eat_type_definition, *,
};
use crate::{
  graphqlx::{
    ast::{ModDefinition, PackageItem},
    syntactic::{executable::eat_keyworded_definition, use_tree::use_definition_after_keyword},
  },
  value::Nested,
};

/// What an error calls an item of a type-system document.
const ITEM: Expectation =
  Expectation::Production("a use item, a module, a type-system definition or an extension");

/// What an error calls an item of a package's document.
const PACKAGE_ITEM: Expectation = Expectation::Production(
  "a use item, a module, a definition, an operation, a fragment or an extension",
);

/// Parses the type-system definition that `keyword`, the head, begins at `place`. `None` says that it
/// begins none, and then nothing was taken.
#[inline]
pub(in crate::graphqlx::syntactic) fn eat_type_system_definition<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
  keyword: ContextualKeyword,
  place: Place,
) -> PResult<'inp, Option<TypeSystemDefinition<C::Slice, SimpleSpan, C::Alloc>>, C> {
  Ok(Some(match keyword {
    ContextualKeyword::Schema => {
      let start = inp.take().start();
      TypeSystemDefinition::Schema(schema_after_keyword(inp, start)?)
    }
    ContextualKeyword::Directive => {
      let start = inp.take().start();
      TypeSystemDefinition::Directive(directive_after_keyword(inp, start, place)?)
    }
    keyword => match eat_type_definition(inp, keyword, place)? {
      Some(definition) => TypeSystemDefinition::Type(definition),
      None => return Ok(None),
    },
  }))
}

/// Parses a module's tail behind its `mod`, `Name { ModItem* }`, whose items are those of the
/// document that `place` names.
///
/// `start` is where the module begins — its description's start when it has one — and the
/// description is the module's own. An empty body is legal: a module with nothing in it is a
/// namespace.
pub(in crate::graphqlx::syntactic) fn mod_definition_after_keyword<
  'inp,
  C: GraphqlxContext<'inp>,
>(
  inp: &mut GraphqlxInput<'inp, C>,
  start: usize,
  description: Option<StringValue<C::Slice>>,
  place: Place,
) -> PResult<'inp, ModDefinition<C::Slice, SimpleSpan, C::Alloc>, C> {
  let name = take_name(inp)?;
  // The `{` is confirmed here, before the body is entered: see the module docs.
  if !inp.at(Kind::LBrace)? {
    return Err(unexpected(inp, Expectation::LBrace));
  }
  let Enclosed { span, elements, .. } = enclosed::<C, Brace, _>(inp, |inp, _, items| {
    items.push(item_at(inp, place)?);
    Ok(true)
  })?;
  Ok(ModDefinition::new(
    SimpleSpan::new(start, span.end()),
    description,
    name,
    Nested::new(elements),
  ))
}

/// Parses a GraphQLx inline module, `Description? mod Name { ModItem* }`.
///
/// A module's items are here a type-system document's: `use` items, modules, definitions and
/// extensions. In a package's document a module holds operations and fragments too, and
/// [`package_item`] reads one there. This is a GraphQLx dialect production with no corresponding
/// GraphQL draft production.
pub fn mod_definition<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, ModDefinition<C::Slice, SimpleSpan, C::Alloc>, C> {
  let start = inp.here()?;
  let description = description(inp)?;
  take_keyword(inp, ContextualKeyword::Mod)?;
  mod_definition_after_keyword(inp, start, description, Place::TypeSystem)
}

/// Parses one GraphQLx type-system definition, told by its first token.
///
/// GraphQLx extends named definition positions with generic headers,
/// qualified paths, and `where` clauses.
///
/// See the [GraphQL Type System Definition specification](https://spec.graphql.org/draft/#TypeSystemDefinition).
pub fn type_system_definition<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, TypeSystemDefinition<C::Slice, SimpleSpan, C::Alloc>, C> {
  if let Some(keyword) = peek_keyword(inp)?
    && let Some(definition) = eat_type_system_definition(inp, keyword, Place::Mixed)?
  {
    return Ok(definition);
  }
  Err(unexpected(
    inp,
    Expectation::Production("a type-system definition"),
  ))
}

/// Parses a GraphQLx type-system definition with one optional description.
///
/// See the [GraphQL Type System Definition specification](https://spec.graphql.org/draft/#TypeSystemDefinition).
pub fn described_type_system_definition<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, DescribedTypeSystemDefinition<C::Slice, SimpleSpan, C::Alloc>, C> {
  let start = inp.here()?;
  let description = description(inp)?;
  let definition = type_system_definition(inp)?;
  Ok(Described::new(inp.since(start), description, definition))
}

/// Parses a GraphQLx type-system definition or extension, told by its first token.
///
/// See the [GraphQL Type System Definition specification](https://spec.graphql.org/draft/#TypeSystemDefinition)
/// and [Type System Extension specification](https://spec.graphql.org/draft/#TypeSystemExtension).
pub fn type_system_definition_or_extension<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, TypeSystemDefinitionOrExtension<C::Slice, SimpleSpan, C::Alloc>, C> {
  if let Some(Kind::InlineString | Kind::BlockString) = inp.peek()? {
    return described_type_system_definition(inp).map(TypeSystemDefinitionOrExtension::Definition);
  }
  let start = inp.here()?;
  match peek_keyword(inp)? {
    Some(ContextualKeyword::Extend) => {
      inp.take();
      return type_system_extension_after_extend(inp, start, Place::Mixed)
        .map(TypeSystemDefinitionOrExtension::Extension);
    }
    Some(keyword) => {
      if let Some(definition) = eat_type_system_definition(inp, keyword, Place::Mixed)? {
        let definition = Described::new(inp.since(start), None, definition);
        return Ok(TypeSystemDefinitionOrExtension::Definition(definition));
      }
    }
    None => {}
  }
  Err(unexpected(
    inp,
    Expectation::Production("a type-system definition or an extension"),
  ))
}

/// Parses one GraphQLx type-system document entry — a `use` item, an inline module, a type-system
/// definition or an extension — told by its first token. Descriptions can only precede modules and
/// definitions, never `use` items or extensions.
///
/// The same entry is a module's item, so a module's body is a run of these.
/// [`PackageItem::graphqlx`] parses a package's item (operations and fragments included); callers
/// that want type-system items alone call this function. `use` items and modules are GraphQLx
/// extensions. See the
/// [GraphQL Type System Definition specification](https://spec.graphql.org/draft/#TypeSystemDefinition)
/// and [Type System Extension specification](https://spec.graphql.org/draft/#TypeSystemExtension).
pub fn type_system_item<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, PackageItem<C::Slice, SimpleSpan, C::Alloc>, C> {
  item_at(inp, Place::TypeSystem)
}

/// Parses one item of a package's document or of a module there, told by its first token: a
/// [`type_system_item`], or an operation or a fragment, which its keyword begins.
///
/// An operation has a keyword here, and the shorthand `{ … }` is refused at its brace: behind an
/// item that ends with a value, a `{` would begin a query where a typed object was meant,
/// `const P: Point = Point { x: 1 }`. It has no name either, and a program calls an operation by
/// its name.
pub fn package_item<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, PackageItem<C::Slice, SimpleSpan, C::Alloc>, C> {
  item_at(inp, Place::Package)
}

/// Parses one item of the document that `place` names, or of a module there.
#[inline(never)]
fn item_at<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
  place: Place,
) -> PResult<'inp, PackageItem<C::Slice, SimpleSpan, C::Alloc>, C> {
  let start = inp.here()?;
  let description = description(inp)?;
  let is_described = description.is_some();
  match peek_keyword(inp)? {
    Some(ContextualKeyword::Mod) => {
      inp.take();
      return mod_definition_after_keyword(inp, start, description, place).map(PackageItem::Mod);
    }
    Some(ContextualKeyword::Const) => {
      inp.take();
      return const_after_keyword(inp, start, description, place).map(PackageItem::Const);
    }
    Some(ContextualKeyword::Use) if !is_described => {
      inp.take();
      return use_definition_after_keyword(inp, start).map(PackageItem::Use);
    }
    Some(ContextualKeyword::Extend) if !is_described => {
      inp.take();
      return type_system_extension_after_extend(inp, start, place).map(PackageItem::Extension);
    }
    Some(keyword) => {
      if let Some(definition) = eat_type_system_definition(inp, keyword, place)? {
        let definition = Described::new(inp.since(start), description, definition);
        return Ok(PackageItem::Definition(definition));
      }
      if place == Place::Package
        && let Some(definition) = eat_keyworded_definition(inp, keyword)?
      {
        let definition = Described::new(inp.since(start), description, definition);
        return inp.boxed(definition).map(PackageItem::Executable);
      }
    }
    None if place == Place::Package && inp.at(Kind::LBrace)? => {
      return Err(unexpected(inp, Expectation::NamedOperation));
    }
    None => {}
  }
  Err(unexpected(
    inp,
    match (place, is_described) {
      (Place::Package, true) => {
        Expectation::Production("a definition, an operation, a fragment or a module")
      }
      (_, true) => Expectation::Production("a type-system definition"),
      (Place::Package, false) => PACKAGE_ITEM,
      (_, false) => ITEM,
    },
  ))
}

/// Parses a nonempty GraphQLx type-system document.
///
/// [`PackageDocument`] (and its alias [`TypeSystemDocument`]) parses a whole package's document,
/// operations and fragments included, through `graphqlx`. Callers that want the type system alone
/// call this function.
///
/// `use` items, inline modules, generic headers, rooted paths, and `where`
/// clauses are GraphQLx extensions.
///
/// See the [GraphQL Document specification](https://spec.graphql.org/draft/#Document).
pub fn type_system_document<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, TypeSystemDocument<C::Slice, SimpleSpan, C::Alloc>, C> {
  document_of(inp, Place::TypeSystem, ITEM)
}

/// Parses a nonempty document of a package: what a [`type_system_document`] holds, and operations
/// and fragments beside it, in its modules too.
///
/// It is the root for a file that a program is built from. What reaches a server while it runs is
/// an [`executable_document`](crate::graphqlx::syntactic::executable_document), which holds no type
/// system and lets an operation be written without a keyword; see [`package_item`].
///
/// See the [GraphQL Document specification](https://spec.graphql.org/draft/#Document).
pub fn package_document<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
) -> PResult<'inp, PackageDocument<C::Slice, SimpleSpan, C::Alloc>, C> {
  document_of(inp, Place::Package, PACKAGE_ITEM)
}

/// Parses the items of the document that `place` names to the end of the source; `item` is what an
/// error calls one where there is none.
fn document_of<'inp, C: GraphqlxContext<'inp>>(
  inp: &mut GraphqlxInput<'inp, C>,
  place: Place,
  item: Expectation,
) -> PResult<'inp, PackageDocument<C::Slice, SimpleSpan, C::Alloc>, C> {
  let start = inp.here()?;
  let mut items = list(inp);
  while !inp.is_end()? {
    make_room(inp, &mut items)?;
    items.push(item_at(inp, place)?);
  }
  if items.is_empty() {
    refuse_empty_document(inp, item)?;
  }
  Ok(PackageDocument::new(inp.since(start), items))
}

graphqlx_api! {
  /// Parses one GraphQLx type-system definition.
  ///
  /// GraphQLx extends named definition positions with generic headers,
  /// qualified paths, and `where` clauses.
  ///
  /// See the [GraphQL Type System Definition specification](https://spec.graphql.org/draft/#TypeSystemDefinition).
  S in A, TypeSystemDefinition<S, SimpleSpan, A>, type_system_definition;

  /// Parses a GraphQLx type-system definition with an optional description.
  ///
  /// See the [GraphQL Type System Definition specification](https://spec.graphql.org/draft/#TypeSystemDefinition).
  S in A, DescribedTypeSystemDefinition<S, SimpleSpan, A>, described_type_system_definition;

  /// Parses a GraphQLx type-system definition or extension.
  ///
  /// See the [GraphQL Type System Definition specification](https://spec.graphql.org/draft/#TypeSystemDefinition)
  /// and [Type System Extension specification](https://spec.graphql.org/draft/#TypeSystemExtension).
  S in A, TypeSystemDefinitionOrExtension<S, SimpleSpan, A>, type_system_definition_or_extension;

  /// Parses a nonempty GraphQLx package document: the type system, and operations and fragments
  /// beside it, in its modules too.
  ///
  /// [`TypeSystemDocument`] is a type alias for [`PackageDocument`], so its `graphqlx` method reads
  /// the whole package as well. Callers that want the type system alone call
  /// [`type_system_document`].
  ///
  /// `use` items, inline modules, generic headers, rooted paths, and `where`
  /// clauses are GraphQLx extensions.
  ///
  /// See the [GraphQL Document specification](https://spec.graphql.org/draft/#Document).
  S in A, PackageDocument<S, SimpleSpan, A>, package_document;

  /// Parses one GraphQLx package item: a `use` item, an inline module, a constant, a type-system
  /// definition or extension, or a keyworded operation or fragment.
  ///
  /// Callers that want type-system items alone call [`type_system_item`].
  ///
  /// `use` items and inline modules are GraphQLx extensions.
  ///
  /// See the [GraphQL Document specification](https://spec.graphql.org/draft/#Document).
  S in A, PackageItem<S, SimpleSpan, A>, package_item;

  /// Parses a GraphQLx inline module, `Description? mod Name { ModItem* }`.
  ///
  /// Inline modules are a GraphQLx extension with no GraphQL counterpart.
  S in A, ModDefinition<S, SimpleSpan, A>, mod_definition;
}
