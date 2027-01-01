//! Focused GraphQLx SDL and type-system document tests.

use std::vec::Vec;

use morandi_lexer::graphqlx::syntactic::SyntacticTokenKind;
use tokora::{FatalContext, PResult, SimpleSpan, utils::Equivalent};

use crate::graphqlx::{
  GraphQLx, ast,
  error::{ErrorData, Expectation, GraphqlxErrors, Unclosed},
  syntactic::{self, GraphqlxInput, GraphqlxLexer},
};

type StrCtx<'inp> =
  FatalContext<'inp, GraphqlxLexer<'inp, str>, GraphqlxErrors<&'inp str>, GraphQLx>;
type SliceCtx<'inp> =
  FatalContext<'inp, GraphqlxLexer<'inp, [u8]>, GraphqlxErrors<&'inp [u8]>, GraphQLx>;

#[cfg(feature = "bytes_1")]
type BytesCtx<'inp> = FatalContext<
  'inp,
  GraphqlxLexer<'inp, ::bytes_1::Bytes>,
  GraphqlxErrors<::bytes_1::Bytes>,
  GraphQLx,
>;

fn drive_str<'inp, Output>(
  parser: impl FnOnce(&mut GraphqlxInput<'inp, StrCtx<'inp>>) -> PResult<'inp, Output, StrCtx<'inp>>,
  source: &'inp str,
) -> Result<Output, GraphqlxErrors<&'inp str>> {
  syntactic::parse::<str, Output>(parser, source)
}

fn drive_slice<'inp, Output>(
  parser: impl FnOnce(&mut GraphqlxInput<'inp, SliceCtx<'inp>>) -> PResult<'inp, Output, SliceCtx<'inp>>,
  source: &'inp [u8],
) -> Result<Output, GraphqlxErrors<&'inp [u8]>> {
  syntactic::parse::<[u8], Output>(parser, source)
}

#[cfg(feature = "bytes_1")]
fn drive_owned_bytes<'inp, Output>(
  parser: impl FnOnce(&mut GraphqlxInput<'inp, BytesCtx<'inp>>) -> PResult<'inp, Output, BytesCtx<'inp>>,
  source: &'inp ::bytes_1::Bytes,
) -> Result<Output, GraphqlxErrors<::bytes_1::Bytes>> {
  syntactic::parse::<::bytes_1::Bytes, Output>(parser, source)
}

macro_rules! accept_document {
  ($source:expr) => {{
    drive_str(syntactic::type_system_document, $source)
      .expect(concat!("str accepts fixture: ", stringify!($source)));
    drive_slice(syntactic::type_system_document, $source.as_bytes())
      .expect(concat!("slice accepts fixture: ", stringify!($source)));
  }};
}

#[test]
fn type_system_document_accepts_graphqlx_sdl_and_use_fixtures() {
  const FIXTURES: &[&str] = &[
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0001_use_group.graphqlx"),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0002_use_glob.graphqlx"),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0003_use_with_alias.graphqlx"),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0004_generics_simple.graphqlx"),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0005_generics_multiple_params.graphqlx"
    ),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0006_where_clause_simple.graphqlx"),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0007_where_clause_multiple_bounds.graphqlx"
    ),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0008_map_value_simple.graphqlx"),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0009_map_value_nested.graphqlx"),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0010_generics_with_default.graphqlx"
    ),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0011_interface_with_generics.graphqlx"
    ),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0012_path_type.graphqlx"),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0013_complex_use.graphqlx"),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0014_generics_nested.graphqlx"),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0015_extend_with_generics.graphqlx"
    ),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0017_union_with_path_types.graphqlx"
    ),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0018_union_with_path_types_and_generics.graphqlx"
    ),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0019_input_with_map_default.graphqlx"
    ),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0020_where_multiple_predicates.graphqlx"
    ),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0021_fat_arrow_in_map.graphqlx"),
  ];

  for source in FIXTURES {
    accept_document!(source);
  }
}

#[test]
fn type_system_document_preserves_use_items_generic_paths_and_descriptions() {
  let document = drive_str(
    syntactic::type_system_document,
    "use \"./domain\"::{User as DomainUser}\n\"doc\" type Box<T> where T: Node { value: T }",
  )
  .expect("type-system document");
  assert_eq!(document.definitions().len(), 2);
  assert!(document.definitions()[0].is_use());
  let ast::PackageItem::Definition(definition) = &document.definitions()[1] else {
    panic!("expected described type definition");
  };
  assert!(definition.description().is_some());
  let ast::TypeSystemDefinition::Type(ast::TypeDefinition::Object(object)) = definition.node()
  else {
    panic!("expected object type definition");
  };
  assert!("Box".equivalent(object.name().name().source()));
  assert!(object.name().generics().is_some());
  assert!(
    object
      .fields_definition()
      .expect("fields")
      .where_clause()
      .is_some()
  );
}

#[cfg(feature = "bytes_1")]
#[test]
fn type_system_direct_apis_preserve_owned_bytes() {
  let source = ::bytes_1::Bytes::from_static(b"type Box<T> { value: T }");
  let definition: ast::ObjectTypeDefinition<::bytes_1::Bytes> =
    drive_owned_bytes(ast::ObjectTypeDefinition::graphqlx, &source)
      .expect("owned Bytes object definition");
  assert_eq!(
    definition.name().name().source(),
    &::bytes_1::Bytes::from_static(b"Box")
  );
}

#[test]
fn type_system_definitions_commit_where_and_delimiter_diagnostics() {
  let error = drive_str(
    ast::ObjectTypeDefinition::graphqlx,
    "type Box<T> where T: Node",
  )
  .expect_err("where requires a field definition")
  .into_iter()
  .next()
  .expect("typed error");
  assert!(matches!(
    error.into_data(),
    ErrorData::UnexpectedToken(unexpected)
      if unexpected.expected() == &Expectation::LBrace && unexpected.found().is_none()
  ));

  let error = drive_str(syntactic::type_system_document, "type User { id: ID")
    .expect_err("unclosed fields definition")
    .into_iter()
    .next()
    .expect("unclosed error");
  assert!(matches!(
    error.into_data(),
    ErrorData::Unclosed(Unclosed::Object)
  ));

  let error = drive_str(ast::DirectiveDefinition::graphqlx, "directive @d on |")
    .expect_err("trailing directive location separator")
    .into_iter()
    .next()
    .expect("typed error");
  assert!(matches!(
    error.into_data(),
    ErrorData::UnexpectedToken(unexpected)
      if unexpected.expected() == &Expectation::Production("a directive location")
        && unexpected.found().is_none()
  ));
}

#[test]
fn separator_tails_preserve_leading_spans_and_committed_diagnostics() {
  let source = "| QUERY | FIELD";
  let locations = drive_str(ast::DirectiveLocations::graphqlx, source)
    .expect("leading directive-location separator");
  assert_eq!(locations.locations().len(), 2);
  assert_eq!(locations.span(), &SimpleSpan::new(0, source.len()));

  let locations = drive_slice(ast::DirectiveLocations::graphqlx, source.as_bytes())
    .expect("slice leading directive-location separator");
  assert_eq!(locations.locations().len(), 2);
  assert_eq!(locations.span(), &SimpleSpan::new(0, source.len()));

  let error = drive_str(ast::DirectiveLocations::graphqlx, "QUERY | type")
    .expect_err("the location after a separator remains committed")
    .into_iter()
    .next()
    .expect("typed error");
  assert!(matches!(
    error.into_data(),
    ErrorData::UnexpectedToken(unexpected)
      if unexpected.expected() == &Expectation::Production("a directive location")
        && unexpected.found().copied() == Some(SyntacticTokenKind::Identifier)
  ));

  let error = drive_str(ast::DirectiveLocations::graphqlx, "QUERY |")
    .expect_err("a trailing directive-location separator remains local")
    .into_iter()
    .next()
    .expect("typed error");
  assert!(matches!(
    error.into_data(),
    ErrorData::UnexpectedToken(unexpected)
      if unexpected.expected() == &Expectation::Production("a directive location")
        && unexpected.found().is_none()
  ));

  let object_source = "type User implements & ^::pkg::Node & Resource<T> where T: Node { id: ID }";
  let object = drive_str(ast::ObjectTypeDefinition::graphqlx, object_source)
    .expect("leading implements separator and following where clause");
  let implements = object.implements().expect("implements clause");
  assert_eq!(implements.interfaces().len(), 2);
  assert_eq!(implements.span().start(), "type User ".len());
  assert_eq!(
    implements.span().end(),
    object_source.find(" where").expect("where boundary")
  );
  assert!(
    object
      .fields_definition()
      .expect("fields definition")
      .where_clause()
      .is_some()
  );

  let members_source = "= | ^::pkg::User | Post<T>";
  let members = drive_str(ast::UnionMemberTypes::graphqlx, members_source)
    .expect("leading union-member separator");
  assert_eq!(members.members().len(), 2);
  assert_eq!(members.span(), &SimpleSpan::new(0, members_source.len()));
}

#[test]
fn described_type_system_definition_spans_optional_descriptions() {
  for source in ["\"doc\" type User", "type User"] {
    let definition = drive_str(ast::DescribedTypeSystemDefinition::graphqlx, source)
      .expect("described type-system definition");
    assert_eq!(definition.span(), &SimpleSpan::new(0, source.len()));
  }
}

#[test]
fn extension_dispatch_selects_all_named_shapes() {
  for source in [
    "extend scalar Date @specifiedBy(url: \"x\")",
    "extend type User { id: ID }",
    "extend interface Node { id: ID }",
    "extend union Search = User | Post",
    "extend enum Role { ADMIN }",
    "extend input Filter { limit: Int }",
  ] {
    drive_str(ast::TypeExtension::graphqlx, source).expect("type extension");
    drive_slice(ast::TypeExtension::graphqlx, source.as_bytes()).expect("slice type extension");
  }
}

/// Draft §3.13 and §3.13.6 in GraphQLx's own name binding: a directive definition's directives
/// sit after its arguments and before `repeatable`, its locations keep their trailing `where`, and
/// a directive extension names its target with an extension path.
#[test]
fn a_directive_definition_carries_its_own_directives_and_an_extension_adds_more() {
  let source = "directive @tag<T>(x: T) @meta(level: 1) @ns::other repeatable \
                on FIELD | DIRECTIVE_DEFINITION where T: Node";
  let definition =
    drive_str(ast::DirectiveDefinition::graphqlx, source).expect("directive definition");
  let directives = definition
    .directives()
    .expect("the definition's own directives");
  assert_eq!(directives.directives().len(), 2);
  assert!(definition.repeatable());
  assert_eq!(
    definition
      .locations()
      .target()
      .locations()
      .iter()
      .map(ast::Location::as_str)
      .collect::<Vec<_>>(),
    ["FIELD", "DIRECTIVE_DEFINITION"]
  );
  assert!(definition.locations().where_clause().is_some());
  assert!(
    drive_str(
      ast::DirectiveDefinition::graphqlx,
      "directive @tag repeatable @meta on FIELD"
    )
    .is_err(),
    "the directives come before `repeatable`"
  );

  let source = "extend directive @ns::tag @meta(level: 1) @other";
  let extension =
    drive_str(ast::DirectiveExtension::graphqlx, source).expect("directive extension");
  assert_eq!(extension.span(), &SimpleSpan::new(0, source.len()));
  assert_eq!(extension.name().path().segments().len(), 2);
  assert_eq!(extension.directives().directives().len(), 2);
  let extension =
    drive_str(ast::TypeSystemExtension::graphqlx, source).expect("type-system extension");
  assert!(extension.is_directive());
  assert!(
    drive_str(ast::TypeExtension::graphqlx, source).is_err(),
    "a directive extension is not a type extension"
  );
  for source in [
    "extend directive @tag",
    "extend directive tag @meta",
    "extend directive @tag @meta(level: $v)",
  ] {
    assert!(
      drive_str(ast::DirectiveExtension::graphqlx, source).is_err(),
      "{source:?} is refused"
    );
  }
}

/// A committed definition or extension phase names the production it expected: under
/// `morandi::syntax::unexpected-token` where a token stood in its place, and under
/// `morandi::syntax::unexpected-end-of-input` where the source ended there.
#[test]
fn a_rejected_phase_names_the_production_it_expected() {
  use std::string::{String, ToString};

  use morandi_lexer::SyntaxErrorKind;
  use tokora::diagnostic::{Code, Diagnose};

  /// The code and the sentence of the one error a refused fixture reports.
  fn refusal<O>(result: Result<O, GraphqlxErrors<&str>>) -> (Code, String) {
    let Err(errors) = result else {
      panic!("the fixture should be refused");
    };
    let error = errors
      .into_iter()
      .next()
      .expect("the fatal context reports one error");
    (error.code(), error.to_string())
  }

  let token = SyntaxErrorKind::UnexpectedToken;
  let end = SyntaxErrorKind::UnexpectedEndOfInput;

  for (what, (code, rendered), kind, expected) in [
    (
      "an entry opened by no keyword",
      refusal(drive_str(
        ast::TypeSystemDefinitionOrExtension::graphqlx,
        "1",
      )),
      token,
      "unexpected integer, expected a type-system definition or an extension",
    ),
    (
      "an entry named by no keyword",
      refusal(drive_str(
        ast::TypeSystemDefinitionOrExtension::graphqlx,
        "foo",
      )),
      token,
      "unexpected name, expected a type-system definition or an extension",
    ),
    (
      "a type definition named by no keyword",
      refusal(drive_str(ast::TypeDefinition::graphqlx, "foo")),
      token,
      "unexpected name, expected a type definition",
    ),
    (
      "a type definition opened by no keyword",
      refusal(drive_str(ast::TypeDefinition::graphqlx, "1")),
      token,
      "unexpected integer, expected a type definition",
    ),
    (
      "an extension of a shape that is not a type",
      refusal(drive_str(ast::TypeExtension::graphqlx, "extend foo")),
      token,
      "unexpected name, expected a type extension",
    ),
    (
      "an extension that no shape follows",
      refusal(drive_str(ast::TypeExtension::graphqlx, "extend 1")),
      token,
      "unexpected integer, expected a type extension",
    ),
    (
      "a type-system extension of no shape",
      refusal(drive_str(ast::TypeSystemExtension::graphqlx, "extend foo")),
      token,
      "unexpected name, expected a type-system extension",
    ),
    (
      "a type-system extension that no shape follows",
      refusal(drive_str(ast::TypeSystemExtension::graphqlx, "extend 1")),
      token,
      "unexpected integer, expected a type-system extension",
    ),
    (
      "a union extension that adds nothing",
      refusal(drive_str(
        ast::UnionTypeExtension::graphqlx,
        "extend union U",
      )),
      end,
      "unexpected end of input, expected `implements`, directives or union member types",
    ),
    (
      "an enum extension that adds nothing",
      refusal(drive_str(ast::EnumTypeExtension::graphqlx, "extend enum E")),
      end,
      "unexpected end of input, expected `implements`, directives or an enum values definition",
    ),
    (
      "an input extension that adds nothing",
      refusal(drive_str(
        ast::InputObjectTypeExtension::graphqlx,
        "extend input I",
      )),
      end,
      "unexpected end of input, expected `implements`, directives or an input fields definition",
    ),
    (
      "a scalar extension that adds nothing",
      refusal(drive_str(
        ast::ScalarTypeExtension::graphqlx,
        "extend scalar S",
      )),
      end,
      "unexpected end of input, expected `implements` or directives",
    ),
    (
      "a schema extension that adds nothing",
      refusal(drive_str(ast::SchemaExtension::graphqlx, "extend schema")),
      end,
      "unexpected end of input, expected directives or a root operation types definition",
    ),
    (
      "a directive extension that adds nothing",
      refusal(drive_str(
        ast::DirectiveExtension::graphqlx,
        "extend directive @tag",
      )),
      end,
      "unexpected end of input, expected `@`",
    ),
    (
      "a root operation with no operation type",
      refusal(drive_str(ast::RootOperationTypeDefinition::graphqlx, "")),
      end,
      "unexpected end of input, expected `query`, `mutation` or `subscription`",
    ),
  ] {
    assert_eq!(code, kind.code(), "{what}");
    assert_eq!(rendered, expected, "{what}");
  }
}

/// What a root says of a text: that it reads it, or where it refuses it and what it wants there.
type Verdict = Result<(), (usize, Expectation)>;

fn verdict<Output>(read: Result<Output, GraphqlxErrors<&str>>) -> Verdict {
  read.map(drop).map_err(|errors| {
    let error = errors.into_iter().next().expect("a refusal has an error");
    let at = error.span().start();
    match error.into_data() {
      ErrorData::UnexpectedToken(unexpected) => (at, *unexpected.expected()),
      other => panic!("not an unexpected token: {other:?}"),
    }
  })
}

/// The three roots over one text each: a request's, a type system's, and a package's, which reads
/// what the second does and each operation and fragment that its keyword begins.
#[test]
fn a_packages_root_reads_the_type_system_and_operations_beside_it() {
  const REQUEST: Expectation = Expectation::Production("a use item or an executable definition");
  const TYPES: Expectation =
    Expectation::Production("a use item, a module, a type-system definition or an extension");
  const DESCRIBED: Expectation = Expectation::Production("a type-system definition");
  let rows: &[(&str, Verdict, Verdict, Verdict)] = &[
    ("use ~::a::{B}", Ok(()), Ok(()), Ok(())),
    ("type A", Err((0, REQUEST)), Ok(()), Ok(())),
    ("const N: i32 = 1", Err((0, REQUEST)), Ok(()), Ok(())),
    ("query Q { a }", Ok(()), Err((0, TYPES)), Ok(())),
    ("mutation { a }", Ok(()), Err((0, TYPES)), Ok(())),
    (
      "subscription S<T> where T: B { a }",
      Ok(()),
      Err((0, TYPES)),
      Ok(()),
    ),
    (
      "fragment<U> F<U> on P<U> { a }",
      Ok(()),
      Err((0, TYPES)),
      Ok(()),
    ),
    ("\"d\" query Q { a }", Ok(()), Err((4, DESCRIBED)), Ok(())),
    (
      "type A query Q { a } type B",
      Err((0, REQUEST)),
      Err((7, TYPES)),
      Ok(()),
    ),
    (
      "mod m { fragment F on T { a } }",
      Err((0, REQUEST)),
      Err((8, TYPES)),
      Ok(()),
    ),
    // Behind a value and behind a clause, whose ends the next item's keyword is.
    (
      "const P: C = RED query Q { a }",
      Err((0, REQUEST)),
      Err((17, TYPES)),
      Ok(()),
    ),
    (
      "type A<T> = T where T: B fragment<U> F on C { a }",
      Err((0, REQUEST)),
      Err((37, Expectation::Colon)),
      Ok(()),
    ),
  ];
  for &(text, request, types, package) in rows {
    assert_eq!(
      verdict(drive_str(syntactic::executable_document, text)),
      request,
      "{text}"
    );
    assert_eq!(
      verdict(drive_str(syntactic::type_system_document, text)),
      types,
      "{text}"
    );
    assert_eq!(
      verdict(drive_str(syntactic::package_document, text)),
      package,
      "{text}"
    );
    let bytes = drive_slice(syntactic::package_document, text.as_bytes());
    assert_eq!(bytes.is_ok(), package.is_ok(), "{text}");
  }
}

/// A `{` in an item's place is refused at a package's root with what is missing, a name; and behind
/// a value that a typed object could go on with it is refused as a type system's root refuses it,
/// against the block that is wanted there.
#[test]
fn a_packages_root_reads_no_shorthand() {
  for (text, at, wanted) in [
    ("{ a }", 0, Expectation::NamedOperation),
    ("type A { a: Int } { a }", 18, Expectation::NamedOperation),
    ("\"d\" { a }", 4, Expectation::NamedOperation),
    ("mod m { { a } }", 8, Expectation::NamedOperation),
    (
      "const P: Point = Point { x: 1 }",
      23,
      Expectation::BlockAtItemEnd,
    ),
    (
      "mod m { const P: Point = Point { x: 1 } }",
      31,
      Expectation::BlockAtItemEnd,
    ),
  ] {
    let read = drive_str(syntactic::package_document, text);
    assert_eq!(verdict(read), Err((at, wanted)), "{text}");
  }
  let error = drive_str(syntactic::package_document, "{ a }")
    .expect_err("a shorthand has no name")
    .into_iter()
    .next()
    .expect("typed error");
  assert_eq!(
    std::format!("{error}"),
    "unexpected `{`, expected an operation with a name, `query Name { … }`, since a program calls it \
     by that"
  );
}

/// An operation or a fragment is an item with its description in its span, in the document and in a
/// module alike, in the order of the text.
#[test]
fn a_packages_operations_and_fragments_are_items() {
  let text = "type A { a: Int }\n\"Asks.\" query Q { a }\nmod m { fragment F on A { a } }";
  let document = drive_str(syntactic::package_document, text).expect("a package's document");
  let [types, query, module] = document.definitions() else {
    panic!("three items: {document:?}");
  };
  assert!(types.is_definition());
  let described = query.unwrap_executable_ref();
  assert!(described.description().is_some());
  assert!(described.node().is_operation());
  assert_eq!(query.span(), described.span());
  assert_eq!(
    &text[query.span().start()..query.span().end()],
    "\"Asks.\" query Q { a }"
  );
  let [fragment] = module.unwrap_mod_ref().items() else {
    panic!("one item: {module:?}");
  };
  assert!(fragment.unwrap_executable_ref().node().is_fragment());
}

/// A package's document without operations and fragments is the type-system document of its text.
#[test]
fn a_packages_root_reads_a_type_system_as_that_root_does() {
  for text in [
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0001_use_group.graphqlx"),
    include_str!("../../../../tests/fixtures/parser/graphqlx/ok/0006_where_clause_simple.graphqlx"),
    include_str!(
      "../../../../tests/fixtures/parser/graphqlx/ok/0011_interface_with_generics.graphqlx"
    ),
    "mod a { mod b { type T } } extend type T @d const X: i32 = const { 1 + 2 }",
    "type",
    "type A {",
    "",
    "extend query Q { a }",
  ] {
    let (types, package) = (
      drive_str(syntactic::type_system_document, text),
      drive_str(syntactic::package_document, text),
    );
    match (types, package) {
      (Ok(types), Ok(package)) => assert_eq!(types, package, "{text}"),
      (Err(types), Err(package)) => {
        let spans = [&types, &package]
          .map(|errors| errors.iter().map(|error| error.span()).collect::<Vec<_>>());
        assert_eq!(spans[0], spans[1], "{text}");
      }
      (types, package) => panic!("{text}: {types:?} and {package:?}"),
    }
  }
}

/// `PackageDocument::graphqlx` and `PackageItem::graphqlx` read a whole package (operations,
/// fragments, and modules holding them), while `type_system_document` and `type_system_item`
/// refuse those same inputs.
#[test]
fn package_methods_read_executables_while_type_system_functions_refuse_them() {
  for text in [
    "query Q { f }",
    "fragment F on T { f }",
    "mod m { query Q { f } }",
    "mod m { fragment F on T { f } }",
  ] {
    let doc = drive_str(ast::PackageDocument::graphqlx, text).expect(text);
    assert_eq!(doc.definitions().len(), 1, "{text}");
    assert!(
      drive_slice(ast::PackageDocument::graphqlx, text.as_bytes()).is_ok(),
      "{text}"
    );
    let item = drive_str(ast::PackageItem::graphqlx, text).expect(text);
    assert_eq!(doc.definitions()[0], item, "{text}");
    assert!(
      drive_slice(ast::PackageItem::graphqlx, text.as_bytes()).is_ok(),
      "{text}"
    );
    assert!(
      drive_str(syntactic::type_system_document, text).is_err(),
      "{text}"
    );
    assert!(
      drive_slice(syntactic::type_system_document, text.as_bytes()).is_err(),
      "{text}"
    );
    assert!(
      drive_str(syntactic::definition::type_system_item, text).is_err(),
      "{text}"
    );
    assert!(
      drive_slice(syntactic::definition::type_system_item, text.as_bytes()).is_err(),
      "{text}"
    );
  }
}

#[test]
fn field_definition_handles_all_optional_combinations_and_errors() {
  struct Case {
    source: &'static str,
    described: bool,
    has_args: bool,
    has_default: bool,
    directives: usize,
  }

  let cases = [
    Case {
      source: "id: ID!",
      described: false,
      has_args: false,
      has_default: false,
      directives: 0,
    },
    Case {
      source: "\"doc\" name: String",
      described: true,
      has_args: false,
      has_default: false,
      directives: 0,
    },
    Case {
      source: "\"\"\"doc\"\"\" title: String",
      described: true,
      has_args: false,
      has_default: false,
      directives: 0,
    },
    Case {
      source: "count: Int = 0",
      described: false,
      has_args: false,
      has_default: true,
      directives: 0,
    },
    Case {
      source: "tag: String @a @b(x: 1)",
      described: false,
      has_args: false,
      has_default: false,
      directives: 2,
    },
    Case {
      source: "\"doc\" rank: Int = 1 @a @b",
      described: true,
      has_args: false,
      has_default: true,
      directives: 2,
    },
    Case {
      source: "find(id: ID!): User",
      described: false,
      has_args: true,
      has_default: false,
      directives: 0,
    },
    Case {
      source: "find(id: ID!): Int = 1",
      described: false,
      has_args: true,
      has_default: true,
      directives: 0,
    },
    Case {
      source: "find(id: ID!): User @a",
      described: false,
      has_args: true,
      has_default: false,
      directives: 1,
    },
    Case {
      source: "\"doc\" find(id: ID!): Int = 1 @a",
      described: true,
      has_args: true,
      has_default: true,
      directives: 1,
    },
  ];

  for case in cases {
    let field = drive_str(ast::FieldDefinition::graphqlx, case.source).expect(case.source);
    assert_eq!(
      field.span(),
      &SimpleSpan::new(0, case.source.len()),
      "{}",
      case.source
    );
    assert_eq!(field.node().span(), field.span(), "{}", case.source);
    assert_eq!(
      field.description().is_some(),
      case.described,
      "{}",
      case.source
    );
    assert_eq!(
      field.node().arguments_definition().is_some(),
      case.has_args,
      "{}",
      case.source
    );
    assert_eq!(
      field.node().default_value().is_some(),
      case.has_default,
      "{}",
      case.source
    );
    assert_eq!(
      field
        .node()
        .directives()
        .map_or(0, |dirs| dirs.directives().len()),
      case.directives,
      "{}",
      case.source
    );

    let field_bytes =
      drive_slice(ast::FieldDefinition::graphqlx, case.source.as_bytes()).expect(case.source);
    assert_eq!(field_bytes.span(), field.span(), "{}", case.source);

    let enclosed = std::format!("{{{}}}", case.source);
    let fields = drive_str(ast::FieldsDefinition::graphqlx, &enclosed).expect(&enclosed);
    assert_eq!(fields.field_definitions().len(), 1, "{enclosed}");
    let member = &fields.field_definitions()[0];
    assert_eq!(
      member.span(),
      &SimpleSpan::new(1, 1 + case.source.len()),
      "{enclosed}"
    );
    assert_eq!(member.description().is_some(), case.described, "{enclosed}");
    assert_eq!(
      member.node().arguments_definition().is_some(),
      case.has_args,
      "{enclosed}"
    );
    assert_eq!(
      member.node().default_value().is_some(),
      case.has_default,
      "{enclosed}"
    );
    assert_eq!(
      member
        .node()
        .directives()
        .map_or(0, |dirs| dirs.directives().len()),
      case.directives,
      "{enclosed}"
    );

    let fields_bytes =
      drive_slice(ast::FieldsDefinition::graphqlx, enclosed.as_bytes()).expect(&enclosed);
    assert_eq!(fields_bytes.field_definitions().len(), 1, "{enclosed}");
  }

  for (source, expected, found, span) in [
    ("", Expectation::Name, None, SimpleSpan::new(0, 0)),
    (
      ":",
      Expectation::Name,
      Some(SyntacticTokenKind::Colon),
      SimpleSpan::new(0, 1),
    ),
    (
      "\"doc\" :",
      Expectation::Name,
      Some(SyntacticTokenKind::Colon),
      SimpleSpan::new(6, 7),
    ),
    (
      "f Int",
      Expectation::Colon,
      Some(SyntacticTokenKind::Identifier),
      SimpleSpan::new(2, 5),
    ),
    (
      "f(a: Int) Int",
      Expectation::Colon,
      Some(SyntacticTokenKind::Identifier),
      SimpleSpan::new(10, 13),
    ),
  ] {
    let error = drive_str(ast::FieldDefinition::graphqlx, source)
      .expect_err(source)
      .into_iter()
      .next()
      .expect("typed error");
    assert_eq!(error.span(), span, "{source}");
    assert!(
      matches!(
        error.into_data(),
        ErrorData::UnexpectedToken(unexpected)
          if unexpected.expected() == &expected && unexpected.found().copied() == found
      ),
      "{source}"
    );
  }

  let empty_err = drive_str(ast::FieldsDefinition::graphqlx, "{}")
    .expect_err("empty fields definition")
    .into_iter()
    .next()
    .expect("typed error");
  assert_eq!(empty_err.span(), SimpleSpan::new(1, 2));
  assert!(matches!(
    empty_err.into_data(),
    ErrorData::UnexpectedToken(unexpected)
      if unexpected.expected() == &Expectation::Name
        && unexpected.found().copied() == Some(SyntacticTokenKind::RBrace)
  ));

  assert!(drive_str(ast::FieldDefinition::graphqlx, "f: Int = 1 + 2").is_err());
  assert!(drive_str(ast::FieldsDefinition::graphqlx, "{ f: Int = 1 + 2 }").is_err());
}
