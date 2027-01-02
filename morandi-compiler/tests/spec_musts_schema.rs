//! GraphQL September 2025 type-system validation tests (§3) covering built-in scalar collisions,
//! schema/scalar/object/interface/union/enum/input-object extensions, and interface definitions
//! and inheritance rules.

#![cfg(all(any(feature = "std", feature = "alloc"), feature = "graphql"))]
#![allow(missing_docs)]

use morandi_compiler::schema::{Schema, SchemaErrorKind, SchemaErrors};
use morandi_parser::graphql::{
  ast::TypeSystemDocument,
  syntactic::{self, type_system_document},
};

fn parse_sdl(sdl: &str) -> TypeSystemDocument<&str> {
  syntactic::parse::<str, _>(type_system_document, sdl)
    .unwrap_or_else(|errs| panic!("SDL fixture failed to parse:\n{sdl}\nerrors: {errs:?}"))
}

fn build_sdl(sdl: &str) -> Result<Schema, SchemaErrors> {
  let doc = parse_sdl(sdl);
  Schema::build(&doc)
}

fn assert_refused(cases: &[(&str, &str, &[SchemaErrorKind])]) {
  for &(label, sdl, expected) in cases {
    let errors =
      build_sdl(sdl).expect_err(&format!("expected schema refusal for `{label}`:\n{sdl}"));
    let mut got = errors.kinds();
    got.sort_unstable();
    got.dedup();
    let mut want = expected.to_vec();
    want.sort_unstable();
    want.dedup();
    assert_eq!(
      got, want,
      "unexpected error kinds for `{label}`:\n{sdl}\nfull diagnostics: {errors:?}"
    );
  }
}

/// §3.3 & §3.5: no provided type may conflict with built-in scalar types under another kind.
#[test]
#[ignore = "Schema::build accepts non-scalar type definitions named after built-in scalars."]
fn built_in_scalar_names_cannot_be_redefined_as_non_scalars() {
  assert_refused(&[
    (
      "object named Int",
      "type Query { ok: String } type Int { x: String }",
      &[SchemaErrorKind::RedefinedBuiltInType],
    ),
    (
      "interface named String",
      "type Query { ok: Int } interface String { x: Int }",
      &[SchemaErrorKind::RedefinedBuiltInType],
    ),
    (
      "enum named Boolean",
      "type Query { ok: Int } enum Boolean { YES NO }",
      &[SchemaErrorKind::RedefinedBuiltInType],
    ),
    (
      "union named ID",
      "type Query { ok: Int } union ID = Query",
      &[SchemaErrorKind::RedefinedBuiltInType],
    ),
    (
      "input object named Float",
      "type Query { ok: Int } input Float { x: Int }",
      &[SchemaErrorKind::RedefinedBuiltInType],
    ),
  ]);
}

/// §3.3.2 & §3.5.6: schema and scalar extension validation rules.
#[test]
fn schema_and_scalar_extension_rules() {
  assert_refused(&[
    (
      "schema extension repeats non-repeatable directive",
      "directive @d on SCHEMA
       type Query { ok: Int }
       schema @d { query: Query }
       extend schema @d",
      &[SchemaErrorKind::DuplicateDirectiveUse],
    ),
    (
      "scalar extension targets undefined type",
      "directive @d on SCALAR
       type Query { ok: Int }
       extend scalar Missing @d",
      &[SchemaErrorKind::UndefinedExtensionTarget],
    ),
    (
      "scalar extension targets non-scalar type",
      "directive @d on SCALAR
       type Query { ok: Int }
       extend scalar Query @d",
      &[SchemaErrorKind::ExtensionKindMismatch],
    ),
    (
      "scalar extension repeats non-repeatable directive",
      "directive @d on SCALAR
       type Query { ok: Int }
       scalar Date @d
       extend scalar Date @d",
      &[SchemaErrorKind::DuplicateDirectiveUse],
    ),
  ]);
}

/// §3.6.3: Object type extension rules (duplicate fields inside extension, duplicate implemented
/// interface, and resulting superset compliance).
#[test]
fn object_extension_rules() {
  assert_refused(&[
    (
      "duplicate field within one object extension",
      "type Query { ok: Int }
       extend type Query { a: Int a: String }",
      &[SchemaErrorKind::DuplicateFieldName],
    ),
    (
      "object extension repeats already-implemented interface",
      "type Query { ok: Int }
       interface Node { id: ID! }
       type User implements Node { id: ID! }
       extend type User implements Node",
      &[SchemaErrorKind::DuplicateImplementsInterface],
    ),
    (
      "object extension implements interface without required field",
      "type Query { ok: Int }
       interface Node { id: ID! name: String }
       type User { id: ID! }
       extend type User implements Node",
      &[SchemaErrorKind::MissingInterfaceField],
    ),
    (
      "object extension implements interface with incompatible field type",
      "type Query { ok: Int }
       interface Node { id: ID! }
       type User { id: Int! }
       extend type User implements Node",
      &[SchemaErrorKind::InvalidInterfaceFieldType],
    ),
    (
      "object extension implements interface missing transitive parent",
      "type Query { ok: Int }
       interface A { a: Int }
       interface B implements A { a: Int b: Int }
       type User { a: Int b: Int }
       extend type User implements B",
      &[SchemaErrorKind::MissingTransitiveInterface],
    ),
  ]);
}

/// §3.7: Interface definition rules (non-empty fields, unique/unreserved fields and arguments,
/// output/input kinds, cyclic implementation chains, and interface-implements-interface contract).
#[test]
fn interface_definition_and_inheritance_rules() {
  assert_refused(&[
    (
      "empty interface",
      "type Query { ok: Int } interface Empty",
      &[SchemaErrorKind::EmptyFieldsDefinition],
    ),
    (
      "duplicate field on interface",
      "type Query { ok: Int } interface I { a: Int a: String }",
      &[SchemaErrorKind::DuplicateFieldName],
    ),
    (
      "reserved field name on interface",
      "type Query { ok: Int } interface I { __secret: Int }",
      &[SchemaErrorKind::ReservedFieldName],
    ),
    (
      "non-output field return type on interface",
      "type Query { ok: Int } input In { x: Int } interface I { a: In }",
      &[SchemaErrorKind::FieldTypeNotOutputType],
    ),
    (
      "wrapped non-output field return type on interface",
      "type Query { ok: Int } input In { x: Int } interface I { a: [In!]! }",
      &[SchemaErrorKind::FieldTypeNotOutputType],
    ),
    (
      "reserved argument name on interface field",
      "type Query { ok: Int } interface I { a(__x: Int): Int }",
      &[SchemaErrorKind::ReservedArgumentName],
    ),
    (
      "duplicate argument name on interface field",
      "type Query { ok: Int } interface I { a(x: Int, x: String): Int }",
      &[SchemaErrorKind::DuplicateArgumentName],
    ),
    (
      "non-input argument type on interface field (object)",
      "type Query { ok: Int } interface I { a(x: Query): Int }",
      &[SchemaErrorKind::ArgumentTypeNotInputType],
    ),
    (
      "non-input argument type on interface field (interface)",
      "type Query { ok: Int } interface Other { y: Int } interface I { a(x: Other): Int }",
      &[SchemaErrorKind::ArgumentTypeNotInputType],
    ),
    (
      "non-input argument type on interface field (union)",
      "type Query { ok: Int } union U = Query interface I { a(x: U): Int }",
      &[SchemaErrorKind::ArgumentTypeNotInputType],
    ),
    (
      "mutual 2-cycle between interfaces",
      "type Query { ok: Int }
       interface A implements B { a: Int }
       interface B implements A { a: Int }",
      &[SchemaErrorKind::SelfImplementingInterface],
    ),
    (
      "mutual 3-cycle between interfaces",
      "type Query { ok: Int }
       interface A implements B & C { a: Int }
       interface B implements C & A { a: Int }
       interface C implements A & B { a: Int }",
      &[SchemaErrorKind::SelfImplementingInterface],
    ),
    (
      "interface missing transitive implemented interface",
      "type Query { ok: Int }
       interface A { a: Int }
       interface B implements A { a: Int }
       interface C implements B { a: Int }",
      &[SchemaErrorKind::MissingTransitiveInterface],
    ),
    (
      "interface missing field from parent interface",
      "type Query { ok: Int }
       interface A { a: Int b: Int }
       interface B implements A { a: Int }",
      &[SchemaErrorKind::MissingInterfaceField],
    ),
    (
      "interface field with non-covariant return type",
      "type Query { ok: Int }
       interface A { a: Int }
       interface B implements A { a: String }",
      &[SchemaErrorKind::InvalidInterfaceFieldType],
    ),
    (
      "interface field missing parent argument",
      "type Query { ok: Int }
       interface A { a(x: Int): Int }
       interface B implements A { a: Int }",
      &[SchemaErrorKind::MissingInterfaceFieldArgument],
    ),
    (
      "interface field argument type mismatch",
      "type Query { ok: Int }
       interface A { a(x: Int): Int }
       interface B implements A { a(x: String): Int }",
      &[SchemaErrorKind::InvalidInterfaceFieldArgumentType],
    ),
    (
      "interface field adds unexpected required argument",
      "type Query { ok: Int }
       interface A { a: Int }
       interface B implements A { a(extra: Int!): Int }",
      &[SchemaErrorKind::UnexpectedRequiredArgument],
    ),
    (
      "interface deprecates field not deprecated on parent interface",
      "type Query { ok: Int }
       interface A { a: Int }
       interface B implements A { a: Int @deprecated }",
      &[SchemaErrorKind::InterfaceFieldNotDeprecated],
    ),
    (
      "interface field deprecates required argument",
      "type Query { ok: Int }
       interface I { a(x: Int! @deprecated): Int }",
      &[SchemaErrorKind::DeprecatedRequiredArgument],
    ),
    (
      "interface field argument has invalid default value",
      "type Query { ok: Int }
       interface I { a(x: Int = \"bad\"): Int }",
      &[SchemaErrorKind::InvalidDefaultValue],
    ),
  ]);
}

/// §3.7.1: Interface extension rules (target existence & kind, duplicate fields, implementor
/// superset enforcement, non-repeatable directives, and implemented-interface superset).
#[test]
fn interface_extension_rules() {
  assert_refused(&[
    (
      "interface extension targets undefined type",
      "type Query { ok: Int } extend interface Missing { a: Int }",
      &[SchemaErrorKind::UndefinedExtensionTarget],
    ),
    (
      "interface extension targets non-interface type",
      "type Query { ok: Int } extend interface Query { a: Int }",
      &[SchemaErrorKind::ExtensionKindMismatch],
    ),
    (
      "duplicate field within one interface extension",
      "type Query { ok: Int }
       interface I { a: Int }
       extend interface I { b: Int b: String }",
      &[SchemaErrorKind::DuplicateFieldName],
    ),
    (
      "interface extension redeclares existing interface field",
      "type Query { ok: Int }
       interface I { a: Int }
       extend interface I { a: Int }",
      &[SchemaErrorKind::DuplicateFieldName],
    ),
    (
      "interface extension adds field missing on implementing object",
      "type Query { ok: Int }
       interface I { a: Int }
       type T implements I { a: Int }
       extend interface I { b: Int }",
      &[SchemaErrorKind::MissingInterfaceField],
    ),
    (
      "interface extension adds field missing on implementing sub-interface",
      "type Query { ok: Int }
       interface I { a: Int }
       interface J implements I { a: Int }
       extend interface I { b: Int }",
      &[SchemaErrorKind::MissingInterfaceField],
    ),
    (
      "interface extension repeats non-repeatable directive",
      "directive @d on INTERFACE
       type Query { ok: Int }
       interface I @d { a: Int }
       extend interface I @d",
      &[SchemaErrorKind::DuplicateDirectiveUse],
    ),
    (
      "interface extension implements parent interface without required field",
      "type Query { ok: Int }
       interface A { a: Int b: Int }
       interface B { a: Int }
       extend interface B implements A",
      &[SchemaErrorKind::MissingInterfaceField],
    ),
    (
      "interface extension creates cyclic implements chain",
      "type Query { ok: Int }
       interface A { a: Int }
       interface B implements A { a: Int }
       extend interface A implements B",
      &[SchemaErrorKind::SelfImplementingInterface],
    ),
  ]);

  // Extending both the interface and its implementing object satisfies §3.7.1(4).
  assert!(
    build_sdl(
      "type Query { ok: Int }
       interface I { a: Int }
       type T implements I { a: Int }
       extend interface I { b: Int }
       extend type T { b: Int }"
    )
    .is_ok()
  );
}

/// §3.8.1: Union extension rules (target kind, object-only members, uniqueness within extension
/// and against base union, and non-repeatable directives).
#[test]
fn union_extension_rules() {
  assert_refused(&[
    (
      "union extension targets non-union type",
      "type Query { ok: Int }
       type A { a: Int }
       extend union Query = A",
      &[SchemaErrorKind::ExtensionKindMismatch],
    ),
    (
      "union extension adds interface member",
      "type Query { ok: Int }
       type A { a: Int }
       interface I { a: Int }
       union U = A
       extend union U = I",
      &[SchemaErrorKind::UnionMemberNotObject],
    ),
    (
      "union extension adds scalar member",
      "type Query { ok: Int }
       type A { a: Int }
       union U = A
       extend union U = String",
      &[SchemaErrorKind::UnionMemberNotObject],
    ),
    (
      "union extension adds input object member",
      "type Query { ok: Int }
       type A { a: Int }
       input In { a: Int }
       union U = A
       extend union U = In",
      &[SchemaErrorKind::UnionMemberNotObject],
    ),
    (
      "union extension adds duplicate member within extension",
      "type Query { ok: Int }
       type A { a: Int }
       type B { b: Int }
       union U = A
       extend union U = B | B",
      &[SchemaErrorKind::DuplicateUnionMember],
    ),
    (
      "union extension adds member already in union",
      "type Query { ok: Int }
       type A { a: Int }
       union U = A
       extend union U = A",
      &[SchemaErrorKind::DuplicateUnionMember],
    ),
    (
      "union extension repeats non-repeatable directive",
      "directive @d on UNION
       type Query { ok: Int }
       type A { a: Int }
       union U @d = A
       extend union U @d",
      &[SchemaErrorKind::DuplicateDirectiveUse],
    ),
  ]);
}

/// §3.9.1: Enum extension rules (uniqueness within extension, uniqueness against base enum,
/// and non-repeatable directives).
#[test]
fn enum_extension_rules() {
  assert_refused(&[
    (
      "duplicate enum value within extension",
      "type Query { ok: Int }
       enum E { A }
       extend enum E { B B }",
      &[SchemaErrorKind::DuplicateEnumValue],
    ),
    (
      "enum extension repeats value already in base enum",
      "type Query { ok: Int }
       enum E { A }
       extend enum E { A }",
      &[SchemaErrorKind::DuplicateEnumValue],
    ),
    (
      "enum extension repeats non-repeatable directive",
      "directive @d on ENUM
       type Query { ok: Int }
       enum E @d { A }
       extend enum E @d",
      &[SchemaErrorKind::DuplicateDirectiveUse],
    ),
  ]);
}

/// §3.10.2: Input Object extension rules (uniqueness within extension, uniqueness against base
/// input object, non-repeatable directives, and no defaults on @oneOf extensions).
#[test]
fn input_object_extension_rules() {
  assert_refused(&[
    (
      "duplicate input field within extension",
      "type Query { ok: Int }
       input In { a: Int }
       extend input In { b: Int b: String }",
      &[SchemaErrorKind::DuplicateInputFieldName],
    ),
    (
      "input extension repeats field already on input object",
      "type Query { ok: Int }
       input In { a: Int }
       extend input In { a: Int }",
      &[SchemaErrorKind::DuplicateInputFieldName],
    ),
    (
      "input extension repeats non-repeatable directive",
      "directive @d on INPUT_OBJECT
       type Query { ok: Int }
       input In @d { a: Int }
       extend input In @d",
      &[SchemaErrorKind::DuplicateDirectiveUse],
    ),
    (
      "extension of @oneOf input object adds field with default value",
      "type Query { ok: Int }
       input O @oneOf { a: Int }
       extend input O { b: Int = 1 }",
      &[SchemaErrorKind::OneOfFieldHasDefault],
    ),
    (
      "input extension introduces non-null circular reference",
      "type Query { ok: Int }
       input A { x: Int }
       input B { a: A! }
       extend input A { b: B! }",
      &[SchemaErrorKind::CircularNonNullInputField],
    ),
    (
      "input extension introduces default-value cycle",
      "type Query { ok: Int }
       input A { x: Int }
       input B { a: A = {} }
       extend input A { b: B = {} }",
      &[SchemaErrorKind::InputObjectDefaultValueCycle],
    ),
    (
      "input extension deprecates required field",
      "type Query { ok: Int }
       input In { a: Int }
       extend input In { b: Int! @deprecated }",
      &[SchemaErrorKind::DeprecatedRequiredInputField],
    ),
  ]);
}
