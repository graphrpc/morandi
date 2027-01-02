use std::{
  format,
  string::{String, ToString as _},
  sync::OnceLock,
  vec::Vec,
};

use morandi_compiler::schema::Schema;
use morandi_parser::graphql::{
  ast::ExecutableDocument,
  syntactic::{self, executable_document, type_system_document},
};

use super::{
  CostPolicy, CostRefusal, IntrospectionSizes, MAX_SLICING_ARGUMENTS, PreparedCost, Shape,
  TooManySlicingArguments, measure,
};
use crate::{
  coerce::{Build, Input, Literal, Refusal, coerce_variable_values},
  json::{DEFAULT_MAX_DEPTH, read as read_json},
  operation::get_operation,
};

const COST_SDL: &str = r#"
  type Query {
    version: String
    users(first: Int, last: Int): [User]
    items(first: Int = 500): [Item]
    items2(first: PositiveInt): [Item]
    matrix(first: Int): [[Item]]
    conn(first: Int): Conn
  }
  type User {
    name: String
    friends(first: Int): [User]
  }
  type Item {
    id: ID
  }
  type Conn {
    edges: [Edge]
  }
  type Edge {
    node: Item
  }
  scalar PositiveInt
"#;

fn schema() -> &'static Schema {
  static SCHEMA: OnceLock<Schema> = OnceLock::new();
  SCHEMA.get_or_init(|| {
    let doc = syntactic::parse(type_system_document, COST_SDL).expect("fixture SDL parses");
    Schema::build(&doc).expect("fixture SDL builds")
  })
}

fn parse_doc(source: &str) -> ExecutableDocument<&str> {
  syntactic::parse(executable_document, source)
    .unwrap_or_else(|errors| panic!("fixture query does not parse: {errors:?}\n---\n{source}"))
}

struct DummyBuild;

impl Build for DummyBuild {
  type Value = ();

  fn null(&mut self) {}
  fn int(&mut self, _: i32) {}
  fn float(&mut self, _: f64) {}
  fn string(&mut self, _: &str) {}
  fn boolean(&mut self, _: bool) {}
  fn enum_value(&mut self, _: &str) {}
  fn list(&mut self, _: Vec<()>) {}
  fn object(&mut self, _: Vec<(&str, ())>) {}

  fn custom_scalar(&mut self, _: &str, _: &impl Input) -> Result<(), Refusal> {
    Ok(())
  }

  fn custom_scalar_literal(&mut self, _: &str, _: &impl Literal) -> Result<(), Refusal> {
    Ok(())
  }
}

fn measure_with(policy: CostPolicy, query: &str, vars_json: &str) -> Result<Shape, CostRefusal> {
  let s = schema();
  let prepared = PreparedCost::new(s, policy);
  measure_prepared(s, &prepared, query, vars_json)
}

fn measure_prepared(
  s: &Schema,
  prepared: &PreparedCost,
  query: &str,
  vars_json: &str,
) -> Result<Shape, CostRefusal> {
  let doc = parse_doc(query);
  let op = get_operation(&doc, None).expect("fixture has one operation");
  if vars_json == "{}"
    && (matches!(
      op,
      morandi_parser::graphql::ast::OperationDefinition::Shorthand(_)
    ) || op.unwrap_named_ref().variable_definitions().is_none())
  {
    let empty = crate::coerce::Coerced::<()>::new();
    return measure(s, prepared, &doc, op, &empty);
  }
  let tape = read_json(vars_json, DEFAULT_MAX_DEPTH).expect("fixture JSON parses");
  let vars =
    coerce_variable_values(s, op, &tape.root(), &mut DummyBuild).expect("fixture variables coerce");
  measure(s, prepared, &doc, op, &vars)
}

fn measure_standard_introspection(
  s: &Schema,
  prepared: &PreparedCost,
) -> Result<Shape, CostRefusal> {
  static DOC: OnceLock<ExecutableDocument<&'static str>> = OnceLock::new();
  let doc = DOC.get_or_init(|| parse_doc(STANDARD_INTROSPECTION_QUERY));
  let op = get_operation(doc, None).expect("fixture has one operation");
  let empty = crate::coerce::Coerced::<()>::new();
  measure(s, prepared, doc, op, &empty)
}

fn measure_introspection_depth_7(
  s: &Schema,
  prepared: &PreparedCost,
) -> Result<Shape, CostRefusal> {
  static DOC: OnceLock<ExecutableDocument<&'static str>> = OnceLock::new();
  let doc = DOC.get_or_init(|| parse_doc(INTROSPECTION_QUERY_DEPTH_7));
  let op = get_operation(doc, None).expect("fixture has one operation");
  let empty = crate::coerce::Coerced::<()>::new();
  measure(s, prepared, doc, op, &empty)
}

fn complexity(query: &str, vars_json: &str) -> u64 {
  measure_with(CostPolicy::new(), query, vars_json)
    .expect("query should pass cost check")
    .complexity()
}

fn refusal_with(policy: CostPolicy, query: &str, vars_json: &str) -> String {
  measure_with(policy, query, vars_json)
    .expect_err("query should be refused")
    .to_string()
}

fn refusal(query: &str, vars_json: &str) -> String {
  refusal_with(CostPolicy::new(), query, vars_json)
}

fn no_introspection() -> CostPolicy {
  CostPolicy::new().with_introspection(false)
}

/// Builds a depth-`n` chain (`n >= 3`) through fragments with every list sliced by `first: 1`.
fn fragment_chain(n: usize) -> String {
  assert!(n >= 3);
  let mut out = String::from("{ users(first: 1) { ...F1 } }\n");
  let last = n - 2;
  for i in 1..=last {
    if i < last {
      let next = i + 1;
      out.push_str(&format!(
        "fragment F{i} on User {{ friends(first: 1) {{ ...F{next} }} }}\n"
      ));
    } else {
      out.push_str(&format!(
        "fragment F{i} on User {{ friends(first: 1) {{ name }} }}\n"
      ));
    }
  }
  out
}

/// Builds a depth-`n` chain (`n >= 3`) through fragments with no slicing arguments.
fn fragment_chain_unsliced(n: usize) -> String {
  assert!(n >= 3);
  let mut out = String::from("{ users { ...F1 } }\n");
  let last = n - 2;
  for i in 1..=last {
    if i < last {
      let next = i + 1;
      out.push_str(&format!(
        "fragment F{i} on User {{ friends {{ ...F{next} }} }}\n"
      ));
    } else {
      out.push_str(&format!("fragment F{i} on User {{ friends {{ name }} }}\n"));
    }
  }
  out
}

#[test]
fn a_defaulted_slicing_variable_is_read_at_its_default() {
  let q = "query ($n: Int = 100000) { users(first: $n) { friends(first: $n) { name } } }";
  assert_eq!(
    refusal(q, "{}"),
    "estimated complexity 20000100000 exceeds 10000"
  );
}

#[test]
fn an_omitted_argument_takes_its_schema_default() {
  assert_eq!(complexity("{ items { id } }", "{}"), 1000);
}

#[test]
fn a_value_below_one_counts_as_one() {
  assert_eq!(complexity("{ items(first: 0) { id } }", "{}"), 2);
  assert_eq!(complexity("{ items(first: -5) { id } }", "{}"), 2);
}

#[test]
fn a_slicing_name_of_another_type_is_not_slicing() {
  assert_eq!(complexity("{ items2(first: 3) { id } }", "{}"), 20);
  assert_eq!(
    complexity(
      "query ($p: PositiveInt) { items2(first: $p) { id } }",
      r#"{"p":3}"#
    ),
    20
  );
}

#[test]
fn the_fragment_memo_is_affine() {
  let q = "{ a: conn(first: 5) { ...F } b: conn(first: 7) { ...F } } fragment F on Conn { edges { node { id } } }";
  assert_eq!(complexity(q, "{}"), 38);
}

#[test]
fn introspection_counts_the_schema_sizes() {
  let t = IntrospectionSizes::of(schema()).types();
  assert_eq!(
    complexity("{ __schema { types { name } } }", "{}"),
    1 + 2 * t
  );
}

#[test]
fn disabled_introspection_is_refused_through_fragments() {
  assert_eq!(
    refusal_with(
      no_introspection(),
      r#"{ ...I } fragment I on Query { __type(name: "Query") { name } }"#,
      "{}"
    ),
    "introspection is disabled"
  );
  // `__typename` is not disabled when schema introspection is off.
  assert_eq!(
    measure_with(no_introspection(), "{ __typename }", "{}")
      .expect("__typename stays allowed")
      .complexity(),
    1
  );
}

#[test]
fn depth_counts_through_fragments() {
  use core::num::NonZeroU32;

  let max_depth = if cfg!(miri) { 6u32 } else { 32u32 };
  let policy = CostPolicy::new().with_max_depth(NonZeroU32::new(max_depth).unwrap());
  let over = max_depth as usize + 1;
  assert_eq!(
    refusal_with(policy.clone(), &fragment_chain(over), "{}"),
    format!("depth {over} exceeds {max_depth}")
  );
  assert_eq!(
    measure_with(policy, &fragment_chain(max_depth as usize), "{}")
      .expect("at exact depth limit must pass")
      .complexity(),
    u64::from(max_depth)
  );
}

#[test]
fn depth_is_checked_before_complexity() {
  use core::num::NonZeroU32;

  let max_depth = if cfg!(miri) { 6u32 } else { 32u32 };
  let policy = CostPolicy::new().with_max_depth(NonZeroU32::new(max_depth).unwrap());
  let over = max_depth as usize + 1;
  assert_eq!(
    refusal_with(policy, &fragment_chain_unsliced(over), "{}"),
    format!("depth {over} exceeds {max_depth}")
  );
}

#[test]
fn a_variable_coerced_does_not_provide_takes_the_argument_default() {
  assert_eq!(
    complexity("query ($n: Int) { items(first: $n) { id } }", "{}"),
    1000
  );
  // Explicit null variable does NOT fall back to the argument default.
  assert_eq!(
    complexity(
      "query ($n: Int) { items(first: $n) { id } }",
      r#"{"n":null}"#
    ),
    20
  );
}

#[test]
fn an_explicit_null_is_the_assumed_size() {
  assert_eq!(complexity("{ items(first: null) { id } }", "{}"), 20);
}

#[test]
fn the_ceiling_at_its_exact_value() {
  assert_eq!(complexity("{ items(first: 5000) { id } }", "{}"), 10_000);
  assert_eq!(
    refusal("{ items(first: 5000) { id } version }", "{}"),
    "estimated complexity 10001 exceeds 10000"
  );
}

#[test]
fn the_largest_of_several_slicing_arguments() {
  assert_eq!(
    complexity("{ users(first: 3, last: 7) { name } }", "{}"),
    14
  );
}

#[test]
fn a_second_list_wrapper_multiplies_by_the_assumed_size() {
  assert_eq!(complexity("{ matrix(first: 2) { id } }", "{}"), 40);
}

#[test]
fn the_estimate_saturates() {
  let copies = if cfg!(miri) { 2 } else { 64 };
  let mut q = String::from("{\n");
  for i in 0..copies {
    q.push_str(&format!(
      "  u{i}: users(first: 2147483647) {{ friends(first: 2147483647) {{ friends(first: 2147483647) {{ friends(first: 2147483647) {{ name }} }} }} }}\n"
    ));
  }
  q.push('}');
  assert_eq!(
    measure_with(CostPolicy::new(), &q, "{}"),
    Err(CostRefusal::Complexity {
      estimated: u64::MAX,
      max: 10_000,
    })
  );
}

#[cfg(feature = "serde")]
#[test]
fn cost_policy_serde_defaults_and_denies_unknown_fields() {
  use core::num::NonZeroU64;

  use serde::{
    Deserialize as _,
    de::{
      IntoDeserializer as _,
      value::{Error as ValueError, MapDeserializer},
    },
  };

  enum OptVal {
    Null,
    Bool(bool),
    U64(u64),
  }

  impl<'de> serde::Deserializer<'de> for OptVal {
    type Error = ValueError;

    fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
      V: serde::de::Visitor<'de>,
    {
      match self {
        Self::Null => visitor.visit_unit(),
        Self::Bool(b) => visitor.visit_bool(b),
        Self::U64(n) => visitor.visit_u64(n),
      }
    }

    fn deserialize_option<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
      V: serde::de::Visitor<'de>,
    {
      match self {
        Self::Null => visitor.visit_none(),
        other => visitor.visit_some(other),
      }
    }

    serde::forward_to_deserialize_any! {
      bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str string bytes
      byte_buf unit unit_struct newtype_struct seq tuple tuple_struct map
      struct enum identifier ignored_any
    }
  }

  impl serde::de::IntoDeserializer<'_, ValueError> for OptVal {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
      self
    }
  }

  // Empty map fills every field from its default.
  let empty: Vec<(&str, u64)> = Vec::new();
  let policy = CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(empty.into_iter()))
    .expect("empty map deserializes to default CostPolicy");
  assert_eq!(policy, CostPolicy::new());
  assert_eq!(policy.max_introspection_complexity(), None);

  // Config omitting `max_introspection_complexity` deserializes as before (`None`).
  let legacy = std::vec![
    ("max_depth", OptVal::U64(16)),
    ("max_complexity", OptVal::U64(5_000)),
    ("assumed_list_size", OptVal::U64(4)),
    ("introspection", OptVal::Bool(false)),
  ];
  let legacy_policy =
    CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(legacy.into_iter()))
      .expect("config omitting max_introspection_complexity must deserialize");
  assert_eq!(legacy_policy.max_depth().get(), 16);
  assert_eq!(legacy_policy.max_complexity().get(), 5_000);
  assert_eq!(legacy_policy.max_introspection_complexity(), None);
  assert_eq!(legacy_policy.assumed_list_size().get(), 4);
  assert!(!legacy_policy.introspection());

  // Explicit `null`, positive integer, and zero for `max_introspection_complexity`.
  let explicit_null = std::vec![("max_introspection_complexity", OptVal::Null)];
  let null_policy = CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(
    explicit_null.into_iter(),
  ))
  .expect("null max_introspection_complexity must deserialize as None");
  assert_eq!(null_policy, CostPolicy::new());
  assert_eq!(null_policy.max_introspection_complexity(), None);

  let explicit_cap = std::vec![("max_introspection_complexity", OptVal::U64(50_000))];
  let cap_policy = CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(
    explicit_cap.into_iter(),
  ))
  .expect("positive max_introspection_complexity must deserialize");
  assert_eq!(
    cap_policy.max_introspection_complexity(),
    Some(NonZeroU64::new(50_000).unwrap())
  );

  let zero_cap = std::vec![("max_introspection_complexity", OptVal::U64(0))];
  assert!(
    CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(zero_cap.into_iter())).is_err(),
    "zero max_introspection_complexity must be rejected"
  );

  // Unknown field is rejected by `deny_unknown_fields`.
  let bad = std::vec![("unknown_knob", 1u64)];
  let err = CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(bad.into_iter()));
  assert!(err.is_err(), "unknown field must be rejected");

  // Six slicing argument names deserialize; a seventh is refused.
  let six = std::vec![("slicing_arguments", std::vec!["a", "b", "c", "d", "e", "f"])];
  let policy_six = CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(six.into_iter()))
    .expect("six slicing argument names must deserialize");
  assert_eq!(policy_six.slicing_arguments().len(), MAX_SLICING_ARGUMENTS);

  let seven = std::vec![(
    "slicing_arguments",
    std::vec!["a", "b", "c", "d", "e", "f", "g"]
  )];
  let err_seven = CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(seven.into_iter()))
    .expect_err("seven slicing argument names must be refused during deserialization");
  assert!(
    err_seven.to_string().contains("more than 6 entries"),
    "unexpected serde error: {err_seven}"
  );

  // Rejecting a seventh entry must happen before deserializing or skipping its payload.
  struct PanicDeserializer;

  impl<'de> serde::Deserializer<'de> for PanicDeserializer {
    type Error = ValueError;

    serde::forward_to_deserialize_any! {
      bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str string bytes
      byte_buf option unit unit_struct newtype_struct seq tuple
      tuple_struct map struct enum identifier ignored_any
    }

    fn deserialize_any<V>(self, _visitor: V) -> Result<V::Value, Self::Error>
    where
      V: serde::de::Visitor<'de>,
    {
      panic!("seventh slicing_arguments element must not be deserialized or skipped");
    }
  }

  struct SevenWithPoisonSeq(usize);

  impl<'de> serde::de::SeqAccess<'de> for SevenWithPoisonSeq {
    type Error = ValueError;

    fn next_element_seed<T>(&mut self, seed: T) -> Result<Option<T::Value>, Self::Error>
    where
      T: serde::de::DeserializeSeed<'de>,
    {
      let idx = self.0;
      self.0 += 1;
      match idx {
        0 => seed.deserialize("a".into_deserializer()).map(Some),
        1 => seed.deserialize("b".into_deserializer()).map(Some),
        2 => seed.deserialize("c".into_deserializer()).map(Some),
        3 => seed.deserialize("d".into_deserializer()).map(Some),
        4 => seed.deserialize("e".into_deserializer()).map(Some),
        5 => seed.deserialize("f".into_deserializer()).map(Some),
        6 => seed.deserialize(PanicDeserializer).map(Some),
        _ => Ok(None),
      }
    }
  }

  struct PoisonSeqDeserializer;

  impl<'de> serde::Deserializer<'de> for PoisonSeqDeserializer {
    type Error = ValueError;

    serde::forward_to_deserialize_any! {
      bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str string bytes
      byte_buf option unit unit_struct newtype_struct seq tuple
      tuple_struct map struct enum identifier ignored_any
    }

    fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
      V: serde::de::Visitor<'de>,
    {
      visitor.visit_seq(SevenWithPoisonSeq(0))
    }
  }

  impl serde::de::IntoDeserializer<'_, ValueError> for PoisonSeqDeserializer {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
      self
    }
  }

  let poison = std::vec![("slicing_arguments", PoisonSeqDeserializer)];
  let err_poison =
    CostPolicy::deserialize(MapDeserializer::<_, ValueError>::new(poison.into_iter()))
      .expect_err("seventh element must be rejected without invoking its deserializer");
  assert!(
    err_poison.to_string().contains("more than 6 entries"),
    "unexpected serde error: {err_poison}"
  );
}

fn schema_from(sdl: &str) -> Schema {
  let doc = syntactic::parse(type_system_document, sdl).expect("fixture SDL parses");
  Schema::build(&doc).expect("fixture SDL builds")
}

fn measure_on(
  s: &Schema,
  policy: CostPolicy,
  query: &str,
  vars_json: &str,
) -> Result<Shape, CostRefusal> {
  let prepared = PreparedCost::new(s, policy);
  measure_prepared(s, &prepared, query, vars_json)
}

#[test]
fn interface_selections_use_conservative_concrete_slicing_defaults() {
  let sdl = r#"
    type Item { id: ID }
    interface Feed { items(first: Int = 1): [Item] }
    type BigFeed implements Feed { items(first: Int = 100000): [Item] }
    interface ExtraFeed { items(first: Int = 1): [Item] }
    type WithLast implements ExtraFeed { items(first: Int = 1, last: Int = 500): [Item] }
    interface MixedFeed { items(first: Int = 1): [Item] }
    type UnslicedFeed implements MixedFeed { items(first: Int): [Item] }
    type Query {
      feed: Feed
      extraFeed: ExtraFeed
      mixedFeed: MixedFeed
    }
  "#;
  let s = schema_from(sdl);

  // Concrete BigFeed defaults `first` to 100 000, overriding Feed's default of 1.
  let err = measure_on(&s, CostPolicy::new(), "{ feed { items { id } } }", "{}")
    .expect_err("interface default of 1 must not hide BigFeed default of 100000");
  assert_eq!(err.to_string(), "estimated complexity 200001 exceeds 10000");

  // Absent variable takes the concrete object's default too.
  let err_var = measure_on(
    &s,
    CostPolicy::new(),
    "query ($n: Int) { feed { items(first: $n) { id } } }",
    "{}",
  )
  .expect_err("absent variable on interface field must see concrete default");
  assert_eq!(
    err_var.to_string(),
    "estimated complexity 200001 exceeds 10000"
  );

  // Explicit literal on the interface overrides every implementor's default for that argument.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ feed { items(first: 2) { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    5
  );

  // Additional optional slicing argument with a default on the concrete implementor applies.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ extraFeed { items(first: 2) { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1001
  );

  // Implementor without a default falls back to `assumed_list_size` (10), not interface's 1.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ mixedFeed { items { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    21
  );
}

#[test]
fn explicit_null_slicing_uses_assumed_size_even_on_sized_fields_and_paired_args() {
  let sdl = r#"
    type Query {
      conn(first: Int): Conn
      plainConn(first: Int): PlainConn
      users(first: Int, last: Int): [User]
    }
    type Conn {
      edges(first: Int, last: Int): [Edge]
    }
    type PlainConn {
      edges: [Edge]
    }
    type Edge { id: ID }
    type User { name: String }
  "#;
  let s = schema_from(sdl);

  // Explicit `null` on a sized list field uses `assumed_list_size` (10), not parent `k = 1`.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 1) { edges(first: null) { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    21
  );

  // Present `null` variable behaves identically to literal `null`.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "query ($n: Int) { conn(first: 1) { edges(first: $n) { id } } }",
      r#"{"n":null}"#
    )
    .unwrap()
    .complexity(),
    21
  );

  // Omitted declared slicing argument with no default yields `assumed_list_size` (`A = 10`),
  // regardless of parent `k` (only fields without slicing declarations inherit `k`).
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 1) { edges { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    21
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 50) { edges { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    21
  );

  // Explicit integer sibling (`first: 2`) takes precedence over an omitted no-default sibling (`last`).
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 10000) { edges(first: 2) { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    5
  );

  // Sized field with NO declared slicing argument inherits parent `k` (both `k = 1` and `k = 50`).
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ plainConn(first: 1) { edges { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    3
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ plainConn(first: 50) { edges { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    101
  );

  // A smaller numeric slicing argument does not mask an explicit `null` sibling.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ users(first: 2, last: null) { name } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    20
  );

  // A larger numeric slicing argument still wins over `assumed_list_size`.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ users(first: 20, last: null) { name } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    40
  );
}

#[test]
fn introspection_counts_directives_and_directive_locations() {
  let mut sdl = String::from("type Query { ok: Boolean }\n");
  sdl.push_str(
    "directive @wide on QUERY | MUTATION | SUBSCRIPTION | FIELD | FRAGMENT_DEFINITION | \
     FRAGMENT_SPREAD | INLINE_FRAGMENT | VARIABLE_DEFINITION | SCHEMA | SCALAR | OBJECT | \
     FIELD_DEFINITION | ARGUMENT_DEFINITION | INTERFACE | UNION\n",
  );
  for i in 0..19u32 {
    sdl.push_str(&format!("directive @d{i} on FIELD\n"));
  }
  let s = schema_from(&sdl);
  let sizes = IntrospectionSizes::of(&s);
  // 20 declared directives + 5 built-in directives (`skip`, `include`, `deprecated`,
  // `specifiedBy`, `oneOf`).
  assert_eq!(sizes.directives(), 25);
  assert_eq!(sizes.locations(), 15);

  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ __schema { directives { name } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 25 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ __schema { directives { locations } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 25 * (1 + 15)
  );
}

#[test]
fn mixed_interface_sized_field_uses_exact_max_and_tight_fragment_bound() {
  let sdl = r#"
    interface I {
      edges: [I]
    }
    type A implements I {
      edges(first: Int = 10): [I]
    }
    type B implements I {
      edges: [I]
    }
    interface IOne {
      edges: [IOne]
    }
    type AOne implements IOne {
      edges(first: Int = 1): [IOne]
    }
    type BOne implements IOne {
      edges: [IOne]
    }
    type Query {
      root(first: Int): I
      rootOne(first: Int): IOne
    }
  "#;
  let s = schema_from(sdl);

  // Under an unsliced root (k = 10), both implementors of `I.edges` have multiplier 10, so three
  // nested levels price as `1 + 10 * (1 + 10 * (1 + 10 * 2)) = 2,111`, well under the default
  // 10,000 ceiling.
  let nested = measure_on(
    &s,
    CostPolicy::new(),
    "{ root { edges { edges { edges { __typename } } } } }",
    "{}",
  )
  .unwrap();
  assert_eq!(nested.complexity(), 2_111);
  assert_eq!(nested.depth(), 5);

  // Exact `max(slice, k)` under a smaller and a larger parent `k`, including through an inline
  // fragment.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ root(first: 2) { edges { __typename } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ root(first: 50) { edges { __typename } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 50 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ root(first: 50) { ... on I { edges { __typename } } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 50 * 2
  );

  // Named fragment spreads price identically to inline selections under the three-term `(a, b, c)`
  // ceiling (`a + k * b + max(k, assumed) * c`).
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "fragment F on IOne { edges { __typename } } query { rootOne(first: 5) { ...F } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 5 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "fragment F on I { edges { __typename } } query { root(first: 1) { ...F } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "fragment F on I { edges { __typename } } query { root(first: 5) { ...F } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "fragment F on I { edges { __typename } } query { root(first: 50) { ...F } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 50 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "fragment F on I { edges { edges { __typename } } } query { root(first: 1) { ...F } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * (1 + 10 * 2)
  );
}

#[test]
fn declared_slicing_arg_null_or_missing_uses_assumed_size_not_parent_k() {
  let sdl = r#"
    type Query {
      conn(first: Int): Conn
    }
    type Conn {
      edges(first: Int): [Edge]
      nodes(first: Int = null): [Edge]
    }
    type Edge { id: ID }
  "#;
  let s = schema_from(sdl);

  // Explicit `first: null` on a field declaring a slicing argument uses `assumed_list_size` (10)
  // rather than inheriting parent `k`.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 50) { edges(first: null) { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 10000) { edges(first: null) { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * 2
  );

  // Explicit `= null` schema default behaves identically: `assumed_list_size` (10), not `k`.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 50) { nodes { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * 2
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 1) { nodes { id } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * 2
  );
}

#[test]
fn concrete_slicing_sibling_overrides_parent_k_even_with_null_sibling() {
  let sdl = r#"
    interface I {
      edges(first: Int, last: Int): [Int]
    }
    type A implements I {
      edges(first: Int = 20, last: Int): [Int]
    }
    type B implements I {
      edges(first: Int, last: Int = 5): [Int]
    }
    type Conn {
      edges(first: Int, last: Int): [Int]
    }
    type Query {
      conn(first: Int): Conn
      iconn(first: Int): I
    }
  "#;
  let s = schema_from(sdl);

  // Concrete field: `first: 20, last: null` has local multiplier max(20, 10) = 20, NOT parent
  // `k = 10000`.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 10000) { edges(first: 20, last: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    21
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 10000) { edges(first: 2, last: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    11
  );
  // Null-only slicing falls back to `assumed_list_size` (10), not parent `k = 10000`.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ conn(first: 10000) { edges(first: null, last: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    11
  );

  // Interface field: concrete `first: 20` slices all implementors even with `last: null`.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ iconn(first: 10000) { edges(first: 20, last: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    21
  );
  // Omitting both arguments lets A use `first = 20` and B use `last = 5`, so every implementor
  // has an effective integer slice and the multiplier is max(20, 5) = 20.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ iconn(first: 10000) { edges } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    21
  );
  // Overriding `first: null` gives A assumed_list_size (10) and B max(10, 5) = 10; neither
  // implementor lacks a slicing declaration, so parent `k = 10000` is not inherited.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ iconn(first: 10000) { edges(first: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    11
  );
}

#[test]
fn null_only_sized_field_costs_identically_inline_and_in_named_fragments() {
  let sdl = r#"
    type Query {
      nodes(first: Int): [T]
      conn(first: Int): Conn
    }
    type Conn {
      nodes(first: Int): [T]
      edges(first: Int = null): [T]
    }
    type T {
      xs(first: Int): [Int]
    }
  "#;
  let s = schema_from(sdl);

  // Exact ceiling: inline, direct named fragment, and nested fragment spreads all cost 10,000.
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ nodes(first: null) { xs(first: 999) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    10_000
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ ...F } fragment F on Query { nodes(first: null) { xs(first: 999) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    10_000
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ ...Outer } \
       fragment Outer on Query { ...Inner } \
       fragment Inner on Query { nodes(first: null) { xs(first: 999) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    10_000
  );

  // Reused fragment under k < assumed (1) and k > assumed (50) matches inline cost identically
  // for literal null, present null variable, and `= null` schema default.
  let inline_cost = measure_on(
    &s,
    CostPolicy::new(),
    "{ a: conn(first: 1) { nodes(first: null) { xs(first: 1) } } \
       b: conn(first: 50) { nodes(first: null) { xs(first: 1) } } }",
    "{}",
  )
  .unwrap()
  .complexity();
  assert_eq!(inline_cost, (1 + 10 * 2) + (1 + 10 * 2));

  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ a: conn(first: 1) { ...F } b: conn(first: 50) { ...F } } \
       fragment F on Conn { nodes(first: null) { xs(first: 1) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    inline_cost
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "query ($n: Int) { a: conn(first: 1) { ...F } b: conn(first: 50) { ...F } } \
       fragment F on Conn { nodes(first: $n) { xs(first: 1) } }",
      r#"{"n":null}"#
    )
    .unwrap()
    .complexity(),
    inline_cost
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ a: conn(first: 1) { ...D } b: conn(first: 50) { ...D } } \
       fragment D on Conn { edges { xs(first: 1) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    inline_cost
  );
}

#[test]
fn mixed_interface_three_term_ceiling_covers_every_runtime_type_and_matches_inline() {
  use core::num::{NonZeroU32, NonZeroU64};

  let sdl = r#"
    interface IAllK { edges: [Int] }
    type AllKA implements IAllK { edges: [Int] }
    type AllKB implements IAllK { edges: [Int] }

    interface INullMix { edges: [Int] }
    type NullMixA implements INullMix { edges(first: Int = null): [Int] }
    type NullMixB implements INullMix { edges: [Int] }

    interface IMissingMix { edges: [Int] }
    type MissingMixA implements IMissingMix { edges(first: Int): [Int] }
    type MissingMixB implements IMissingMix { edges: [Int] }

    interface ILeOne { edges: [Int] }
    type LeOneZero implements ILeOne { edges(first: Int = 0): [Int] }
    type LeOneNeg implements ILeOne { edges(first: Int = -5): [Int] }
    type LeOneOne implements ILeOne { edges(first: Int = 1): [Int] }
    type LeOneNone implements ILeOne { edges: [Int] }

    interface IBelowA { edges: [Int] }
    type BelowAD5 implements IBelowA { edges(first: Int = 5): [Int] }
    type BelowANone implements IBelowA { edges: [Int] }

    interface IAboveA { edges: [Int] }
    type AboveAD25 implements IAboveA { edges(first: Int = 25): [Int] }
    type AboveANone implements IAboveA { edges: [Int] }

    interface IManyD { edges: [Int] }
    type ManyD0 implements IManyD { edges(first: Int = 0): [Int] }
    type ManyD5 implements IManyD { edges(first: Int = 5): [Int] }
    type ManyD25 implements IManyD { edges(first: Int = 25): [Int] }
    type ManyDNone implements IManyD { edges: [Int] }

    interface IManySliced { edges: [Int] }
    type ManySliced5 implements IManySliced { edges(first: Int = 5): [Int] }
    type ManySliced25 implements IManySliced { edges(first: Int = 25): [Int] }

    interface IMatrix { edges: [[Int]] }
    type MatrixA implements IMatrix { edges(first: Int = 25): [[Int]] }
    type MatrixB implements IMatrix { edges: [[Int]] }

    type Query {
      allK(first: Int): IAllK
      allKA(first: Int): AllKA
      allKB(first: Int): AllKB

      nullMix(first: Int): INullMix
      nullMixA(first: Int): NullMixA
      nullMixB(first: Int): NullMixB

      missingMix(first: Int): IMissingMix
      missingMixA(first: Int): MissingMixA
      missingMixB(first: Int): MissingMixB

      leOne(first: Int): ILeOne
      leOneZero(first: Int): LeOneZero
      leOneNeg(first: Int): LeOneNeg
      leOneOne(first: Int): LeOneOne
      leOneNone(first: Int): LeOneNone

      belowA(first: Int): IBelowA
      belowAD5(first: Int): BelowAD5
      belowANone(first: Int): BelowANone

      aboveA(first: Int): IAboveA
      aboveAD25(first: Int): AboveAD25
      aboveANone(first: Int): AboveANone

      manyD(first: Int): IManyD
      manyD0(first: Int): ManyD0
      manyD5(first: Int): ManyD5
      manyD25(first: Int): ManyD25
      manyDNone(first: Int): ManyDNone

      manySliced(first: Int): IManySliced
      manySliced5(first: Int): ManySliced5
      manySliced25(first: Int): ManySliced25

      matrix(first: Int): IMatrix
    }
  "#;
  let s = schema_from(sdl);
  let assumed = 10u64;

  struct Case<'a> {
    iface_field: &'a str,
    iface_type: &'a str,
    concrete_fields: &'a [&'a str],
    expected_m: fn(u64) -> u64,
    max_over: u64,
  }
  let cases: &[Case<'_>] = &[
    // All implementors inherit k -> exact k.
    Case {
      iface_field: "allK",
      iface_type: "IAllK",
      concrete_fields: &["allKA", "allKB"],
      expected_m: |k| k,
      max_over: 0,
    },
    // Assumed A (= null default) mixed with k (no slicing arg) -> max(k, A).
    Case {
      iface_field: "nullMix",
      iface_type: "INullMix",
      concrete_fields: &["nullMixA", "nullMixB"],
      expected_m: |k| k.max(10),
      max_over: 0,
    },
    // Assumed A (optional slicing arg with no default) mixed with k (no slicing arg) -> max(k, A).
    Case {
      iface_field: "missingMix",
      iface_type: "IMissingMix",
      concrete_fields: &["missingMixA", "missingMixB"],
      expected_m: |k| k.max(10),
      max_over: 0,
    },
    // d <= 1 mixed with k -> exact k (0, -5, 1 all clamp to 1 <= k).
    Case {
      iface_field: "leOne",
      iface_type: "ILeOne",
      concrete_fields: &["leOneZero", "leOneNeg", "leOneOne", "leOneNone"],
      expected_m: |k| k,
      max_over: 0,
    },
    // 1 < d <= A (d = 5, A = 10) -> max(k, A), exact for k >= A, over by <= A - d = 5 below.
    Case {
      iface_field: "belowA",
      iface_type: "IBelowA",
      concrete_fields: &["belowAD5", "belowANone"],
      expected_m: |k| k.max(10),
      max_over: 5,
    },
    // d > A (d = 25, A = 10) -> (d - A) + max(k, A), exact for k <= A, over by <= d - A = 15 above.
    Case {
      iface_field: "aboveA",
      iface_type: "IAboveA",
      concrete_fields: &["aboveAD25", "aboveANone"],
      expected_m: |k| 15 + k.max(10),
      max_over: 15,
    },
    // Several implementors with d = 0, 5, 25 and unsliced -> D = 25 > A -> 15 + max(k, 10).
    Case {
      iface_field: "manyD",
      iface_type: "IManyD",
      concrete_fields: &["manyD0", "manyD5", "manyD25", "manyDNone"],
      expected_m: |k| 15 + k.max(10),
      max_over: 15,
    },
    // All implementors carry integer defaults (5, 25) -> exact Const(25).
    Case {
      iface_field: "manySliced",
      iface_type: "IManySliced",
      concrete_fields: &["manySliced5", "manySliced25"],
      expected_m: |_| 25,
      max_over: 0,
    },
  ];

  let ks: &[u64] = if cfg!(miri) {
    &[1, 50]
  } else {
    &[1, assumed, 50]
  };
  let prepared = PreparedCost::new(&s, CostPolicy::new());
  for case in cases {
    let iface_field = case.iface_field;
    let iface_type = case.iface_type;
    let concrete_fields = case.concrete_fields;
    let expected_m = case.expected_m;
    let max_over = case.max_over;
    for &k in ks {
      let expected = 1 + expected_m(k);
      let inline = measure_prepared(
        &s,
        &prepared,
        &format!("{{ {iface_field}(first: {k}) {{ edges }} }}"),
        "{}",
      )
      .unwrap()
      .complexity();
      let named = measure_prepared(
        &s,
        &prepared,
        &format!(
          "{{ {iface_field}(first: {k}) {{ ...F }} }} fragment F on {iface_type} {{ edges }}"
        ),
        "{}",
      )
      .unwrap()
      .complexity();
      let nested = measure_prepared(
        &s,
        &prepared,
        &format!(
          "{{ {iface_field}(first: {k}) {{ ...Outer }} }} \
           fragment Outer on {iface_type} {{ ...Inner }} \
           fragment Inner on {iface_type} {{ edges }}"
        ),
        "{}",
      )
      .unwrap()
      .complexity();

      assert_eq!(inline, expected, "{iface_field} at k={k} inline");
      assert_eq!(named, inline, "{iface_field} at k={k} named");
      assert_eq!(nested, inline, "{iface_field} at k={k} nested");

      // Invariant: the ceiling is >= every concrete runtime type's cost and within the stated bound.
      let mut worst_concrete = 0u64;
      for &concrete in concrete_fields {
        let runtime_cost = measure_prepared(
          &s,
          &prepared,
          &format!("{{ {concrete}(first: {k}) {{ edges }} }}"),
          "{}",
        )
        .unwrap()
        .complexity();
        assert!(
          inline >= runtime_cost,
          "{iface_field} at k={k} under-estimated {concrete}: {inline} < {runtime_cost}"
        );
        worst_concrete = worst_concrete.max(runtime_cost);
      }
      assert!(
        inline <= worst_concrete + max_over,
        "{iface_field} at k={k} exceeded bound: {inline} > {worst_concrete} + {max_over}"
      );
    }
  }

  // Also verify A = 1 (assumed_list_size = 1) with d = 5 > A: priced as (5 - 1) + max(k, 1) = 4 + k,
  // identically inline and in named fragments.
  let prepared_a1 = PreparedCost::new(
    &s,
    CostPolicy::new()
      .with_assumed_list_size(NonZeroU32::new(1).unwrap())
      .with_max_complexity(NonZeroU64::new(10_000).unwrap()),
  );
  let a1_ks: &[u64] = if cfg!(miri) { &[1, 20] } else { &[1, 5, 20] };
  for &k in a1_ks {
    let inline = measure_prepared(
      &s,
      &prepared_a1,
      &format!("{{ belowA(first: {k}) {{ edges }} }}"),
      "{}",
    )
    .unwrap()
    .complexity();
    let named = measure_prepared(
      &s,
      &prepared_a1,
      &format!("{{ belowA(first: {k}) {{ ...F }} }} fragment F on IBelowA {{ edges }}"),
      "{}",
    )
    .unwrap()
    .complexity();
    assert_eq!(inline, 1 + 4 + k);
    assert_eq!(named, inline);
  }

  // Multi-wrapper list `[[Int]]` scales both `(D - A)` and `max(k, A)` by `extra = A`.
  let matrix_ks: &[u64] = if cfg!(miri) { &[1, 50] } else { &[1, 10, 50] };
  for &k in matrix_ks {
    let expected = 1 + (15 + k.max(10)) * 10;
    let inline = measure_prepared(
      &s,
      &prepared,
      &format!("{{ matrix(first: {k}) {{ edges }} }}"),
      "{}",
    )
    .unwrap()
    .complexity();
    let named = measure_prepared(
      &s,
      &prepared,
      &format!("{{ matrix(first: {k}) {{ ...F }} }} fragment F on IMatrix {{ edges }}"),
      "{}",
    )
    .unwrap()
    .complexity();
    assert_eq!(inline, expected);
    assert_eq!(named, inline);
  }
}

#[test]
fn selection_order_and_fragment_splitting_do_not_change_estimate() {
  use core::num::NonZeroU64;

  let base_fields: u64 = if cfg!(miri) { 6 } else { 256 };
  let wrap_count: u64 = if cfg!(miri) { 4 } else { 512 };
  let distinct_count: u64 = if cfg!(miri) { 4 } else { 64 };
  let max_cap: u64 = if cfg!(miri) { 1_000 } else { 300_000 };
  let k_max = 11 + base_fields;

  let mut iface_fields = String::new();
  let mut a_fields = String::new();
  let mut b_fields = String::new();
  let mut sized_names: Vec<std::boxed::Box<str>> = Vec::with_capacity((base_fields + 1) as usize);

  for i in 0..=base_fields {
    let name = format!("f{i}");
    let default_val = 11 + i;
    iface_fields.push_str(&format!("  {name}: [Int]\n"));
    a_fields.push_str(&format!("  {name}(first: Int = {default_val}): [Int]\n"));
    b_fields.push_str(&format!("  {name}: [Int]\n"));
    sized_names.push(name.into_boxed_str());
  }

  let sdl = format!(
    "interface I {{\n{iface_fields}}}\n\
     type A implements I {{\n{a_fields}}}\n\
     type B implements I {{\n{b_fields}}}\n\
     type Query {{ root(first: Int): I }}\n"
  );
  let s = schema_from(&sdl);

  let mut asc_sels = String::new();
  for i in 0..base_fields {
    asc_sels.push_str(&format!("f{i} "));
  }
  for a in 0..base_fields {
    asc_sels.push_str(&format!("a{a}: f{base_fields} "));
  }

  let mut desc_sels = String::new();
  for a in 0..base_fields {
    desc_sels.push_str(&format!("a{a}: f{base_fields} "));
  }
  for i in (0..base_fields).rev() {
    desc_sels.push_str(&format!("f{i} "));
  }

  let prepared = PreparedCost::new(
    &s,
    CostPolicy::new()
      .with_sized_fields(sized_names)
      .with_max_complexity(NonZeroU64::new(max_cap).unwrap()),
  );

  let p_a = base_fields * (base_fields + 1) / 2;
  let const_add = p_a + base_fields * (base_fields + 1);
  let total_c = 2 * base_fields;
  let order_ks: &[u64] = if cfg!(miri) {
    &[1, 50, k_max]
  } else {
    &[1, 10, 50, k_max]
  };
  for &k in order_ks {
    let expected = 1 + const_add + total_c * k.max(10);
    let inline_asc = measure_prepared(
      &s,
      &prepared,
      &format!("{{ root(first: {k}) {{ {asc_sels} }} }}"),
      "{}",
    )
    .unwrap()
    .complexity();
    let inline_desc = measure_prepared(
      &s,
      &prepared,
      &format!("{{ root(first: {k}) {{ {desc_sels} }} }}"),
      "{}",
    )
    .unwrap()
    .complexity();
    let asc = measure_prepared(
      &s,
      &prepared,
      &format!("{{ root(first: {k}) {{ ...F }} }} fragment F on I {{ {asc_sels} }}"),
      "{}",
    )
    .unwrap()
    .complexity();
    let desc = measure_prepared(
      &s,
      &prepared,
      &format!("{{ root(first: {k}) {{ ...F }} }} fragment F on I {{ {desc_sels} }}"),
      "{}",
    )
    .unwrap()
    .complexity();
    let nested = measure_prepared(
      &s,
      &prepared,
      &format!(
        "{{ root(first: {k}) {{ ...Outer }} }} \
         fragment Outer on I {{ ...Inner }} \
         fragment Inner on I {{ {asc_sels} }}"
      ),
      "{}",
    )
    .unwrap()
    .complexity();
    assert_eq!(inline_asc, expected);
    assert_eq!(inline_desc, expected);
    assert_eq!(asc, expected);
    assert_eq!(desc, expected);
    assert_eq!(nested, expected);
  }

  // Repeated wrappers around F spreading P repeatedly + f{base_fields} stay O(1) per spread.
  let mut p_sels = String::new();
  for i in 0..base_fields {
    p_sels.push_str(&format!("f{i} "));
  }
  let p_spreads = std::vec!["...P"; wrap_count as usize].join(" ");
  let mut wrappers_defs = String::new();
  let mut wrappers_spreads = String::new();
  for w in 0..wrap_count {
    wrappers_defs.push_str(&format!("fragment W{w} on I {{ ...F }}\n"));
    wrappers_spreads.push_str(&format!("...W{w} "));
  }
  let doc_wrappers = format!(
    "{{ root(first: {k_max}) {{ {wrappers_spreads} ...F }} }}\n\
     {wrappers_defs}\
     fragment F on I {{ {p_spreads} f{base_fields} }}\n\
     fragment P on I {{ {p_sels} }}\n"
  );
  let f_a = wrap_count * p_a + (base_fields + 1);
  let f_c = wrap_count * base_fields + 1;
  let expected_wrappers = 1u64 + (wrap_count + 1) * (f_a + f_c * k_max);
  assert_eq!(
    measure_prepared(&s, &prepared, &doc_wrappers, "{}"),
    Err(CostRefusal::Complexity {
      estimated: expected_wrappers,
      max: max_cap,
    })
  );

  // Distinct multipliers across wrappers evaluate in O(1) per root via the 3-term memo.
  let mut distinct_roots = String::new();
  let mut expected_distinct = 0u64;
  for k in 1..=distinct_count {
    let w_idx = k % wrap_count;
    distinct_roots.push_str(&format!("r{k}: root(first: {k}) {{ ...W{w_idx} }} "));
    expected_distinct += 1 + f_a + f_c * k.max(10);
  }
  let doc_distinct = format!(
    "{{ {distinct_roots} }}\n\
     {wrappers_defs}\
     fragment F on I {{ {p_spreads} f{base_fields} }}\n\
     fragment P on I {{ {p_sels} }}\n"
  );
  assert_eq!(
    measure_prepared(&s, &prepared, &doc_distinct, "{}"),
    Err(CostRefusal::Complexity {
      estimated: expected_distinct,
      max: max_cap,
    })
  );
}

#[test]
fn changing_multiplier_fragment_cycle_terminates_cleanly() {
  let field_count: u64 = if cfg!(miri) { 8 } else { 257 };
  let chain_len: usize = if cfg!(miri) { 4 } else { 127 };
  let cycle_branches: usize = if cfg!(miri) { 4 } else { 128 };

  let mut iface_fields = String::from("  next(first: Int): I\n");
  let mut a_fields = String::from("  next(first: Int): I\n");
  let mut b_fields = String::from("  next(first: Int): I\n");
  let mut sized_names: Vec<std::boxed::Box<str>> = Vec::with_capacity(field_count as usize);

  for i in 0..field_count {
    let name = format!("f{i}");
    let default_val = 11 + i;
    iface_fields.push_str(&format!("  {name}: [Int]\n"));
    a_fields.push_str(&format!("  {name}(first: Int = {default_val}): [Int]\n"));
    b_fields.push_str(&format!("  {name}: [Int]\n"));
    sized_names.push(name.into_boxed_str());
  }

  let sdl = format!(
    "interface I {{\n{iface_fields}}}\n\
     type A implements I {{\n{a_fields}}}\n\
     type B implements I {{\n{b_fields}}}\n\
     type Query {{ root(first: Int): I }}\n"
  );
  let s = schema_from(&sdl);

  let mut chain = String::new();
  for i in 0..chain_len {
    let next = i + 1;
    chain.push_str(&format!("fragment C{i} on I {{ ...C{next} }}\n"));
  }
  let mut tail_body = String::new();
  for i in 0..field_count {
    tail_body.push_str(&format!("f{i} "));
  }
  for j in 1..=cycle_branches {
    tail_body.push_str(&format!("n{j}: next(first: {j}) {{ ...C0 }} "));
  }
  chain.push_str(&format!("fragment C{chain_len} on I {{ {tail_body} }}\n"));

  let doc = format!("{{ root(first: 10) {{ ...C0 }} }}\n{chain}");
  let mut policy = CostPolicy::new().with_sized_fields(sized_names);
  if cfg!(miri) {
    policy = policy.with_max_complexity(core::num::NonZeroU64::new(100).unwrap());
  }
  assert!(matches!(
    measure_on(&s, policy, &doc, "{}"),
    Err(CostRefusal::Complexity { .. })
  ));
}

#[test]
fn fragment_chain_1024_and_diamond_dag_are_linear_and_saturate() {
  use core::num::NonZeroU64;

  // 1,024-fragment overlapping suffix chain evaluated under multiple multipliers in one pass.
  let chain_sdl = r#"
    interface I {
      edges: [Int]
    }
    type A implements I {
      edges(first: Int = 2): [Int]
    }
    type B implements I {
      edges: [Int]
    }
    type Query {
      root(first: Int): I
    }
  "#;
  let chain_s = schema_from(chain_sdl);
  let chain_policy = CostPolicy::new().with_max_complexity(NonZeroU64::new(u64::MAX).unwrap());

  const N: usize = if cfg!(miri) { 4 } else { 1_024 };
  let mut defs = String::from("fragment P on I { edges }\nfragment Q on I { edges }\n");
  for i in 1..N {
    let next = i + 1;
    defs.push_str(&format!("fragment F{i} on I {{ ...P ...F{next} }}\n"));
  }
  defs.push_str(&format!("fragment F{N} on I {{ ...P ...Q }}\n"));

  let mut fwd = String::new();
  for i in 1..=N {
    fwd.push_str(&format!("...F{i} "));
  }
  let mut rev = String::new();
  for i in (1..=N).rev() {
    rev.push_str(&format!("...F{i} "));
  }

  let chain_doc = format!(
    "{{ a: root(first: 3) {{ ...F1 }} b: root(first: 4) {{ {fwd} }} c: root(first: 5) {{ {rev} }} d: root(first: 50) {{ ...F1 }} }}\n{defs}"
  );

  // Under the three-term ceiling, d = 2 <= A = 10 prices as max(k, 10).
  // F_i carries (N + 2 - i) copies of `edges`, so sum_{i=1..=N} = N * (N + 3) / 2.
  let sum_terms = (N as u64) * ((N as u64) + 3) / 2;
  let expected_chain = (1 + ((N as u64) + 1) * 10)
    + (1 + sum_terms * 10)
    + (1 + sum_terms * 10)
    + (1 + ((N as u64) + 1) * 50);
  if !cfg!(miri) {
    assert_eq!(expected_chain, 10_577_984);
  }
  assert_eq!(
    measure_on(&chain_s, chain_policy, &chain_doc, "{}")
      .unwrap()
      .complexity(),
    expected_chain
  );

  // Diamond DAG and exponential saturation under the three-term `(a, b, c)` memo.
  let dag_sdl = r#"
    interface I {
      f12: [Int]
      f25: [Int]
      f40: [Int]
    }
    type A implements I {
      f12(first: Int = 12): [Int]
      f25(first: Int = 25): [Int]
      f40(first: Int = 40): [Int]
    }
    type B implements I {
      f12: [Int]
      f25: [Int]
      f40: [Int]
    }
    type Query {
      root(first: Int): I
    }
  "#;
  let dag_s = schema_from(dag_sdl);
  let dag_prepared = PreparedCost::new(
    &dag_s,
    CostPolicy::new()
      .with_sized_fields(std::vec!["f12".into(), "f25".into(), "f40".into()])
      .with_max_complexity(NonZeroU64::new(u64::MAX).unwrap()),
  );

  // W_k = 4*f12 + 5*f25 + 17*f40 -> a = 4*2 + 5*15 + 17*30 = 593, c = 26.
  let mut roots = String::new();
  let mut wrappers = String::new();
  let mut expected_dag = 0u64;
  let dag_ks: Vec<u64> = if cfg!(miri) {
    std::vec![1, 45]
  } else {
    (1..=45u64).collect()
  };
  for k in dag_ks {
    roots.push_str(&format!("r{k}: root(first: {k}) {{ ...W{k} }} "));
    wrappers.push_str(&format!("fragment W{k} on I {{ f12 ...D0 }}\n"));
    expected_dag += 1 + 593 + 26 * k.max(10);
  }
  let dag_doc = format!(
    "{{ {roots} }}\n\
     {wrappers}\
     fragment D0 on I {{ f12 ...D1 ...D1 ...D2 }}\n\
     fragment D1 on I {{ f12 ...D2 ...D2 ...D3 }}\n\
     fragment D2 on I {{ f25 ...D3 ...D3 ...D3 }}\n\
     fragment D3 on I {{ f40 }}\n"
  );
  assert_eq!(
    measure_prepared(&dag_s, &dag_prepared, &dag_doc, "{}")
      .unwrap()
      .complexity(),
    expected_dag
  );

  // Exponentially-multiplying DAG saturates cleanly to u64::MAX and is refused even when
  // `max_complexity` is `u64::MAX`.
  let (sat_levels, sat_fanout) = if cfg!(miri) {
    (38usize, 3usize)
  } else {
    (65, 2)
  };
  let mut sat_frags = String::new();
  for i in 0..sat_levels {
    let next = i + 1;
    let spreads = std::vec![format!("...S{next}"); sat_fanout].join(" ");
    sat_frags.push_str(&format!("fragment S{i} on I {{ f12 {spreads} }}\n"));
  }
  sat_frags.push_str(&format!("fragment S{sat_levels} on I {{ f40 }}\n"));
  let sat_doc = if cfg!(miri) {
    format!("{{ a: root(first: 1) {{ ...S0 }} c: root(first: 50) {{ ...S0 }} }}\n{sat_frags}")
  } else {
    format!(
      "{{ a: root(first: 1) {{ ...S0 }} b: root(first: 10) {{ ...S0 }} c: root(first: 50) {{ ...S0 }} }}\n\
       {sat_frags}"
    )
  };
  assert_eq!(
    measure_prepared(&dag_s, &dag_prepared, &sat_doc, "{}"),
    Err(CostRefusal::Complexity {
      estimated: u64::MAX,
      max: u64::MAX,
    })
  );
}

#[test]
fn missing_slicing_value_on_implementor_and_concrete_field_enforces_assumed_floor() {
  let sdl = r#"
    interface I {
      edges: [E]
    }
    type X implements I {
      edges: [E]
    }
    type Y implements I {
      edges(first: Int): [E]
    }
    type E {
      xs(first: Int): [Int]
    }
    type Query {
      root(first: Int): I
      yroot(first: Int): Y
    }
  "#;
  let s = schema_from(sdl);

  // Under k = 1, Y's omitted `first: Int` has no value and no default -> assumed A = 10, so
  // `1 + 10 * (1 + 1000) = 10_011` exceeds the default 10,000 ceiling inline, in a named fragment,
  // in a nested fragment, and on concrete Y alike.
  let expected_refusal = Err(CostRefusal::Complexity {
    estimated: 10_011,
    max: 10_000,
  });
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ root(first: 1) { edges { xs(first: 1000) } } }",
      "{}"
    ),
    expected_refusal
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ root(first: 1) { ...F } } fragment F on I { edges { xs(first: 1000) } }",
      "{}"
    ),
    expected_refusal
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ root(first: 1) { ...Outer } } \
       fragment Outer on I { ...Inner } \
       fragment Inner on I { edges { xs(first: 1000) } }",
      "{}"
    ),
    expected_refusal
  );
  assert_eq!(
    measure_on(
      &s,
      CostPolicy::new(),
      "{ yroot(first: 1) { edges { xs(first: 1000) } } }",
      "{}"
    ),
    expected_refusal
  );
}

#[test]
fn wide_interface_reuses_implementor_scan_and_skips_non_list_leaves() {
  use core::num::NonZeroU64;

  let field_pairs: u64 = if cfg!(miri) { 4 } else { 128 };
  let unrelated_types: usize = if cfg!(miri) { 6 } else { 512 };
  let mut iface_fields = String::new();
  let mut impl_fields = String::new();
  let mut query_sels = String::new();
  for i in 0..field_pairs {
    iface_fields.push_str(&format!("  s{i}: String\n  l{i}: [Int]\n"));
    impl_fields.push_str(&format!("  s{i}: String\n  l{i}(first: Int = 3): [Int]\n"));
    query_sels.push_str(&format!("s{i} l{i} "));
  }
  let mut unrelated = String::new();
  for u in 0..unrelated_types {
    unrelated.push_str(&format!("type U{u} {{ x: Int }}\n"));
  }
  let sdl = format!(
    "interface Wide {{\n{iface_fields}}}\n\
     type OnlyImpl implements Wide {{\n{impl_fields}}}\n\
     {unrelated}\
     type Query {{ wide: Wide }}\n"
  );
  let s = schema_from(&sdl);
  let policy = CostPolicy::new().with_max_complexity(NonZeroU64::new(100_000).unwrap());
  assert_eq!(
    measure_on(&s, policy, &format!("{{ wide {{ {query_sels} }} }}"), "{}")
      .unwrap()
      .complexity(),
    1 + field_pairs + field_pairs * 3
  );
}

#[test]
fn overlapping_interfaces_share_and_bucket_concrete_field_summaries() {
  use core::num::NonZeroU64;

  let iface_count: u64 = if cfg!(miri) { 2 } else { 16 };
  let field_count: u64 = if cfg!(miri) { 2 } else { 16 };
  let p_count: u64 = if cfg!(miri) { 3 } else { 8 };
  let obj_count: u64 = if cfg!(miri) { 4 } else { 32 };

  // Part A: `iface_count` interfaces sharing `field_count` list fields across identical implementors.
  // Part B: `p_count` interfaces with distinct overlapping implementor sets sharing `g`, where O0
  // has `first: Int = 7` and O1.. have `first: Int = 2`, so P0 (omitting O0) gets 2 while P1.. get 7.
  let mut field_decls = String::new();
  let mut obj_field_decls = String::new();
  let mut f_sels = String::new();
  for f in 0..field_count {
    field_decls.push_str(&format!("  f{f}: [Int]\n"));
    obj_field_decls.push_str(&format!("  f{f}(first: Int = 1): [Int]\n"));
    f_sels.push_str(&format!("f{f} "));
  }

  let mut sdl = String::new();
  let mut query_fields = String::new();
  let mut query_sels = String::new();
  for i in 0..iface_count {
    sdl.push_str(&format!("interface I{i} {{\n{field_decls}}}\n"));
    query_fields.push_str(&format!("  i{i}: I{i}\n"));
    query_sels.push_str(&format!("i{i} {{ {f_sels} }} "));
  }
  for p in 0..p_count {
    sdl.push_str(&format!("interface P{p} {{\n  g: [Int]\n}}\n"));
    query_fields.push_str(&format!("  p{p}: P{p}\n"));
    query_sels.push_str(&format!("p{p} {{ g }} "));
  }

  let all_i = (0..iface_count)
    .map(|i| format!("I{i}"))
    .collect::<Vec<_>>()
    .join(" & ");
  for o in 0..obj_count {
    let mut p_impls = Vec::new();
    for p in 0..p_count {
      if o != p {
        p_impls.push(format!("P{p}"));
      }
    }
    let g_default = if o == 0 { 7 } else { 2 };
    sdl.push_str(&format!(
      "type O{o} implements {all_i} & {} {{\n{obj_field_decls}  g(first: Int = {g_default}): [Int]\n}}\n",
      p_impls.join(" & ")
    ));
  }
  sdl.push_str(&format!("type Query {{\n{query_fields}}}\n"));

  let s = schema_from(&sdl);
  let policy = CostPolicy::new().with_max_complexity(NonZeroU64::new(100_000).unwrap());
  let expected = iface_count * (1 + field_count) + (1 + 2) + (p_count - 1) * (1 + 7);
  assert_eq!(
    measure_on(&s, policy, &format!("{{ {query_sels} }}"), "{}")
      .unwrap()
      .complexity(),
    expected
  );
}

#[test]
fn diverse_implementor_only_slicing_args_and_cached_null_profiles() {
  use core::num::NonZeroU64;

  // Part A: custom slicing argument names covering every combination of omitted /
  // declared-without-default / default = 1 on an interface exposing no arguments.
  let arg_count: usize = if cfg!(miri) { 2 } else { 5 };
  let combo_count = 3usize.pow(arg_count as u32);
  let alias_count: u64 = if cfg!(miri) { 8 } else { 32 };
  let arg_names: Vec<std::boxed::Box<str>> = (0..arg_count)
    .map(|i| format!("s{i}").into_boxed_str())
    .collect();
  let mut sdl = String::from("interface I { nodes: [Int] }\n");
  for combo in 0..combo_count {
    let mut x = combo;
    let mut args = Vec::new();
    for i in 0..arg_count {
      match x % 3 {
        0 => {}
        1 => args.push(format!("s{i}: Int")),
        2 => args.push(format!("s{i}: Int = 1")),
        _ => unreachable!(),
      }
      x /= 3;
    }
    let arg_list = if args.is_empty() {
      String::new()
    } else {
      format!("({})", args.join(", "))
    };
    sdl.push_str(&format!(
      "type T{combo} implements I {{ nodes{arg_list}: [Int] }}\n"
    ));
  }
  // Part B: interface declaring slicing args `s0` and `s1` with disjoint implementor defaults.
  sdl.push_str(
    "interface J { edges(s0: Int, s1: Int): [Int] }\n\
     type JA implements J { edges(s0: Int = 3, s1: Int): [Int] }\n\
     type JB implements J { edges(s0: Int, s1: Int = 4): [Int] }\n\
     type Query { root(s0: Int): I  jroot(s0: Int): J }\n",
  );

  let s = schema_from(&sdl);
  let policy = CostPolicy::new()
    .with_slicing_arguments(arg_names)
    .expect("slicing argument names are within MAX_SLICING_ARGUMENTS")
    .with_max_complexity(NonZeroU64::new(100_000).unwrap());
  let prepared = PreparedCost::new(&s, policy);

  let aliases: String = (0..alias_count).map(|a| format!("a{a}: nodes ")).collect();
  let q_a = format!("{{ r1: root(s0: 1) {{ {aliases} }} r20: root(s0: 20) {{ {aliases} }} }}");
  assert_eq!(
    measure_prepared(&s, &prepared, &q_a, "{}")
      .unwrap()
      .complexity(),
    (1 + alias_count * 10) + (1 + alias_count * 20)
  );

  // Repeated aliases exercising all-default fast path, exact mask table lookups, and int override.
  let q_b = "{ jroot(s0: 50) { \
    e1: edges e2: edges \
    n1: edges(s0: null) n2: edges(s0: null) \
    m1: edges(s1: null) m2: edges(s1: null) \
    i1: edges(s0: 2, s1: null) \
  } }";
  // e1, e2: all defaults active -> Const(max(3, 4)) = 4 each -> 8
  // n1, n2: s0 null -> JA falls back to A = 10, JB gives max(10, 4) = 10 -> 10 each -> 20
  // m1, m2: s1 null -> JA gives max(10, 3) = 10, JB falls back to A = 10 -> 10 each -> 20
  // i1: s0 = 2, s1 = null -> Const(10) -> 10
  assert_eq!(
    measure_prepared(&s, &prepared, q_b, "{}")
      .unwrap()
      .complexity(),
    1 + 8 + 20 + 20 + 10
  );
}

#[test]
fn prepared_cost_is_send_sync_and_serves_many_requests() {
  fn assert_send_sync<T: Send + Sync>() {}
  assert_send_sync::<PreparedCost>();

  let sdl = r#"
    interface EmptyIface {
      items(first: Int = 7): [Int]
      bare: [Int]
    }
    interface RootIface {
      conn(first: Int): Conn
    }
    type RealRoot implements RootIface {
      conn(first: Int = 40): Conn
    }
    type Conn {
      edges: [Int]
    }
    type Query {
      empty: EmptyIface
      root: RootIface
      direct(first: Int): Conn
    }
  "#;
  let s = schema_from(sdl);
  let policy = CostPolicy::new();
  let prepared = PreparedCost::new(&s, policy.clone());
  assert_eq!(prepared.policy(), &policy);
  assert_eq!(prepared.introspection_sizes(), &IntrospectionSizes::of(&s));

  // Reuse the same `&PreparedCost` across distinct operations, variables, and refusals.
  assert_eq!(
    measure_prepared(&s, &prepared, "{ empty { items } }", "{}")
      .unwrap()
      .complexity(),
    1 + 7
  );
  assert_eq!(
    measure_prepared(&s, &prepared, "{ empty { items(first: null) } }", "{}")
      .unwrap()
      .complexity(),
    1 + 10
  );
  assert_eq!(
    measure_prepared(&s, &prepared, "{ empty { bare } }", "{}")
      .unwrap()
      .complexity(),
    1 + 10
  );
  assert_eq!(
    measure_prepared(&s, &prepared, "{ root { conn { edges } } }", "{}")
      .unwrap()
      .complexity(),
    1 + 1 + 40
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "query ($n: Int) { direct(first: $n) { edges } }",
      r#"{"n": 25}"#
    )
    .unwrap()
    .complexity(),
    1 + 25
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "query ($n: Int) { direct(first: $n) { edges } }",
      r#"{"n": 10000}"#
    ),
    Err(CostRefusal::Complexity {
      estimated: 10_001,
      max: 10_000,
    })
  );
}

#[test]
fn concrete_field_default_order_and_many_non_slicing_args() {
  let non_slicing_count = if cfg!(miri) { 6 } else { 32 };
  let mut non_slicing = String::new();
  for i in 0..non_slicing_count {
    non_slicing.push_str(&format!("p{i}: String, "));
  }
  let sdl = format!(
    "type Conn {{\n  edges({non_slicing}s0: Int = 100, s1: Int = 50, s2: Int = 20, s3: Int): [Int]\n}}\n\
     type Query {{ conn(first: Int): Conn }}\n"
  );
  let s = schema_from(&sdl);
  let policy = CostPolicy::new()
    .with_slicing_arguments(std::vec![
      "first".into(),
      "s0".into(),
      "s1".into(),
      "s2".into(),
      "s3".into(),
    ])
    .expect("5 slicing argument names are within MAX_SLICING_ARGUMENTS");
  let prepared = PreparedCost::new(&s, policy);

  assert_eq!(
    measure_prepared(&s, &prepared, "{ conn(first: 500) { edges } }", "{}")
      .unwrap()
      .complexity(),
    1 + 100
  );
  assert_eq!(
    measure_prepared(&s, &prepared, "{ conn(first: 500) { edges(s0: 2) } }", "{}")
      .unwrap()
      .complexity(),
    1 + 50
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ conn(first: 500) { edges(s0: 2, s1: null, s2: 3) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ conn(first: 500) { edges(s0: null, s1: null, s2: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ conn(first: 1) { edges(s0: null, s1: null, s2: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "query ($x: Int) { conn(first: 500) { edges(s0: $x) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 100
  );
}

#[test]
fn overlapping_interfaces_with_many_distinct_default_triples_reuse_prepared_plan() {
  use core::num::NonZeroU64;

  let iface_count: u64 = if cfg!(miri) { 2 } else { 16 };
  let field_count: u64 = if cfg!(miri) { 2 } else { 8 };
  let common_count: u64 = if cfg!(miri) { 3 } else { 64 };

  // Overlapping interfaces sharing list fields and a sliced field `g` over common implementors
  // with distinct `(first, last, limit)` default triples plus unique per-interface implementors.
  let mut iface_fields = String::new();
  let mut f_sels = String::new();
  for f in 0..field_count {
    iface_fields.push_str(&format!("  f{f}: [Int]\n"));
    f_sels.push_str(&format!("f{f} "));
  }
  iface_fields.push_str("  g(first: Int, last: Int, limit: Int): [Int]\n");

  let mut sdl = String::new();
  let mut query_fields = String::new();
  let mut q_f_sels = String::new();
  let mut q_g_override_sels = String::new();
  let mut q_g_default_sels = String::new();
  for i in 0..iface_count {
    sdl.push_str(&format!("interface I{i} {{\n{iface_fields}}}\n"));
    query_fields.push_str(&format!("  i{i}: I{i}\n"));
    q_f_sels.push_str(&format!("i{i} {{ {f_sels} }} "));
    q_g_override_sels.push_str(&format!("i{i} {{ g(first: 2) }} "));
    q_g_default_sels.push_str(&format!("i{i} {{ g }} "));
  }

  let all_i = (0..iface_count)
    .map(|i| format!("I{i}"))
    .collect::<Vec<_>>()
    .join(" & ");
  for o in 0..common_count {
    let f1 = 2 + (o % 37);
    let f2 = 2 + (o % 41);
    let f3 = 2 + (o % 43);
    let g1 = 3 + (o % 19);
    let g2 = 3 + (o % 23);
    let g3 = 3 + (o % 29);
    let mut body = String::new();
    for f in 0..field_count {
      body.push_str(&format!(
        "  f{f}(first: Int = {f1}, last: Int = {f2}, limit: Int = {f3}): [Int]\n"
      ));
    }
    body.push_str(&format!(
      "  g(first: Int = {g1}, last: Int = {g2}, limit: Int = {g3}): [Int]\n"
    ));
    sdl.push_str(&format!("type O{o} implements {all_i} {{\n{body}}}\n"));
  }
  for i in 0..iface_count {
    let mut body = String::new();
    for f in 0..field_count {
      body.push_str(&format!("  f{f}(first: Int = {}): [Int]\n", 50 + i));
    }
    body.push_str(&format!(
      "  g(first: Int = {}, last: Int = 3, limit: Int = 3): [Int]\n",
      60 + i
    ));
    sdl.push_str(&format!("type U{i} implements I{i} {{\n{body}}}\n"));
  }
  sdl.push_str(&format!("type Query {{\n{query_fields}}}\n"));

  let s = schema_from(&sdl);
  let policy = CostPolicy::new().with_max_complexity(NonZeroU64::new(100_000).unwrap());
  let prepared = PreparedCost::new(&s, policy);

  let expected_q1: u64 = (0..iface_count).map(|i| 1 + field_count * (50 + i)).sum();
  assert_eq!(
    measure_prepared(&s, &prepared, &format!("{{ {q_f_sels} }}"), "{}")
      .unwrap()
      .complexity(),
    expected_q1
  );
  let max_g2 = (0..common_count).map(|o| 3 + (o % 23)).max().unwrap();
  let max_g3 = (0..common_count).map(|o| 3 + (o % 29)).max().unwrap();
  assert_eq!(
    measure_prepared(&s, &prepared, &format!("{{ {q_g_override_sels} }}"), "{}")
      .unwrap()
      .complexity(),
    iface_count * (1 + 2u64.max(max_g2).max(max_g3))
  );
  let expected_q3: u64 = (0..iface_count).map(|i| 1 + 60 + i).sum();
  assert_eq!(
    measure_prepared(&s, &prepared, &format!("{{ {q_g_default_sels} }}"), "{}")
      .unwrap()
      .complexity(),
    expected_q3
  );
}

#[test]
fn policy_refuses_seventh_slicing_argument_name() {
  assert_eq!(MAX_SLICING_ARGUMENTS, 6);

  let six: Vec<std::boxed::Box<str>> = ["a", "b", "c", "d", "e", "f"]
    .into_iter()
    .map(Into::into)
    .collect();
  let ok = CostPolicy::new()
    .with_slicing_arguments(six)
    .expect("6 slicing argument names must be accepted");
  assert_eq!(ok.slicing_arguments().len(), 6);

  // A 7-name configuration (`a..g`) is refused at policy construction.
  let seven: Vec<std::boxed::Box<str>> = ["a", "b", "c", "d", "e", "f", "g"]
    .into_iter()
    .map(Into::into)
    .collect();
  let err: TooManySlicingArguments = CostPolicy::new()
    .with_slicing_arguments(seven)
    .expect_err("a seventh slicing argument name must be refused");
  assert_eq!(err.count(), 7);
  assert_eq!(err.max(), 6);
  assert_eq!(
    err.to_string(),
    "slicing_arguments has 7 entries, exceeding the maximum of 6"
  );
}

#[test]
fn six_defaulted_slicing_arguments_are_exact_for_all_64_written_masks() {
  use core::num::NonZeroU64;

  let slicing_names: Vec<std::boxed::Box<str>> =
    (0..6).map(|i| format!("s{i}").into_boxed_str()).collect();
  let args_6 = (0..6)
    .map(|i| format!("s{i}: Int"))
    .collect::<Vec<_>>()
    .join(", ");

  // All 6 slicing arguments carry Int defaults across implementors with overlapping and disjoint
  // subsets, mixing defaults below and above assumed_list_size = 10:
  //   A: {s0=2, s1=3, s2=4}         (mask 0b000111)
  //   B: {s3=5, s4=6, s5=7}         (mask 0b111000)
  //   C: {s0=12, s3=15}             (mask 0b001001)
  //   D: {s1=20, s4=8, s5=9}        (mask 0b110010)
  let sdl = format!(
    "interface I6 {{ edges({args_6}): [Int] }}\n\
     type A implements I6 {{ edges(s0: Int = 2, s1: Int = 3, s2: Int = 4, s3: Int, s4: Int, s5: Int): [Int] }}\n\
     type B implements I6 {{ edges(s0: Int, s1: Int, s2: Int, s3: Int = 5, s4: Int = 6, s5: Int = 7): [Int] }}\n\
     type C implements I6 {{ edges(s0: Int = 12, s1: Int, s2: Int, s3: Int = 15, s4: Int, s5: Int): [Int] }}\n\
     type D implements I6 {{ edges(s0: Int, s1: Int = 20, s2: Int, s3: Int, s4: Int = 8, s5: Int = 9): [Int] }}\n\
     type Query {{\n\
       r(s0: Int): I6\n\
       a(s0: Int): A\n\
       b(s0: Int): B\n\
       c(s0: Int): C\n\
       d(s0: Int): D\n\
     }}\n"
  );

  let s = schema_from(&sdl);
  let policy = CostPolicy::new()
    .with_slicing_arguments(slicing_names)
    .expect("6 slicing argument names are within MAX_SLICING_ARGUMENTS")
    .with_max_complexity(NonZeroU64::new(100_000).unwrap());
  let prepared = PreparedCost::new(&s, policy);

  let arg_max_defaults: [u64; 6] = [12, 20, 4, 15, 8, 9];
  let assumed = 10u64;

  // Exhaustively verify all 2^6 = 64 written-null masks inline, in named fragments, and against
  // every concrete implementor under k < A, k == A, and k > A. Because I6 declares slicing
  // arguments, neither concrete implementor nor the interface inherits `k`.
  let masks: Vec<u32> = if cfg!(miri) {
    std::vec![0, 0b000111, 0b111000, 63]
  } else {
    (0u32..64).collect()
  };
  let ks: &[u64] = if cfg!(miri) {
    &[1, 500]
  } else {
    &[1, assumed, 500]
  };
  for null_mask in masks {
    let mut arg_parts = Vec::new();
    for i in 0..6 {
      if ((null_mask >> i) & 1) != 0 {
        arg_parts.push(format!("s{i}: null"));
      }
    }
    let arg_clause = if arg_parts.is_empty() {
      String::new()
    } else {
      format!("({})", arg_parts.join(", "))
    };

    let needs_default_mask = 63u32 & !null_mask;
    let mut sliced_max = if null_mask != 0 { assumed } else { 0 };
    for (i, &max_d) in arg_max_defaults.iter().enumerate() {
      if ((needs_default_mask >> i) & 1) != 0 {
        sliced_max = sliced_max.max(max_d);
      }
    }

    for &k in ks {
      let expected = 1 + sliced_max;

      let inline = measure_prepared(
        &s,
        &prepared,
        &format!("{{ r(s0: {k}) {{ edges{arg_clause} }} }}"),
        "{}",
      )
      .unwrap()
      .complexity();
      let named = measure_prepared(
        &s,
        &prepared,
        &format!("{{ r(s0: {k}) {{ ...F }} }} fragment F on I6 {{ edges{arg_clause} }}"),
        "{}",
      )
      .unwrap()
      .complexity();

      assert_eq!(inline, expected, "null_mask={null_mask:#08b} k={k} inline");
      assert_eq!(named, inline, "null_mask={null_mask:#08b} k={k} named");

      let mut worst_concrete = 0u64;
      for concrete in ["a", "b", "c", "d"] {
        let runtime_cost = measure_prepared(
          &s,
          &prepared,
          &format!("{{ {concrete}(s0: {k}) {{ edges{arg_clause} }} }}"),
          "{}",
        )
        .unwrap()
        .complexity();
        assert!(
          inline >= runtime_cost,
          "under-estimated {concrete} at null_mask={null_mask:#08b} k={k}: {inline} < {runtime_cost}"
        );
        worst_concrete = worst_concrete.max(runtime_cost);
      }
      assert_eq!(
        inline, worst_concrete,
        "exact interface bound diverged at null_mask={null_mask:#08b} k={k}"
      );
    }
  }

  // Concrete integer on one arg slices every implementor even when all other five are `null`.
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ r(s0: 500) { edges(s0: 2, s1: null, s2: null, s3: null, s4: null, s5: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10
  );
}

#[test]
fn wide_concrete_field_shared_across_distinct_single_slot_interfaces() {
  use core::num::NonZeroU64;

  let non_slicing_count = if cfg!(miri) { 6 } else { 58 };
  let slicing_names: Vec<std::boxed::Box<str>> =
    (0..6).map(|i| format!("s{i}").into_boxed_str()).collect();
  let non_slicing = (0..non_slicing_count)
    .map(|i| format!("p{i}: String"))
    .collect::<Vec<_>>()
    .join(", ");
  let wide_slicing = (0..6)
    .map(|i| format!("s{i}: Int = {}", 3 + 2 * i))
    .collect::<Vec<_>>()
    .join(", ");

  let mut sdl = String::new();
  let mut query_fields = String::new();
  for i in 0..6 {
    sdl.push_str(&format!("interface I{i} {{ items(s{i}: Int): [Int] }}\n"));
    query_fields.push_str(&format!("  i{i}: I{i}\n"));
  }
  let all_i = (0..6)
    .map(|i| format!("I{i}"))
    .collect::<Vec<_>>()
    .join(" & ");
  sdl.push_str(&format!(
    "type WideObj implements {all_i} {{ items({non_slicing}, {wide_slicing}): [Int] }}\n\
     type Query {{\n{query_fields}}}\n"
  ));

  let s = schema_from(&sdl);
  let policy = CostPolicy::new()
    .with_slicing_arguments(slicing_names)
    .expect("6 slicing argument names are within MAX_SLICING_ARGUMENTS")
    .with_max_complexity(NonZeroU64::new(100_000).unwrap());
  let prepared = PreparedCost::new(&s, policy);

  // On I5 (declaring s5), WideObj has s5 = 13 and impl-only s0..s4 with max 11:
  // omitting s5 gives 13; overriding s5: 2 excludes 13 and leaves impl-only max 11.
  assert_eq!(
    measure_prepared(&s, &prepared, "{ i5 { items } }", "{}")
      .unwrap()
      .complexity(),
    1 + 13
  );
  assert_eq!(
    measure_prepared(&s, &prepared, "{ i5 { items(s5: 2) } }", "{}")
      .unwrap()
      .complexity(),
    1 + 11
  );
  // On I0 (declaring s0), overriding s0: 2 leaves impl-only max s5 = 13.
  assert_eq!(
    measure_prepared(&s, &prepared, "{ i0 { items(s0: 2) } }", "{}")
      .unwrap()
      .complexity(),
    1 + 13
  );
}

#[test]
fn duplicate_ast_arguments_use_first_occurrence_matching_executor() {
  let sdl = r#"
    interface I {
      edges(first: Int): [Int]
    }
    type A implements I {
      edges(first: Int = 20): [Int]
    }
    type Conn {
      edges(first: Int): [Int]
    }
    type Query {
      conn(first: Int): Conn
      iconn(first: Int): I
      items(first: Int = 500): [Int]
    }
  "#;
  let s = schema_from(sdl);
  let prepared = PreparedCost::new(&s, CostPolicy::new());

  // First occurrence is `null`, so later duplicate `first: 1` does not override `assumed_list_size`.
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ conn(first: 10000) { edges(first: null, first: 1) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    11
  );
  // First occurrence is an absent variable on an un-defaulted arg -> `assumed_list_size`, not `1`.
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "query ($n: Int) { conn(first: 10000) { edges(first: $n, first: 1) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    11
  );
  // First occurrence is concrete `1`, matching executor's stop-at-first lookup.
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ conn(first: 10000) { edges(first: 1, first: null) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    2
  );
  // First occurrence is an absent variable on a defaulted arg -> schema default 500 applies.
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "query ($n: Int) { items(first: $n, first: 1) }",
      "{}"
    )
    .unwrap()
    .complexity(),
    500
  );
  // Interface field: first occurrence `null` overrides A's default 20 to `assumed_list_size` (10)
  // and does not let later duplicate `first: 1` win.
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ iconn(first: 10000) { edges(first: null, first: 1) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    11
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "query ($n: Int) { iconn(first: 10000) { edges(first: $n, first: 1) } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    21
  );
}

#[test]
fn long_schema_names_and_empty_slicing_policy_keep_introspection_and_measure_fast() {
  let pad = if cfg!(miri) { 256 } else { 32_768 };
  let alias_count = if cfg!(miri) { 16usize } else { 200usize };
  let big_type = format!("T{}", "a".repeat(pad));
  let big_scalar = format!("S{}", "b".repeat(pad));
  let sdl = format!(
    "scalar {big_scalar}\n\
     interface I {{ xs(last: {big_scalar}): [Int] }}\n\
     type {big_type} implements I {{ xs(last: {big_scalar}): [Int] }}\n\
     type Query {{ r: {big_type}  ir: I }}\n"
  );
  let s = schema_from(&sdl);
  let prepared = PreparedCost::new(&s, CostPolicy::new());
  let aliases: String = (0..alias_count).map(|i| format!("a{i}: xs ")).collect();
  assert_eq!(
    measure_prepared(&s, &prepared, &format!("{{ r {{ {aliases} }} }}"), "{}")
      .unwrap()
      .complexity(),
    1 + (alias_count as u64) * 10
  );
  assert_eq!(
    measure_prepared(&s, &prepared, "{ ir { xs } }", "{}")
      .unwrap()
      .complexity(),
    1 + 10
  );

  // Empty slicing policy still resolves introspection list counts in PreparedCost.
  let no_slice = PreparedCost::new(
    &s,
    CostPolicy::new()
      .with_slicing_arguments(Vec::new())
      .expect("empty slicing argument list is within MAX_SLICING_ARGUMENTS"),
  );
  let t = no_slice.introspection_sizes().types();
  assert_eq!(
    measure_prepared(&s, &no_slice, "{ __schema { types { name } } }", "{}")
      .unwrap()
      .complexity(),
    1 + 2 * t
  );
}

#[test]
fn measuring_small_operation_ignores_unrelated_document_fragments() {
  let s = schema();
  let prepared = PreparedCost::new(s, CostPolicy::new());

  let count = if cfg!(miri) { 32 } else { 2_000 };
  let mut doc_src = String::from(
    "query Small { version }\n\
     query SmallSpread { ...Tiny ...Tiny }\n\
     fragment Tiny on Query { version }\n\
     query Big { ...F0 }\n",
  );
  for i in 0..count {
    if i + 1 < count {
      let next = i + 1;
      doc_src.push_str(&format!("fragment F{i} on Query {{ ...F{next} }}\n"));
    } else {
      doc_src.push_str(&format!("fragment F{i} on Query {{ version }}\n"));
    }
  }
  let doc = parse_doc(&doc_src);
  let empty = crate::coerce::Coerced::<()>::new();

  let small = get_operation(&doc, Some("Small")).unwrap();
  assert_eq!(
    measure(s, &prepared, &doc, small, &empty)
      .unwrap()
      .complexity(),
    1
  );

  let small_spread = get_operation(&doc, Some("SmallSpread")).unwrap();
  assert_eq!(
    measure(s, &prepared, &doc, small_spread, &empty)
      .unwrap()
      .complexity(),
    2
  );

  let big = get_operation(&doc, Some("Big")).unwrap();
  assert_eq!(
    measure(s, &prepared, &doc, big, &empty)
      .unwrap()
      .complexity(),
    1
  );
}

#[test]
fn declared_slicing_interface_with_d_equal_a_never_inherits_parent_k() {
  let sdl = r#"
    interface C {
      nodes(first: Int): [Int]
    }
    type X implements C {
      nodes(first: Int): [Int]
    }
    type Y implements C {
      nodes(first: Int = 10): [Int]
    }
    interface Mixed {
      nodes: [Int]
    }
    type Plain implements Mixed {
      nodes: [Int]
    }
    type Defaulted implements Mixed {
      nodes(first: Int = 10): [Int]
    }
    type Query {
      conn(first: Int): C
      xconn(first: Int): X
      yconn(first: Int): Y
      mixed(first: Int): Mixed
    }
  "#;
  let s = schema_from(sdl);
  let prepared = PreparedCost::new(&s, CostPolicy::new());

  // Neither X nor Y inherits `k`: X falls back to A = 10 and Y defaults to D = A = 10.
  // Inline, named fragment, and concrete forms all cost 11 for k below, equal to, and above A.
  for k in [1u64, 10, 100_000] {
    for q in [
      format!("{{ conn(first: {k}) {{ nodes }} }}"),
      format!("{{ conn(first: {k}) {{ ...F }} }} fragment F on C {{ nodes }}"),
      format!("{{ conn(first: {k}) {{ nodes(first: null) }} }}"),
      format!("{{ xconn(first: {k}) {{ nodes }} }}"),
      format!("{{ yconn(first: {k}) {{ nodes }} }}"),
    ] {
      assert_eq!(
        measure_prepared(&s, &prepared, &q, "{}")
          .unwrap()
          .complexity(),
        11,
        "unexpected cost for k={k}: {q}"
      );
    }
  }

  // By contrast, Mixed.Plain truly lacks any slicing declaration and therefore inherits `k`.
  for k in [1u64, 10] {
    assert_eq!(
      measure_prepared(
        &s,
        &prepared,
        &format!("{{ mixed(first: {k}) {{ nodes }} }}"),
        "{}"
      )
      .unwrap()
      .complexity(),
      11
    );
    assert_eq!(
      measure_prepared(
        &s,
        &prepared,
        &format!("{{ mixed(first: {k}) {{ ...M }} }} fragment M on Mixed {{ nodes }}"),
        "{}"
      )
      .unwrap()
      .complexity(),
      11
    );
  }
  assert_eq!(
    measure_prepared(&s, &prepared, "{ mixed(first: 100000) { nodes } }", "{}"),
    Err(CostRefusal::Complexity {
      estimated: 100_001,
      max: 10_000,
    })
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ mixed(first: 100000) { ...M } } fragment M on Mixed { nodes }",
      "{}"
    ),
    Err(CostRefusal::Complexity {
      estimated: 100_001,
      max: 10_000,
    })
  );
}

#[test]
fn fragment_radix_index_handles_long_names_shared_prefixes_duplicates_and_cycles() {
  let s = schema();
  let prepared = PreparedCost::new(s, CostPolicy::new());

  // 1. One long fragment name followed by many short names, plus edge-splitting cases
  //    (FooBar -> Foo -> FooBaz), duplicates (first wins), unknown spreads, and cycles.
  let long_pad = if cfg!(miri) { 256 } else { 4_096 };
  let extra_frags = if cfg!(miri) { 16 } else { 64 };
  let long_name = format!("L{}", "a".repeat(long_pad));
  let mut doc_a = format!(
    "query Q {{ ...{long_name} ...Foo ...FooBar ...FooBaz ...Dup ...Unknown ...CycA }}\n\
     fragment {long_name} on Query {{ version }}\n\
     fragment FooBar on Query {{ a: version b: version }}\n\
     fragment Foo on Query {{ version }}\n\
     fragment FooBaz on Query {{ a: version b: version c: version }}\n\
     fragment Dup on Query {{ version }}\n\
     fragment Dup on Query {{ a: version b: version c: version d: version }}\n\
     fragment CycA on Query {{ version ...CycB }}\n\
     fragment CycB on Query {{ ...CycA }}\n"
  );
  for i in 0..extra_frags {
    doc_a.push_str(&format!("fragment S{i} on Query {{ version }}\n"));
  }
  // 1 (long) + 1 (Foo) + 2 (FooBar) + 3 (FooBaz) + 1 (first Dup) + 0 (Unknown) + 1 (CycA) = 9.
  assert_eq!(
    measure_prepared(s, &prepared, &doc_a, "{}")
      .unwrap()
      .complexity(),
    9
  );

  // 2. Sorted fragment names sharing a long common prefix.
  let prefix = format!("P{}", "x".repeat(128));
  let last_idx = extra_frags - 1;
  let mut doc_b = format!("query Q {{ ...{prefix}_0000 ...{prefix}_{last_idx:04} }}\n");
  for i in 0..extra_frags {
    doc_b.push_str(&format!(
      "fragment {prefix}_{i:04} on Query {{ version }}\n"
    ));
  }
  assert_eq!(
    measure_prepared(s, &prepared, &doc_b, "{}")
      .unwrap()
      .complexity(),
    2
  );
}

#[test]
fn wide_interface_and_shared_prefix_object_groups_prepare_and_measure_linearly() {
  use core::num::NonZeroU64;

  let wide_fields: u64 = if cfg!(miri) { 6 } else { 128 };
  let prefix_count: u64 = if cfg!(miri) { 3 } else { 8 };

  // 1. One wide interface with sliced fields and a single implementor.
  let mut iface_body = String::new();
  let mut impl_body = String::new();
  let mut query_sels = String::new();
  let mut expected_wide = 1u64;
  for i in 0..wide_fields {
    let default_val = 2 + (i % 7);
    iface_body.push_str(&format!("  f{i}(first: Int): [Int]\n"));
    impl_body.push_str(&format!("  f{i}(first: Int = {default_val}): [Int]\n"));
    query_sels.push_str(&format!("f{i} "));
    expected_wide += default_val;
  }

  // 2. Objects sharing an interface prefix plus each implementing a unique tail interface,
  //    exercising multi-depth linear object-group partitioning.
  let mut prefix_ifaces = String::new();
  let mut unique_ifaces = String::new();
  let mut prefix_query_fields = String::new();
  for i in 0..prefix_count {
    prefix_ifaces.push_str(&format!("interface P{i} {{ shared(first: Int): [Int] }}\n"));
    unique_ifaces.push_str(&format!("interface U{i} {{ shared(first: Int): [Int] }}\n"));
    prefix_query_fields.push_str(&format!("  u{i}: U{i}\n"));
  }
  let shared_prefix = (0..prefix_count)
    .map(|i| format!("P{i}"))
    .collect::<Vec<_>>()
    .join(" & ");
  let mut objs = String::new();
  for i in 0..prefix_count {
    objs.push_str(&format!(
      "type Obj{i} implements {shared_prefix} & U{i} {{ shared(first: Int = {}): [Int] }}\n",
      3 + i
    ));
  }

  let sdl = format!(
    "interface Wide {{\n{iface_body}}}\n\
     type SingleImpl implements Wide {{\n{impl_body}}}\n\
     {prefix_ifaces}\
     {unique_ifaces}\
     {objs}\
     type Query {{\n  wide: Wide\n  p0: P0\n{prefix_query_fields}}}\n"
  );
  let s = schema_from(&sdl);
  let policy = CostPolicy::new().with_max_complexity(NonZeroU64::new(100_000).unwrap());
  let prepared = PreparedCost::new(&s, policy);

  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      &format!("{{ wide {{ {query_sels} }} }}"),
      "{}"
    )
    .unwrap()
    .complexity(),
    expected_wide
  );
  // P0 is implemented by all Obj0..Obj{prefix_count-1} -> max default is 3 + prefix_count - 1.
  assert_eq!(
    measure_prepared(&s, &prepared, "{ p0 { shared } }", "{}")
      .unwrap()
      .complexity(),
    1 + 3 + (prefix_count - 1)
  );
  // U{pick} is implemented only by Obj{pick} -> default is 3 + pick.
  let pick = prefix_count / 2;
  assert_eq!(
    measure_prepared(&s, &prepared, &format!("{{ u{pick} {{ shared }} }}"), "{}")
      .unwrap()
      .complexity(),
    1 + 3 + pick
  );
}

#[test]
fn spread_free_inline_stack_and_overflow_spill_match_expected_cost() {
  use core::num::{NonZeroU32, NonZeroU64};

  let sdl = r#"
    type Node {
      next: Node
      items(first: Int, last: Int): [Int]
      leaf: Int
    }
    type Query {
      node: Node
      version: String
    }
  "#;
  let s = schema_from(sdl);
  let policy = CostPolicy::new()
    .with_max_depth(NonZeroU32::new(200).unwrap())
    .with_max_complexity(NonZeroU64::new(100_000).unwrap());
  let prepared = PreparedCost::new(&s, policy);

  // Spread-free scalar and sliced-list selections run entirely on inline stack storage.
  assert_eq!(
    measure_prepared(&s, &prepared, "{ version }", "{}")
      .unwrap()
      .complexity(),
    1
  );
  assert_eq!(
    measure_prepared(
      &s,
      &prepared,
      "{ node { ... on Node { items(first: 3, last: 7) leaf } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 7 + 1
  );

  // Chain past INLINE_FRAMES (64) forces FrameStack into overflow spill and back.
  let chain_len: u64 = if cfg!(miri) { 66 } else { 80 };
  let mut deep_doc = String::from("{ node { ...F0 } }\n");
  for i in 0..chain_len {
    if i + 1 < chain_len {
      let next = i + 1;
      deep_doc.push_str(&format!(
        "fragment F{i} on Node {{ next {{ ...F{next} }} }}\n"
      ));
    } else {
      deep_doc.push_str(&format!("fragment F{i} on Node {{ leaf }}\n"));
    }
  }
  let shape = measure_prepared(&s, &prepared, &deep_doc, "{}").unwrap();
  // 1 (node) + (chain_len - 1) (next) + 1 (leaf) = chain_len + 1 depth and complexity.
  assert_eq!(shape.depth(), u32::try_from(chain_len + 1).unwrap());
  assert_eq!(shape.complexity(), chain_len + 1);
}

#[test]
fn sized_fields_bitset_handles_empty_duplicates_and_high_symbols() {
  let s = schema();

  // Empty sized_fields disables inheritance even on `edges` (`Conn.edges` falls back to A = 10).
  let no_sized = PreparedCost::new(s, CostPolicy::new().with_sized_fields(Vec::new()));
  assert_eq!(
    measure_prepared(
      s,
      &no_sized,
      "{ conn(first: 50) { edges { node { id } } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 10 * 3
  );

  // Duplicate and unknown sized_fields entries still inherit `k = 50` on `edges`.
  let dup_sized = PreparedCost::new(
    s,
    CostPolicy::new().with_sized_fields(std::vec![
      "unknownField".into(),
      "edges".into(),
      "edges".into(),
    ]),
  );
  assert_eq!(
    measure_prepared(
      s,
      &dup_sized,
      "{ conn(first: 50) { edges { node { id } } } }",
      "{}"
    )
    .unwrap()
    .complexity(),
    1 + 50 * 3
  );
}

#[test]
fn chunked_tables_span_chunk_boundaries_and_reuse_after_clear() {
  use super::{CHUNK_LEN, ChunkedSlice, ChunkedVec};

  let mut v: ChunkedVec<usize> = ChunkedVec::new();
  assert!(v.is_empty());
  assert_eq!(v.len(), 0);
  assert_eq!(v.iter().count(), 0);

  // Fill across 3 chunks (`2 * CHUNK_LEN + 7`) and check every boundary index.
  let count = 2 * CHUNK_LEN + 7;
  for i in 0..count {
    v.push(i * 3 + 1);
  }
  assert_eq!(v.len(), count);
  assert!(!v.is_empty());
  for &idx in &[0, 1, CHUNK_LEN - 1, CHUNK_LEN, CHUNK_LEN + 1, count - 1] {
    assert_eq!(v[idx], idx * 3 + 1);
  }
  assert_eq!(v.iter().count(), count);
  assert_eq!(
    v.iter().copied().sum::<usize>(),
    (0..count).map(|i| i * 3 + 1).sum()
  );

  // Mutate across chunk boundaries, pop back across a chunk boundary, clear, and reuse.
  v[CHUNK_LEN] = 999;
  assert_eq!(v[CHUNK_LEN], 999);
  assert_eq!(v.last_mut().copied(), Some((count - 1) * 3 + 1));
  if let Some(last) = v.last_mut() {
    *last = 777;
  }
  assert_eq!(v.pop(), Some(777));
  for expected in (CHUNK_LEN - 1..count - 1).rev() {
    let want = if expected == CHUNK_LEN {
      999
    } else {
      expected * 3 + 1
    };
    assert_eq!(v.pop(), Some(want));
  }
  assert_eq!(v.len(), CHUNK_LEN - 1);
  v.push(42);
  v.push(43);
  assert_eq!(v[CHUNK_LEN - 1], 42);
  assert_eq!(v[CHUNK_LEN], 43);
  v.clear();
  assert!(v.is_empty());
  assert_eq!(v.len(), 0);
  assert_eq!(v.last_mut(), None);
  assert_eq!(v.pop(), None);
  assert_eq!(v.iter().count(), 0);

  for i in 0..17usize {
    v.push(i + 10);
  }
  assert_eq!(v.len(), 17);
  assert_eq!(
    v.iter().copied().collect::<Vec<_>>(),
    (10..27).collect::<Vec<_>>()
  );

  // Refill across a chunk boundary again, freeze into `ChunkedSlice`, and verify lookup + OOB.
  v.clear();
  let final_len = CHUNK_LEN + 5;
  for i in 0..final_len {
    v.push(i + 100);
  }
  let slice = ChunkedSlice::from_chunked_vec(v);
  assert_eq!(slice.get(0), Some(&100));
  assert_eq!(slice.get(CHUNK_LEN - 1), Some(&(100 + CHUNK_LEN - 1)));
  assert_eq!(slice.get(CHUNK_LEN), Some(&(100 + CHUNK_LEN)));
  assert_eq!(slice.get(final_len - 1), Some(&(100 + final_len - 1)));
  assert_eq!(slice.get(final_len), None);
  assert_eq!(slice[CHUNK_LEN], 100 + CHUNK_LEN);
  assert_eq!(ChunkedSlice::<usize>::empty().get(0), None);
}

#[test]
fn prepared_cost_handles_chunked_implemented_and_unimplemented_interface_fields() {
  use super::CHUNK_LEN;

  // Spanning `CHUNK_LEN` across both an unimplemented interface (folded without builders) and an
  // implemented interface (folded through `ChunkedVec` builders/runs/accs).
  let per_iface = if cfg!(miri) { 4usize } else { CHUNK_LEN + 10 };
  let mut sdl = String::from("type Item { id: ID }\ninterface Unimpl {\n");
  for i in 0..per_iface {
    sdl.push_str(&std::format!(
      "  u{i}(first: Int = {}): [Item]\n",
      (i % 7) + 2
    ));
  }
  sdl.push_str("}\ninterface ImplIface {\n");
  for i in 0..per_iface {
    sdl.push_str(&std::format!("  f{i}(first: Int): [Item]\n"));
  }
  sdl.push_str("}\ntype Concrete implements ImplIface {\n");
  for i in 0..per_iface {
    sdl.push_str(&std::format!(
      "  f{i}(first: Int = {}): [Item]\n",
      (i % 5) + 3
    ));
  }
  sdl.push_str("}\ntype Query { u: Unimpl i: ImplIface }\n");

  let s = schema_from(&sdl);
  let prepared = PreparedCost::new(&s, CostPolicy::new());
  let last = per_iface - 1;
  let u_default = ((last % 7) + 2) as u64;
  let f_default = ((last % 5) + 3) as u64;

  let q_unimpl = std::format!("{{ u {{ u{last} {{ id }} }} }}");
  assert_eq!(
    measure_prepared(&s, &prepared, &q_unimpl, "{}")
      .unwrap()
      .complexity(),
    1 + u_default * 2
  );

  let q_impl = std::format!("{{ i {{ f{last} {{ id }} }} }}");
  assert_eq!(
    measure_prepared(&s, &prepared, &q_impl, "{}")
      .unwrap()
      .complexity(),
    1 + f_default * 2
  );
}

/// `graphql-js` 17.1.0's `getIntrospectionQuery()` with all seven boolean options enabled and
/// `typeDepth: 9`.
const STANDARD_INTROSPECTION_QUERY: &str = r#"
    query IntrospectionQuery {
      __schema {
        description
        queryType { name kind }
        mutationType { name kind }
        subscriptionType { name kind }
        types {
          ...FullType
        }
        directives(includeDeprecated: true) {
          name
          description
          isRepeatable
          isDeprecated
          deprecationReason
          locations
          args(includeDeprecated: true) {
            ...InputValue
          }
        }
      }
    }

    fragment FullType on __Type {
      kind
      name
      description
      specifiedByURL
      isOneOf
      fields(includeDeprecated: true) {
        name
        description
        args(includeDeprecated: true) {
          ...InputValue
        }
        type {
          ...TypeRef
        }
        isDeprecated
        deprecationReason
      }
      inputFields(includeDeprecated: true) {
        ...InputValue
      }
      interfaces {
        ...TypeRef
      }
      enumValues(includeDeprecated: true) {
        name
        description
        isDeprecated
        deprecationReason
      }
      possibleTypes {
        ...TypeRef
      }
    }

    fragment InputValue on __InputValue {
      name
      description
      type { ...TypeRef }
      defaultValue
      isDeprecated
      deprecationReason
    }

    fragment TypeRef on __Type {
      kind
      name
      ofType {
        name
        kind
        ofType {
          name
          kind
          ofType {
            name
            kind
            ofType {
              name
              kind
              ofType {
                name
                kind
                ofType {
                  name
                  kind
                  ofType {
                    name
                    kind
                    ofType {
                      name
                      kind
                      ofType {
                        name
                        kind
                      }
                    }
                  }
                }
              }
            }
          }
        }
      }
    }
"#;

/// Seven-level `ofType` introspection query form (pre-v17 `graphql-js` default).
const INTROSPECTION_QUERY_DEPTH_7: &str = r#"
query IntrospectionQuery {
  __schema {
    queryType { name }
    mutationType { name }
    subscriptionType { name }
    types { ...FullType }
    directives { name description locations args { ...InputValue } }
  }
}
fragment FullType on __Type {
  kind name description
  fields(includeDeprecated: true) {
    name description
    args { ...InputValue }
    type { ...TypeRef }
    isDeprecated deprecationReason
  }
  inputFields { ...InputValue }
  interfaces { ...TypeRef }
  enumValues(includeDeprecated: true) { name description isDeprecated deprecationReason }
  possibleTypes { ...TypeRef }
}
fragment InputValue on __InputValue { name description type { ...TypeRef } defaultValue }
fragment TypeRef on __Type {
  kind name
  ofType { kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name ofType { kind name } } } } } } }
}
"#;

const EIGHT_TYPE_SDL: &str = r#"
  interface Node { id: ID! }
  type User implements Node { id: ID! name: String friends(first: Int, after: String): [User] }
  type Item implements Node { id: ID! title: String }
  union Search = User | Item
  enum Color { RED GREEN BLUE }
  input Filter { q: String color: Color limit: Int = 10 }
  type Query { node(id: ID!): Node search(filter: Filter, first: Int, after: String): [Search] users(first: Int): [User] }
  type Mutation { rename(id: ID!, name: String!): User }
"#;

fn repeated_introspection_query(copies: usize, extra_root: &str) -> String {
  let (_, fragments) = STANDARD_INTROSPECTION_QUERY
    .split_once("fragment FullType")
    .expect("standard introspection query defines FullType");
  let mut out = String::from("query RepeatedIntrospection {\n");
  for i in 0..copies {
    out.push_str(&format!(
      "  s{i}: __schema {{\n\
       \x20   description\n\
       \x20   queryType {{ name kind }}\n\
       \x20   mutationType {{ name kind }}\n\
       \x20   subscriptionType {{ name kind }}\n\
       \x20   types {{ ...FullType }}\n\
       \x20   directives(includeDeprecated: true) {{\n\
       \x20     name\n\
       \x20     description\n\
       \x20     isRepeatable\n\
       \x20     isDeprecated\n\
       \x20     deprecationReason\n\
       \x20     locations\n\
       \x20     args(includeDeprecated: true) {{ ...InputValue }}\n\
       \x20   }}\n\
       \x20 }}\n"
    ));
  }
  if !extra_root.is_empty() {
    out.push_str("  ");
    out.push_str(extra_root);
    out.push('\n');
  }
  out.push_str("}\nfragment FullType");
  out.push_str(fragments);
  out
}

#[test]
fn standard_introspection_passes_default_policy_on_minimal_eight_type_and_perf_schemas() {
  // 1. Single-field schema (`Int`, `Float`, `ID` unreferenced -> 11 introspected types).
  let minimal = schema_from("type Query { a: String }");
  let prepared_min = PreparedCost::new(&minimal, CostPolicy::new());
  assert_eq!(prepared_min.max_introspection_complexity().get(), 22_118);
  let shape_min = measure_standard_introspection(&minimal, &prepared_min)
    .expect("standard introspection query must pass on single-field schema");
  assert_eq!(shape_min.complexity(), 11_059);
  assert_eq!(shape_min.introspection_complexity(), 11_059);
  let shape_min_7 = measure_introspection_depth_7(&minimal, &prepared_min)
    .expect("7-level introspection query must pass on single-field schema");
  assert_eq!(shape_min_7.complexity(), 9_064);
  assert_eq!(shape_min_7.introspection_complexity(), 9_064);

  // 2. Eight-type schema (`Float` unreferenced -> 20 introspected types).
  let eight = schema_from(EIGHT_TYPE_SDL);
  let prepared_eight = PreparedCost::new(&eight, CostPolicy::new());
  assert_eq!(prepared_eight.max_introspection_complexity().get(), 76_292);
  let shape_eight = measure_standard_introspection(&eight, &prepared_eight)
    .expect("standard introspection query must pass on eight-type schema");
  assert_eq!(shape_eight.complexity(), 38_146);
  assert_eq!(shape_eight.introspection_complexity(), 38_146);
  let shape_eight_7 = measure_introspection_depth_7(&eight, &prepared_eight)
    .expect("7-level introspection query must pass on eight-type schema");
  assert_eq!(shape_eight_7.complexity(), 30_527);
  assert_eq!(shape_eight_7.introspection_complexity(), 30_527);

  // 3. Large schemas matching the perf lane's `execute_introspection` and `schema_valid` shapes.
  let n_intro = if cfg!(miri) { 2usize } else { 128 };
  let mut intro_sdl = String::from(
    "type Query { root: T0 }\nenum Mode { A B C }\ninput Filter { mode: Mode limit: Int = 10 }\n",
  );
  for i in 0..n_intro {
    let next = (i + 1) % n_intro;
    intro_sdl.push_str(&format!(
      "type T{i} {{ a: Int b(filter: Filter, first: Int = 1): [T{next}!] c: Mode! }}\n"
    ));
  }
  let large_intro = schema_from(&intro_sdl);
  let prepared_large_intro = PreparedCost::new(&large_intro, CostPolicy::new());
  let shape_large_intro = measure_standard_introspection(&large_intro, &prepared_large_intro)
    .expect("standard introspection query must pass on perf-lane introspection schema");
  assert_eq!(
    shape_large_intro.complexity(),
    shape_large_intro.introspection_complexity()
  );
  assert_eq!(
    shape_large_intro.introspection_complexity() * 2,
    prepared_large_intro.max_introspection_complexity().get()
  );
  assert!(
    shape_large_intro.introspection_complexity() > 10_000,
    "schema must exceed the ordinary 10_000 ceiling"
  );

  let n_valid = if cfg!(miri) { 2usize } else { 512 };
  let mut valid_sdl = String::from("type Query { root: T0 }\n");
  for i in 0..n_valid {
    let next = (i + 1) % n_valid;
    valid_sdl.push_str(&format!(
      "type T{i} {{ a: Int b: String c: Boolean d: [ID!]! e: T{next} f(arg: Int = {i}): Float }}\n"
    ));
  }
  let large_valid = schema_from(&valid_sdl);
  let prepared_large_valid = PreparedCost::new(&large_valid, CostPolicy::new());
  let shape_large_valid = measure_standard_introspection(&large_valid, &prepared_large_valid)
    .expect("standard introspection query must pass on perf-lane valid schema");
  assert_eq!(
    shape_large_valid.complexity(),
    shape_large_valid.introspection_complexity()
  );
  assert_eq!(
    shape_large_valid.introspection_complexity() * 2,
    prepared_large_valid.max_introspection_complexity().get()
  );
}

#[test]
fn repeated_introspection_aliases_add_up_under_single_introspection_ceiling() {
  let cases: &[(&str, u64)] = if cfg!(miri) {
    &[("type Query { a: String }", 11_059u64)]
  } else {
    &[
      ("type Query { a: String }", 11_059u64),
      (EIGHT_TYPE_SDL, 38_146u64),
    ]
  };
  for &(sdl, expected_single) in cases {
    let s = schema_from(sdl);
    let prepared = PreparedCost::new(&s, CostPolicy::new());
    let ceiling = expected_single * 2;
    assert_eq!(prepared.max_introspection_complexity().get(), ceiling);

    // 2x aliased standard query sits at the exact headroom boundary and passes.
    let twice = repeated_introspection_query(2, "");
    let shape_twice = measure_prepared(&s, &prepared, &twice, "{}")
      .expect("2x standard introspection query sits on the headroom boundary");
    assert_eq!(shape_twice.introspection_complexity(), ceiling);
    assert_eq!(shape_twice.complexity(), ceiling);

    // 2x plus one extra root `__type` field crosses the single introspection ceiling.
    let twice_plus_type =
      repeated_introspection_query(2, r#"extra: __type(name: "Query") { name }"#);
    assert_eq!(
      measure_prepared(&s, &prepared, &twice_plus_type, "{}"),
      Err(CostRefusal::IntrospectionComplexity {
        estimated: ceiling + 2,
        max: ceiling,
      })
    );

    // 3x aliased standard query is refused by the introspection ceiling.
    let thrice = repeated_introspection_query(3, "");
    let err = measure_prepared(&s, &prepared, &thrice, "{}")
      .expect_err("3x standard introspection query must be refused");
    assert!(err.is_introspection_complexity());
    assert_eq!(
      err,
      CostRefusal::IntrospectionComplexity {
        estimated: expected_single * 3,
        max: ceiling,
      }
    );
    assert_eq!(
      err.to_string(),
      format!(
        "estimated introspection complexity {} exceeds {ceiling}",
        expected_single * 3
      )
    );
  }
}

#[test]
fn ordinary_and_introspection_ceilings_are_enforced_independently() {
  use core::num::NonZeroU64;

  let s = schema();
  let prepared = PreparedCost::new(s, CostPolicy::new());
  let standard = measure_standard_introspection(s, &prepared)
    .expect("standard query passes on COST_SDL")
    .introspection_complexity();
  assert_eq!(standard, 25_248);
  assert_eq!(prepared.max_introspection_complexity().get(), standard * 2);

  // Ordinary at exact ceiling (10_000) beside full `__schema` passes.
  let both_ok = repeated_introspection_query(1, "items(first: 5000) { id }");
  let shape = measure_prepared(s, &prepared, &both_ok, "{}")
    .expect("ordinary 10_000 beside standard introspection must pass");
  assert_eq!(shape.introspection_complexity(), standard);
  assert_eq!(shape.complexity(), 10_000 + standard);

  // Costly ordinary field beside `__schema` is refused by the ordinary ceiling.
  let costly_ordinary = repeated_introspection_query(1, "items(first: 5001) { id }");
  let err_ordinary = measure_prepared(s, &prepared, &costly_ordinary, "{}")
    .expect_err("costly ordinary field beside __schema must be refused");
  assert!(err_ordinary.is_complexity());
  assert_eq!(
    err_ordinary,
    CostRefusal::Complexity {
      estimated: 10_002,
      max: 10_000,
    }
  );
  assert_eq!(
    err_ordinary.to_string(),
    "estimated complexity 10002 exceeds 10000"
  );

  // Cheap ordinary field beside 3x `__schema` is refused by the introspection ceiling.
  let excessive_intro = repeated_introspection_query(3, "version");
  let err_intro = measure_prepared(s, &prepared, &excessive_intro, "{}")
    .expect_err("excessive __schema beside cheap ordinary field must be refused");
  assert!(err_intro.is_introspection_complexity());
  assert_eq!(
    err_intro,
    CostRefusal::IntrospectionComplexity {
      estimated: standard * 3,
      max: standard * 2,
    }
  );
  assert_eq!(
    err_intro.to_string(),
    format!(
      "estimated introspection complexity {} exceeds {}",
      standard * 3,
      standard * 2
    )
  );

  // Root `__typename` counts toward ordinary complexity, not introspection.
  assert_eq!(
    measure_prepared(
      s,
      &prepared,
      "{ items(first: 5000) { id } __typename }",
      "{}"
    ),
    Err(CostRefusal::Complexity {
      estimated: 10_001,
      max: 10_000,
    })
  );

  // Root inline fragment and root named fragment spread route `__schema`/`__type` to
  // introspection and ordinary fields to ordinary complexity.
  let root_frags = r#"
    {
      ... on Query {
        __type(name: "Query") { name }
        version
      }
      ...RootMix
    }
    fragment RootMix on Query {
      __schema { queryType { name } }
      items(first: 5) { id }
    }
  "#;
  let mixed_shape = measure_prepared(s, &prepared, root_frags, "{}").unwrap();
  // Ordinary: version (1) + items(first: 5) { id } (10) = 11.
  // Introspection: __type { name } (2) + __schema { queryType { name } } (3) = 5.
  assert_eq!(mixed_shape.introspection_complexity(), 5);
  assert_eq!(mixed_shape.complexity(), 16);

  // Non-root `__schema` nested under an ordinary field on a recursive `Query` cannot bypass
  // `max_complexity`, even when shared with a root spread via one fragment.
  let rec_schema = schema_from("type Query { self(first: Int): [Query] version: String }");
  let rec_prepared = PreparedCost::new(&rec_schema, CostPolicy::new());
  let t = rec_prepared.introspection_sizes().types();
  let schema_types_cost = 1 + 2 * t; // 29

  assert_eq!(
    measure_prepared(
      &rec_schema,
      &rec_prepared,
      "{ self(first: 1000) { __schema { types { name } } } }",
      "{}"
    ),
    Err(CostRefusal::Complexity {
      estimated: 1_000 * (1 + schema_types_cost),
      max: 10_000,
    })
  );

  let shared_frag = "{ ...F self(first: 10) { ...F } } \
                     fragment F on Query { __schema { types { name } } version }";
  let shared_shape = measure_prepared(&rec_schema, &rec_prepared, shared_frag, "{}").unwrap();
  // Root spread: regular = 1, introspection = 29.
  // Nested spread under `self(first: 10)`: regular = 10 * (1 + 1 + 29) = 310, introspection = 0.
  assert_eq!(shared_shape.introspection_complexity(), schema_types_cost);
  assert_eq!(
    shared_shape.complexity(),
    1 + 10 * (2 + schema_types_cost) + schema_types_cost
  );

  // Tightening introspection ceiling refuses the root spread while leaving ordinary cost ok.
  let tight_intro = PreparedCost::new(
    &rec_schema,
    CostPolicy::new()
      .with_max_introspection_complexity(NonZeroU64::new(schema_types_cost - 1).unwrap()),
  );
  assert_eq!(
    measure_prepared(&rec_schema, &tight_intro, shared_frag, "{}"),
    Err(CostRefusal::IntrospectionComplexity {
      estimated: schema_types_cost,
      max: schema_types_cost - 1,
    })
  );

  // `with_introspection(false)` still refuses nested `__schema` under an ordinary field.
  assert_eq!(
    measure_on(
      &rec_schema,
      no_introspection(),
      "{ self(first: 1) { __schema { types { name } } } }",
      "{}"
    ),
    Err(CostRefusal::IntrospectionDisabled)
  );
}

#[test]
fn introspection_ceiling_override_getter_and_disabled_interaction() {
  use core::num::NonZeroU64;

  let minimal = schema_from("type Query { a: String }");

  let default_policy = CostPolicy::new();
  assert_eq!(default_policy.max_introspection_complexity(), None);

  // Lowering the override below the standard query refuses it.
  let low_cap = NonZeroU64::new(500).unwrap();
  let low_policy = CostPolicy::new().with_max_introspection_complexity(low_cap);
  assert_eq!(low_policy.max_introspection_complexity(), Some(low_cap));
  let low_prepared = PreparedCost::new(&minimal, low_policy);
  assert_eq!(low_prepared.max_introspection_complexity(), low_cap);
  assert_eq!(
    measure_standard_introspection(&minimal, &low_prepared),
    Err(CostRefusal::IntrospectionComplexity {
      estimated: 11_059,
      max: 500,
    })
  );
  // Smaller introspection query still passes under the lowered override.
  assert_eq!(
    measure_prepared(
      &minimal,
      &low_prepared,
      "{ __schema { types { name } } }",
      "{}"
    )
    .unwrap()
    .introspection_complexity(),
    23
  );

  // Raising the override admits 3x the standard query.
  let high_cap = NonZeroU64::new(11_059 * 3).unwrap();
  let high_prepared = PreparedCost::new(
    &minimal,
    CostPolicy::new().with_max_introspection_complexity(high_cap),
  );
  assert_eq!(high_prepared.max_introspection_complexity(), high_cap);
  let thrice = repeated_introspection_query(3, "");
  assert_eq!(
    measure_prepared(&minimal, &high_prepared, &thrice, "{}")
      .unwrap()
      .introspection_complexity(),
    11_059 * 3
  );

  // `with_introspection(false)` refuses introspection even with a high override.
  let disabled_with_override = CostPolicy::new()
    .with_introspection(false)
    .with_max_introspection_complexity(NonZeroU64::MAX);
  let disabled_prepared = PreparedCost::new(&minimal, disabled_with_override);
  assert_eq!(
    measure_standard_introspection(&minimal, &disabled_prepared),
    Err(CostRefusal::IntrospectionDisabled)
  );
}

#[test]
fn saturated_prices_are_refused_under_both_ceilings() {
  use core::num::NonZeroU64;

  let minimal = schema_from("type Query { a: String }");
  let max_prepared = PreparedCost::new(
    &minimal,
    CostPolicy::new()
      .with_max_complexity(NonZeroU64::MAX)
      .with_max_introspection_complexity(NonZeroU64::MAX),
  );

  // 1. Ordinary complexity saturation is refused even when `max_complexity == u64::MAX`.
  let (sat_levels, sat_fanout) = if cfg!(miri) {
    (39usize, 3usize)
  } else {
    (65, 2)
  };
  let mut ord_frags = String::new();
  for i in 0..sat_levels {
    let next = i + 1;
    let spreads = std::vec![format!("...O{next}"); sat_fanout].join(" ");
    ord_frags.push_str(&format!("fragment O{i} on Query {{ a {spreads} }}\n"));
  }
  if cfg!(miri) {
    ord_frags.push_str(&format!(
      "fragment O{sat_levels} on Query {{ a0: a a1: a a2: a a3: a a4: a a5: a a6: a a7: a }}\n"
    ));
  } else {
    ord_frags.push_str(&format!("fragment O{sat_levels} on Query {{ a }}\n"));
  }
  let ord_sat = format!("{{ ...O0 }}\n{ord_frags}");
  let ord_err = measure_prepared(&minimal, &max_prepared, &ord_sat, "{}")
    .expect_err("saturated ordinary complexity must be refused at u64::MAX ceiling");
  assert_eq!(
    ord_err,
    CostRefusal::Complexity {
      estimated: u64::MAX,
      max: u64::MAX,
    }
  );
  assert!(
    ord_err
      .to_string()
      .contains("estimated complexity saturated"),
    "unexpected display: {ord_err}"
  );

  // 2. Introspection complexity saturation is refused even when ceiling is `u64::MAX`.
  let mut intro_frags = String::new();
  for i in 0..sat_levels {
    let next = i + 1;
    let spreads = std::vec![format!("...S{next}"); sat_fanout].join(" ");
    intro_frags.push_str(&format!(
      "fragment S{i} on __Schema {{ queryType {{ name }} {spreads} }}\n"
    ));
  }
  if cfg!(miri) {
    intro_frags.push_str(&format!(
      "fragment S{sat_levels} on __Schema {{ q0: queryType {{ name }} q1: queryType {{ name }} \
       q2: queryType {{ name }} q3: queryType {{ name }} q4: queryType {{ name }} \
       q5: queryType {{ name }} q6: queryType {{ name }} q7: queryType {{ name }} }}\n"
    ));
  } else {
    intro_frags.push_str(&format!(
      "fragment S{sat_levels} on __Schema {{ queryType {{ name }} }}\n"
    ));
  }
  let intro_sat = format!("{{ __schema {{ ...S0 }} }}\n{intro_frags}");
  let intro_err = measure_prepared(&minimal, &max_prepared, &intro_sat, "{}")
    .expect_err("saturated introspection complexity must be refused at u64::MAX ceiling");
  assert_eq!(
    intro_err,
    CostRefusal::IntrospectionComplexity {
      estimated: u64::MAX,
      max: u64::MAX,
    }
  );
  assert!(
    intro_err
      .to_string()
      .contains("estimated introspection complexity saturated"),
    "unexpected display: {intro_err}"
  );

  // 3. Per-schema default computation saturates without wrapping or panicking on extreme counts,
  //    and clamps zero counts to 1.
  let huge = IntrospectionSizes {
    types: u64::MAX,
    directives: u64::MAX,
    locations: u64::MAX,
    fields: u64::MAX,
    args: u64::MAX,
    input_fields: u64::MAX,
    enum_values: u64::MAX,
    interfaces: u64::MAX,
    possible_types: u64::MAX,
  };
  assert_eq!(super::standard_introspection_complexity(&huge), u64::MAX);
  assert_eq!(super::default_introspection_ceiling(&huge), NonZeroU64::MAX);

  let zeros = IntrospectionSizes {
    types: 0,
    directives: 0,
    locations: 0,
    fields: 0,
    args: 0,
    input_fields: 0,
    enum_values: 0,
    interfaces: 0,
    possible_types: 0,
  };
  assert_eq!(super::standard_introspection_complexity(&zeros), 232);
  assert_eq!(
    super::default_introspection_ceiling(&zeros),
    NonZeroU64::new(464).unwrap()
  );
}

/// Cost classification reads each field's spelling once and uses that single spelling for both
/// introspection classification and schema lookup, even with a custom `AsRef<[u8]>` source that
/// shifts across reads.
#[test]
fn cost_reads_field_spelling_once_for_introspection_and_lookup() {
  use core::{cell::Cell, num::NonZeroU64};

  use morandi_parser::graphql::ast::{
    Described, ExecutableDefinition, Field, Leaf as AstLeaf, Name, OperationDefinition, Selection,
    SelectionSet,
  };
  use tokora::SimpleSpan;

  use crate::coerce::Coerced;

  struct ShiftingRootName {
    reads: Cell<usize>,
  }

  impl ShiftingRootName {
    const fn new() -> Self {
      Self {
        reads: Cell::new(0),
      }
    }
  }

  impl AsRef<[u8]> for ShiftingRootName {
    fn as_ref(&self) -> &[u8] {
      let n = self.reads.get();
      self.reads.set(n + 1);
      if n == 1 { b"mySchema" } else { b"__schema" }
    }
  }

  enum Source {
    Static(&'static [u8]),
    Shifting(ShiftingRootName),
  }

  impl AsRef<[u8]> for Source {
    fn as_ref(&self) -> &[u8] {
      match self {
        Self::Static(bytes) => bytes,
        Self::Shifting(shifting) => shifting.as_ref(),
      }
    }
  }

  impl AstLeaf for Source {}

  let span = SimpleSpan::new(0, 0);
  let static_name = |bytes: &'static [u8]| Name::new(span, Source::Static(bytes));

  let name_field = Field::new(span, None, static_name(b"name"), None, None, None);
  let types_field = Field::new(
    span,
    None,
    static_name(b"types"),
    None,
    None,
    Some(SelectionSet::new(
      span,
      std::vec![Selection::Field(name_field)].into(),
    )),
  );
  let root_field = Field::new(
    span,
    None,
    Name::new(span, Source::Shifting(ShiftingRootName::new())),
    None,
    None,
    Some(SelectionSet::new(
      span,
      std::vec![Selection::Field(types_field)].into(),
    )),
  );
  let document = ExecutableDocument::new(
    span,
    std::vec![Described::new(
      span,
      None,
      ExecutableDefinition::Operation(OperationDefinition::Shorthand(SelectionSet::new(
        span,
        std::vec![Selection::Field(root_field)].into(),
      ))),
    )],
  );

  let s = schema_from(
    "type Query { mySchema: [Info] }\n\
     type Info { types: Item }\n\
     type Item { name: String }\n",
  );
  let policy = CostPolicy::new()
    .with_max_complexity(NonZeroU64::new(3).unwrap())
    .with_max_introspection_complexity(NonZeroU64::new(3).unwrap());
  let prepared = PreparedCost::new(&s, policy);
  let op = get_operation(&document, None).expect("document has one operation");
  let vars: Coerced<()> = Coerced::new();

  let expected_intro_cost = 1u64 + 2u64 * IntrospectionSizes::of(&s).types();
  let refusal = measure(&s, &prepared, &document, op, &vars)
    .expect_err("root `__schema` read once exceeds introspection ceiling 3");
  assert_eq!(
    refusal,
    CostRefusal::IntrospectionComplexity {
      estimated: expected_intro_cost,
      max: 3,
    }
  );
}

#[test]
fn introspection_sizes_omits_unreferenced_built_in_scalars() {
  // Only `Query`, 8 meta types, `String`, and `Boolean` (11 total): `Int`, `Float`, `ID` omitted.
  let minimal = schema_from("type Query { greeting: String }");
  assert_eq!(IntrospectionSizes::of(&minimal).types(), 11);

  // Referencing `Int` in a field adds `Int` (12 total), leaving `Float` and `ID` omitted.
  let with_int = schema_from("type Query { greeting: String n: Int }");
  assert_eq!(IntrospectionSizes::of(&with_int).types(), 12);

  // Referencing `Float` in a directive argument adds `Float` (12 total).
  let with_dir_float =
    schema_from("type Query { greeting: String } directive @tag(weight: Float) on FIELD");
  assert_eq!(IntrospectionSizes::of(&with_dir_float).types(), 12);

  // Explicitly declaring a built-in scalar (`scalar Float` / `scalar ID`) without referencing it
  // still omits it from introspection per draft §3.5 (11 total); an unreferenced custom scalar
  // remains visible (12 total).
  let with_explicit_float = schema_from("type Query { greeting: String } scalar Float");
  assert_eq!(IntrospectionSizes::of(&with_explicit_float).types(), 11);
  let with_explicit_id = schema_from("type Query { greeting: String } scalar ID");
  assert_eq!(IntrospectionSizes::of(&with_explicit_id).types(), 11);
  let with_custom_scalar = schema_from("type Query { greeting: String } scalar Date");
  assert_eq!(IntrospectionSizes::of(&with_custom_scalar).types(), 12);
}

#[test]
fn saturated_aggregate_complexity_is_refused() {
  use core::num::{NonZeroU32, NonZeroU64};

  let s = schema_from("type Query { items(first: Int): [Query] }");
  let cap = NonZeroU64::new(u64::MAX - 1).unwrap();
  let policy = CostPolicy::new()
    .with_max_depth(NonZeroU32::new(64).unwrap())
    .with_max_complexity(cap)
    .with_max_introspection_complexity(cap);
  let prepared = PreparedCost::new(&s, policy);

  // Construct an ordinary branch with subtotal just over `u64::MAX / 2` (and strictly `< u64::MAX`)
  // and a root introspection branch with subtotal also just over `u64::MAX / 2` (and `< u64::MAX`).
  //
  // Ordinary: 9 aliases of `items(first: 1000) { items(first: 1000) { ... 6 levels } }`:
  // 1000^6 = 10^18; 10 aliases of 10^18 + inner = ~1.001e19 (> 9.22e18 = u64::MAX / 2, < 1.84e19).
  let ordinary_field = if cfg!(miri) {
    "items(first: 2147483647) { items(first: 2147483647) { a: __typename b: __typename } }"
  } else {
    "items(first: 1000) { items(first: 1000) { items(first: 1000) { \
     items(first: 1000) { items(first: 1000) { items(first: 1000) { __typename } } } } } }"
  };
  let ordinary_branch = std::format!("{{ {ordinary_field} }}");
  let regular_only = measure_prepared(&s, &prepared, &ordinary_branch, "{}")
    .expect("single branch fits under u64::MAX - 1")
    .complexity();
  assert!(regular_only > 1_000_000_000_000_000_000);
  let ordinary_reps = (u64::MAX / 2 / regular_only) + 1;
  assert!(regular_only.checked_mul(ordinary_reps).is_some());
  assert!(regular_only * ordinary_reps > u64::MAX / 2);
  assert!(regular_only * ordinary_reps < u64::MAX);

  // Introspection: build a shallow fragment-doubling DAG on `__Type` (`depth = 3`) whose
  // `__schema { types { ...I{k} } }` cost lands strictly between `u64::MAX / 2` and `u64::MAX`.
  // `cost::measure` adds fragment spreads linearly in the DAG (`I{k}` spreads `I{k-1}` twice ->
  // cost doubles per level -> ~60 shallow fragments reach ~10^18 at depth 3).
  let mut intro_frags = if cfg!(miri) {
    std::string::String::from(
      "fragment I0 on __Type { a0: name a1: name a2: name a3: name a4: name a5: name a6: name a7: name \
       a8: name a9: name a10: name a11: name a12: name a13: name a14: name a15: name } ",
    )
  } else {
    std::string::String::from("fragment I0 on __Type { name } ")
  };
  let mut chosen_level = 0usize;
  let mut intro_cost = 0u64;
  if cfg!(miri) {
    // 35 levels of 3-way fanout over 16 leaves (`12 * 16 * 3^35 ~= 9.6e18`) land strictly in
    // `(u64::MAX / 2, u64::MAX)` with 105 spreads and a single probe.
    for k in 1..=36usize {
      let prev = k - 1;
      intro_frags.push_str(&std::format!(
        "fragment I{k} on __Type {{ ...I{prev} ...I{prev} ...I{prev} }} "
      ));
    }
    for k in [35usize, 36, 34] {
      let probe = std::format!("{{ __schema {{ types {{ ...I{k} }} }} }} {intro_frags}");
      let Ok(shape) = measure_prepared(&s, &prepared, &probe, "{}") else {
        continue;
      };
      let cost = shape.introspection_complexity();
      if cost > u64::MAX / 2 && cost < u64::MAX {
        chosen_level = k;
        intro_cost = cost;
        break;
      }
    }
  } else {
    for k in 1..=62 {
      intro_frags.push_str(&std::format!(
        "fragment I{k} on __Type {{ ...I{prev} ...I{prev} }} ",
        prev = k - 1
      ));
      let probe = std::format!("{{ __schema {{ types {{ ...I{k} }} }} }} {intro_frags}");
      let cost = measure_prepared(&s, &prepared, &probe, "{}")
        .expect("probe fits under u64::MAX - 1")
        .introspection_complexity();
      if cost > u64::MAX / 2 && cost < u64::MAX {
        chosen_level = k;
        intro_cost = cost;
        break;
      }
    }
  }
  assert!(
    intro_cost > u64::MAX / 2 && intro_cost < u64::MAX,
    "expected introspection subtotal between u64::MAX/2 and u64::MAX, got {intro_cost}"
  );

  let mut combined = std::string::String::from("{ ");
  for i in 0..ordinary_reps {
    combined.push_str(&std::format!("r{i}: {ordinary_field} "));
  }
  combined.push_str(&std::format!(
    "__schema {{ types {{ ...I{chosen_level} }} }} }} {intro_frags}"
  ));

  let err = measure_prepared(&s, &prepared, &combined, "{}")
    .expect_err("saturated aggregate regular + introspection complexity must be refused");
  assert_eq!(
    err,
    CostRefusal::Complexity {
      estimated: u64::MAX,
      max: cap.get(),
    }
  );
}
