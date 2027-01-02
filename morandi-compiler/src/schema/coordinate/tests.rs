use std::string::ToString;

use morandi_parser::graphql::{
  parse_schema_coordinate,
  syntactic::{self, type_system_document},
};
use tokora::SimpleSpan;

use super::{CoordinateError, SchemaElement};
use crate::schema::{Schema, TypeKind};

const SDL: &str = r#"
  """The root query."""
  type Query {
    searchBusiness(criteria: SearchCriteria!, limit: Int = 10): [Business]
    node(id: ID!): Node
    entity: SearchEntity
  }

  interface Node {
    id: ID!
    label(locale: String = "en"): String
  }

  input SearchCriteria {
    name: String
    filter: SearchFilter = OPEN_NOW
  }

  enum SearchFilter {
    """Currently open."""
    OPEN_NOW
    DELIVERS_TAKEOUT
    VEGETARIAN_MENU
  }

  type Business implements Node {
    id: ID!
    label(locale: String = "en"): String
    name: String
    email: String @private(scope: "loggedIn")
  }

  union SearchEntity = Business

  scalar DateTime

  directive @private(scope: String! = "default") on FIELD_DEFINITION
"#;

fn schema() -> Schema {
  let doc = syntactic::parse(type_system_document, SDL).expect("SDL parses");
  Schema::build(&doc).expect("SDL builds")
}

#[test]
fn resolves_all_seven_element_kinds_and_indexes_metadata() {
  let s = schema();

  // 1. Named type (user + built-in referenced + built-in unreferenced).
  let elem = s
    .resolve_coordinate(&parse_schema_coordinate("Business").unwrap())
    .unwrap();
  let SchemaElement::Type { id, def } = elem else {
    panic!("expected Type, got {elem:?}");
  };
  assert_eq!(s.name(def.name()), "Business");
  assert_eq!(def.kind(), TypeKind::Object);
  assert_eq!(elem.type_id(), Some(id));

  for builtin in ["Int", "Float", "String", "Boolean", "ID"] {
    let elem = s
      .resolve_coordinate(&parse_schema_coordinate(builtin).unwrap())
      .unwrap();
    let SchemaElement::Type { def, .. } = elem else {
      panic!("expected Type for {builtin}");
    };
    assert_eq!(s.name(def.name()), builtin);
    assert_eq!(def.kind(), TypeKind::Scalar);
  }

  // 2. Field on Object and on Interface.
  let elem = s
    .resolve_coordinate(&parse_schema_coordinate("Business.name").unwrap())
    .unwrap();
  let SchemaElement::Field {
    type_id,
    row,
    index,
    def,
  } = elem
  else {
    panic!("expected Field");
  };
  assert_eq!(s.name(def.name()), "name");
  assert_eq!(s.field_at(row).unwrap().name(), def.name());
  assert_eq!(s.fields_of(type_id)[index].name(), def.name());
  assert_eq!(s.field_meta_of(type_id).len(), s.fields_of(type_id).len());

  let iface_field = s
    .resolve_coordinate(&parse_schema_coordinate("Node.label").unwrap())
    .unwrap();
  assert!(iface_field.is_field());

  // 3. Input field (and its default via index).
  let elem = s
    .resolve_coordinate(&parse_schema_coordinate("SearchCriteria.filter").unwrap())
    .unwrap();
  let SchemaElement::InputField {
    type_id,
    index,
    def,
  } = elem
  else {
    panic!("expected InputField");
  };
  assert_eq!(s.name(def.name()), "filter");
  assert_eq!(s.input_fields_of(type_id)[index].name(), def.name());
  assert!(s.input_field_default(type_id, index).is_some());

  // 4. Enum value (and its metadata via index).
  let elem = s
    .resolve_coordinate(&parse_schema_coordinate("SearchFilter.OPEN_NOW").unwrap())
    .unwrap();
  let SchemaElement::EnumValue {
    type_id,
    index,
    value,
  } = elem
  else {
    panic!("expected EnumValue");
  };
  assert_eq!(s.name(value), "OPEN_NOW");
  assert_eq!(s.enum_values_of(type_id)[index], value);
  assert_eq!(
    s.text(s.enum_value_meta_of(type_id)[index].description()),
    Some("Currently open.")
  );

  // 5. Field argument (on Object and on Interface, plus default via index).
  let elem = s
    .resolve_coordinate(&parse_schema_coordinate("Query.searchBusiness(limit:)").unwrap())
    .unwrap();
  let SchemaElement::FieldArgument {
    type_id,
    field_row,
    field_index,
    field,
    index,
    def,
  } = elem
  else {
    panic!("expected FieldArgument");
  };
  assert_eq!(s.name(field.name()), "searchBusiness");
  assert_eq!(s.name(def.name()), "limit");
  assert_eq!(s.field_at(field_row).unwrap().name(), field.name());
  assert_eq!(s.fields_of(type_id)[field_index].name(), field.name());
  assert_eq!(s.inputs(field.args())[index].name(), def.name());
  assert!(s.input_default(field.args(), index).is_some());

  let iface_arg = s
    .resolve_coordinate(&parse_schema_coordinate("Node.label(locale:)").unwrap())
    .unwrap();
  assert!(iface_arg.is_field_argument());

  // 6. Directive (custom and built-in).
  let elem = s
    .resolve_coordinate(&parse_schema_coordinate("@private").unwrap())
    .unwrap();
  let SchemaElement::Directive { index, def } = elem else {
    panic!("expected Directive");
  };
  assert_eq!(s.name(def.name()), "private");
  assert_eq!(s.directives()[index].name(), def.name());
  assert!(elem.type_id().is_none());

  for builtin_dir in ["@skip", "@include", "@deprecated", "@specifiedBy", "@oneOf"] {
    let elem = s
      .resolve_coordinate(&parse_schema_coordinate(builtin_dir).unwrap())
      .unwrap();
    assert!(elem.is_directive(), "expected Directive for {builtin_dir}");
  }

  // 7. Directive argument (custom and built-in).
  let elem = s
    .resolve_coordinate(&parse_schema_coordinate("@private(scope:)").unwrap())
    .unwrap();
  let SchemaElement::DirectiveArgument {
    directive_index,
    directive,
    index,
    def,
  } = elem
  else {
    panic!("expected DirectiveArgument");
  };
  assert_eq!(s.name(directive.name()), "private");
  assert_eq!(s.name(def.name()), "scope");
  assert_eq!(s.directives()[directive_index].name(), directive.name());
  assert_eq!(s.inputs(directive.args())[index].name(), def.name());
  assert!(s.input_default(directive.args(), index).is_some());

  let deprecated_reason = s
    .resolve_coordinate(&parse_schema_coordinate("@deprecated(reason:)").unwrap())
    .unwrap();
  assert!(deprecated_reason.is_directive_argument());
}

#[test]
fn distinguishes_missing_leaf_from_missing_or_wrong_container() {
  let s = schema();

  // Missing leaves: is_missing_leaf() == true, is_missing_container() == false.
  let err = s
    .resolve_coordinate(&parse_schema_coordinate("Unknown").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_type());
  assert!(err.is_missing_leaf());
  assert!(!err.is_missing_container());
  assert_eq!(err.span(), SimpleSpan::new(0, 7));
  assert_eq!(
    err.to_string(),
    "type `Unknown` is not defined in the schema"
  );

  // A directive name is not a type.
  let err = s
    .resolve_coordinate(&parse_schema_coordinate("private").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_type() && err.is_missing_leaf());

  let err = s
    .resolve_coordinate(&parse_schema_coordinate("Business.unknown").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_field() && err.is_missing_leaf());
  assert_eq!(err.span(), SimpleSpan::new(9, 16));
  assert_eq!(
    err.to_string(),
    "field `unknown` is not defined on type `Business`"
  );

  let err = s
    .resolve_coordinate(&parse_schema_coordinate("SearchCriteria.unknown").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_input_field() && err.is_missing_leaf());
  assert_eq!(err.span(), SimpleSpan::new(15, 22));
  assert_eq!(
    err.to_string(),
    "input field `unknown` is not defined on input object `SearchCriteria`"
  );

  let err = s
    .resolve_coordinate(&parse_schema_coordinate("SearchFilter.UNKNOWN").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_enum_value() && err.is_missing_leaf());
  assert_eq!(err.span(), SimpleSpan::new(13, 20));
  assert_eq!(
    err.to_string(),
    "enum value `UNKNOWN` is not defined on enum `SearchFilter`"
  );

  let err = s
    .resolve_coordinate(&parse_schema_coordinate("Business.name(unknown:)").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_field_argument() && err.is_missing_leaf());
  assert_eq!(err.span(), SimpleSpan::new(14, 21));
  assert_eq!(
    err.to_string(),
    "argument `unknown` is not defined on field `Business.name`"
  );

  let err = s
    .resolve_coordinate(&parse_schema_coordinate("@unknown").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_directive() && err.is_missing_leaf());
  assert_eq!(err.span(), SimpleSpan::new(1, 8));
  assert_eq!(
    err.to_string(),
    "directive `@unknown` is not defined in the schema"
  );

  let err = s
    .resolve_coordinate(&parse_schema_coordinate("@private(unknown:)").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_directive_argument() && err.is_missing_leaf());
  assert_eq!(err.span(), SimpleSpan::new(9, 16));
  assert_eq!(
    err.to_string(),
    "argument `unknown` is not defined on directive `@private`"
  );

  // Missing or incompatible containers: is_missing_container() == true (§2.14).
  let err = s
    .resolve_coordinate(&parse_schema_coordinate("Unknown.field").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_type() && err.is_missing_container());
  assert_eq!(err.span(), SimpleSpan::new(0, 7));

  let err = s
    .resolve_coordinate(&parse_schema_coordinate("String.field").unwrap())
    .unwrap_err();
  assert!(matches!(
    err,
    CoordinateError::TypeHasNoMembers {
      kind: TypeKind::Scalar,
      ..
    }
  ));
  assert!(err.is_missing_container());
  assert_eq!(err.span(), SimpleSpan::new(0, 6));
  assert_eq!(err.to_string(), "type `String` (SCALAR) has no members");

  // Union must reject member coordinates, including `__typename`!
  for union_coord in ["SearchEntity.Business", "SearchEntity.__typename"] {
    let err = s
      .resolve_coordinate(&parse_schema_coordinate(union_coord).unwrap())
      .unwrap_err();
    assert!(
      matches!(
        err,
        CoordinateError::TypeHasNoMembers {
          kind: TypeKind::Union,
          ..
        }
      ),
      "{union_coord}: {err:?}"
    );
    assert!(err.is_missing_container());
    assert_eq!(err.span(), SimpleSpan::new(0, 12));
  }

  // ArgumentCoordinate rejects non-(Object|Interface) types (§2.14).
  for (coord, expected_kind) in [
    ("DateTime.x(a:)", TypeKind::Scalar),
    ("SearchEntity.__typename(a:)", TypeKind::Union),
    ("SearchFilter.OPEN_NOW(a:)", TypeKind::Enum),
    ("SearchCriteria.name(a:)", TypeKind::InputObject),
  ] {
    let err = s
      .resolve_coordinate(&parse_schema_coordinate(coord).unwrap())
      .unwrap_err();
    assert!(
      matches!(err, CoordinateError::TypeHasNoFields { kind, .. } if kind == expected_kind),
      "{coord}: {err:?}"
    );
    assert!(err.is_missing_container());
  }

  // ArgumentCoordinate rejects missing type and missing field (§2.14).
  let err = s
    .resolve_coordinate(&parse_schema_coordinate("Unknown.field(arg:)").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_type() && err.is_missing_container());

  let err = s
    .resolve_coordinate(&parse_schema_coordinate("Business.unknown(arg:)").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_field() && err.is_missing_container());
  assert_eq!(err.span(), SimpleSpan::new(9, 16));

  // DirectiveArgumentCoordinate rejects missing directive (§2.14).
  let err = s
    .resolve_coordinate(&parse_schema_coordinate("@unknown(arg:)").unwrap())
    .unwrap_err();
  assert!(err.is_unknown_directive() && err.is_missing_container());
  assert_eq!(err.span(), SimpleSpan::new(1, 8));
}

#[test]
fn resolves_introspection_elements_and_object_meta_fields() {
  let s = schema();

  assert!(
    s.resolve_coordinate(&parse_schema_coordinate("Business.__typename").unwrap())
      .unwrap()
      .is_field()
  );
  assert!(
    s.resolve_coordinate(&parse_schema_coordinate("Node.__typename").unwrap())
      .unwrap()
      .is_field()
  );
  assert!(
    s.resolve_coordinate(&parse_schema_coordinate("Query.__type(name:)").unwrap())
      .unwrap()
      .is_field_argument()
  );
  assert!(
    s.resolve_coordinate(&parse_schema_coordinate("__Type").unwrap())
      .unwrap()
      .is_type()
  );
  assert!(
    s.resolve_coordinate(&parse_schema_coordinate("__Directive.name").unwrap())
      .unwrap()
      .is_field()
  );
  assert!(
    s.resolve_coordinate(&parse_schema_coordinate("__DirectiveLocation.INLINE_FRAGMENT").unwrap())
      .unwrap()
      .is_enum_value()
  );
}
