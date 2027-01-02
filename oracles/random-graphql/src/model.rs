//! Structured program representation: schema, executable document, variables, resolver world,
//! and normalized verdicts from both `morandi` and `graphql-js` v17.2.0.

use std::{collections::BTreeMap, fmt};

use serde::Serialize;

use crate::ordered_json::OrderedJson;

/// Which GraphQL operation kind a generated program executes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpKind {
  Query,
  Mutation,
  Subscription,
}

impl OpKind {
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Query => "query",
      Self::Mutation => "mutation",
      Self::Subscription => "subscription",
    }
  }
}

/// Base (named) type in a generated GraphQL schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NamedType {
  Int,
  Float,
  String,
  Boolean,
  Id,
  Enum(String),
  InputObject(String),
  Object(String),
  Interface(String),
  Union(String),
}

impl NamedType {
  pub fn name(&self) -> &str {
    match self {
      Self::Int => "Int",
      Self::Float => "Float",
      Self::String => "String",
      Self::Boolean => "Boolean",
      Self::Id => "ID",
      Self::Enum(n)
      | Self::InputObject(n)
      | Self::Object(n)
      | Self::Interface(n)
      | Self::Union(n) => n,
    }
  }

  pub fn is_leaf(&self) -> bool {
    matches!(
      self,
      Self::Int | Self::Float | Self::String | Self::Boolean | Self::Id | Self::Enum(_)
    )
  }

  pub fn is_input(&self) -> bool {
    matches!(
      self,
      Self::Int
        | Self::Float
        | Self::String
        | Self::Boolean
        | Self::Id
        | Self::Enum(_)
        | Self::InputObject(_)
    )
  }

  pub fn is_composite(&self) -> bool {
    matches!(self, Self::Object(_) | Self::Interface(_) | Self::Union(_))
  }
}

/// Wrapping type expression (`T`, `T!`, `[T]`, `[T!]!`, etc.).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeRef {
  Named(NamedType),
  NonNull(Box<TypeRef>),
  List(Box<TypeRef>),
}

impl TypeRef {
  pub fn named(t: NamedType) -> Self {
    Self::Named(t)
  }

  pub fn non_null(inner: Self) -> Self {
    match inner {
      Self::NonNull(_) => inner,
      other => Self::NonNull(Box::new(other)),
    }
  }

  pub fn list(inner: Self) -> Self {
    Self::List(Box::new(inner))
  }

  pub fn is_non_null(&self) -> bool {
    matches!(self, Self::NonNull(_))
  }

  pub fn inner_named(&self) -> &NamedType {
    match self {
      Self::Named(n) => n,
      Self::NonNull(i) | Self::List(i) => i.inner_named(),
    }
  }

  pub fn to_sdl(&self) -> String {
    match self {
      Self::Named(n) => n.name().to_owned(),
      Self::NonNull(i) => format!("{}!", i.to_sdl()),
      Self::List(i) => format!("[{}]", i.to_sdl()),
    }
  }
}

/// An enum type definition in the generated schema.
#[derive(Clone, Debug)]
pub struct EnumDef {
  pub name: String,
  pub values: Vec<String>,
  pub deprecated_values: Vec<(String, String)>,
}

/// A field on an input object or an argument on a field/directive.
#[derive(Clone, Debug)]
pub struct InputFieldDef {
  pub name: String,
  pub ty: TypeRef,
  pub default_sdl: Option<String>,
  pub deprecated: Option<String>,
}

/// An input object definition (ordinary or `@oneOf`).
#[derive(Clone, Debug)]
pub struct InputObjectDef {
  pub name: String,
  pub one_of: bool,
  pub fields: Vec<InputFieldDef>,
}

/// A field on an object or interface type.
#[derive(Clone, Debug)]
pub struct FieldDef {
  pub name: String,
  pub args: Vec<InputFieldDef>,
  pub ty: TypeRef,
  pub deprecated: Option<String>,
}

/// An interface type definition (may implement parent interfaces).
#[derive(Clone, Debug)]
pub struct InterfaceDef {
  pub name: String,
  pub implements: Vec<String>,
  pub fields: Vec<FieldDef>,
}

/// An object type definition.
#[derive(Clone, Debug)]
pub struct ObjectDef {
  pub name: String,
  pub implements: Vec<String>,
  pub fields: Vec<FieldDef>,
}

/// A union type definition.
#[derive(Clone, Debug)]
pub struct UnionDef {
  pub name: String,
  pub members: Vec<String>,
}

/// A custom directive definition.
#[derive(Clone, Debug)]
pub struct DirectiveDef {
  pub name: String,
  pub repeatable: bool,
  pub args: Vec<InputFieldDef>,
  pub locations: Vec<String>,
}

/// A complete generated GraphQL schema specification.
#[derive(Clone, Debug)]
pub struct SchemaSpec {
  pub enums: Vec<EnumDef>,
  pub input_objects: Vec<InputObjectDef>,
  pub interfaces: Vec<InterfaceDef>,
  pub objects: Vec<ObjectDef>,
  pub unions: Vec<UnionDef>,
  pub directives: Vec<DirectiveDef>,
  pub query_fields: Vec<FieldDef>,
  pub mutation_fields: Option<Vec<FieldDef>>,
  pub subscription_fields: Option<Vec<FieldDef>>,
}

impl SchemaSpec {
  /// Prints the schema as valid GraphQL SDL.
  pub fn to_sdl(&self) -> String {
    let mut out = String::new();
    for dir in &self.directives {
      out.push_str("directive @");
      out.push_str(&dir.name);
      write_args_sdl(&mut out, &dir.args);
      if dir.repeatable {
        out.push_str(" repeatable");
      }
      out.push_str(" on ");
      out.push_str(&dir.locations.join(" | "));
      out.push('\n');
    }
    for e in &self.enums {
      out.push_str("enum ");
      out.push_str(&e.name);
      out.push_str(" { ");
      for (i, v) in e.values.iter().enumerate() {
        if i > 0 {
          out.push(' ');
        }
        out.push_str(v);
        if let Some((_, reason)) = e.deprecated_values.iter().find(|(n, _)| n == v) {
          out.push_str(" @deprecated(reason: ");
          out.push_str(&serde_json::to_string(reason).expect("reason escapes"));
          out.push(')');
        }
      }
      out.push_str(" }\n");
    }
    for inp in &self.input_objects {
      out.push_str("input ");
      out.push_str(&inp.name);
      if inp.one_of {
        out.push_str(" @oneOf");
      }
      out.push_str(" {\n");
      for f in &inp.fields {
        out.push_str("  ");
        out.push_str(&f.name);
        out.push_str(": ");
        out.push_str(&f.ty.to_sdl());
        if let Some(def) = &f.default_sdl {
          out.push_str(" = ");
          out.push_str(def);
        }
        if let Some(reason) = &f.deprecated {
          out.push_str(" @deprecated(reason: ");
          out.push_str(&serde_json::to_string(reason).expect("reason escapes"));
          out.push(')');
        }
        out.push('\n');
      }
      out.push_str("}\n");
    }
    for iface in &self.interfaces {
      out.push_str("interface ");
      out.push_str(&iface.name);
      if !iface.implements.is_empty() {
        out.push_str(" implements ");
        out.push_str(&iface.implements.join(" & "));
      }
      out.push_str(" {\n");
      for f in &iface.fields {
        write_field_sdl(&mut out, f);
      }
      out.push_str("}\n");
    }
    for obj in &self.objects {
      out.push_str("type ");
      out.push_str(&obj.name);
      if !obj.implements.is_empty() {
        out.push_str(" implements ");
        out.push_str(&obj.implements.join(" & "));
      }
      out.push_str(" {\n");
      for f in &obj.fields {
        write_field_sdl(&mut out, f);
      }
      out.push_str("}\n");
    }
    for u in &self.unions {
      out.push_str("union ");
      out.push_str(&u.name);
      out.push_str(" = ");
      out.push_str(&u.members.join(" | "));
      out.push('\n');
    }
    out.push_str("type Query {\n");
    for f in &self.query_fields {
      write_field_sdl(&mut out, f);
    }
    out.push_str("}\n");
    if let Some(fields) = &self.mutation_fields {
      out.push_str("type Mutation {\n");
      for f in fields {
        write_field_sdl(&mut out, f);
      }
      out.push_str("}\n");
    }
    if let Some(fields) = &self.subscription_fields {
      out.push_str("type Subscription {\n");
      for f in fields {
        write_field_sdl(&mut out, f);
      }
      out.push_str("}\n");
    }
    out
  }

  pub fn object(&self, name: &str) -> Option<&ObjectDef> {
    self.objects.iter().find(|o| o.name == name)
  }

  pub fn interface(&self, name: &str) -> Option<&InterfaceDef> {
    self.interfaces.iter().find(|i| i.name == name)
  }

  pub fn union_def(&self, name: &str) -> Option<&UnionDef> {
    self.unions.iter().find(|u| u.name == name)
  }

  pub fn enum_def(&self, name: &str) -> Option<&EnumDef> {
    self.enums.iter().find(|e| e.name == name)
  }

  pub fn input_object(&self, name: &str) -> Option<&InputObjectDef> {
    self.input_objects.iter().find(|i| i.name == name)
  }

  pub fn possible_objects(&self, ty: &NamedType) -> Vec<&ObjectDef> {
    match ty {
      NamedType::Object(n) => self.object(n).into_iter().collect(),
      NamedType::Interface(n) => self
        .objects
        .iter()
        .filter(|o| o.implements.iter().any(|i| i == n))
        .collect(),
      NamedType::Union(n) => self
        .union_def(n)
        .map(|u| {
          u.members
            .iter()
            .filter_map(|m| self.object(m))
            .collect::<Vec<_>>()
        })
        .unwrap_or_default(),
      _ => Vec::new(),
    }
  }
}

fn write_args_sdl(out: &mut String, args: &[InputFieldDef]) {
  if args.is_empty() {
    return;
  }
  out.push('(');
  for (i, a) in args.iter().enumerate() {
    if i > 0 {
      out.push_str(", ");
    }
    out.push_str(&a.name);
    out.push_str(": ");
    out.push_str(&a.ty.to_sdl());
    if let Some(def) = &a.default_sdl {
      out.push_str(" = ");
      out.push_str(def);
    }
    if let Some(reason) = &a.deprecated {
      out.push_str(" @deprecated(reason: ");
      out.push_str(&serde_json::to_string(reason).expect("reason escapes"));
      out.push(')');
    }
  }
  out.push(')');
}

fn write_field_sdl(out: &mut String, field: &FieldDef) {
  out.push_str("  ");
  out.push_str(&field.name);
  write_args_sdl(out, &field.args);
  out.push_str(": ");
  out.push_str(&field.ty.to_sdl());
  if let Some(reason) = &field.deprecated {
    out.push_str(" @deprecated(reason: ");
    out.push_str(&serde_json::to_string(reason).expect("reason escapes"));
    out.push(')');
  }
  out.push('\n');
}

/// Declarative runtime value in [`ResolverWorld`], executed identically in Rust and Node.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldVal {
  Null,
  Bool(bool),
  Int(i32),
  Float(f64),
  Str(String),
  Enum(String),
  List(Vec<WorldVal>),
  ObjRef(usize),
}

impl WorldVal {
  /// Serializes to the JSON wire encoding read by `oracle.mjs`.
  pub fn to_wire_json(&self) -> serde_json::Value {
    match self {
      Self::Null => serde_json::Value::Null,
      Self::Bool(b) => serde_json::Value::Bool(*b),
      Self::Int(n) => serde_json::Value::from(*n),
      Self::Float(f) => {
        if f.is_nan() {
          serde_json::json!({ "$kind": "nan" })
        } else if f.is_infinite() {
          if f.is_sign_positive() {
            serde_json::json!({ "$kind": "inf" })
          } else {
            serde_json::json!({ "$kind": "neg_inf" })
          }
        } else {
          serde_json::Value::from(*f)
        }
      }
      Self::Str(s) | Self::Enum(s) => serde_json::Value::String(s.clone()),
      Self::List(items) => serde_json::Value::Array(items.iter().map(Self::to_wire_json).collect()),
      Self::ObjRef(idx) => serde_json::json!({ "$kind": "obj", "idx": idx }),
    }
  }
}

/// Declarative resolver behavior for one field on one object instance or root type.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldPlan {
  Value(WorldVal),
  EchoArgs { prefix: String },
  MutationStep { base: i32 },
  MutationEcho { prefix: String },
  Error(String),
  MutationError { message: String },
}

impl FieldPlan {
  pub fn to_wire_json(&self) -> serde_json::Value {
    match self {
      Self::Value(val) => serde_json::json!({ "kind": "value", "val": val.to_wire_json() }),
      Self::EchoArgs { prefix } => serde_json::json!({ "kind": "echo", "prefix": prefix }),
      Self::MutationStep { base } => serde_json::json!({ "kind": "mut_step", "base": base }),
      Self::MutationEcho { prefix } => serde_json::json!({ "kind": "mut_echo", "prefix": prefix }),
      Self::Error(message) => serde_json::json!({ "kind": "error", "message": message }),
      Self::MutationError { message } => {
        serde_json::json!({ "kind": "mut_error", "message": message })
      }
    }
  }
}

/// A concrete runtime object instance referenced by `WorldVal::ObjRef`.
#[derive(Clone, Debug)]
pub struct ObjInstance {
  pub type_name: String,
  pub fields: BTreeMap<String, FieldPlan>,
}

/// Declarative resolver world shared identically by `morandi` and `graphql-js`.
#[derive(Clone, Debug, Default)]
pub struct ResolverWorld {
  pub query: BTreeMap<String, FieldPlan>,
  pub mutation: BTreeMap<String, FieldPlan>,
  pub objects: Vec<ObjInstance>,
}

impl ResolverWorld {
  pub fn to_wire_json(&self) -> serde_json::Value {
    let query: serde_json::Map<String, serde_json::Value> = self
      .query
      .iter()
      .map(|(k, v)| (k.clone(), v.to_wire_json()))
      .collect();
    let mutation: serde_json::Map<String, serde_json::Value> = self
      .mutation
      .iter()
      .map(|(k, v)| (k.clone(), v.to_wire_json()))
      .collect();
    let objects: Vec<serde_json::Value> = self
      .objects
      .iter()
      .map(|o| {
        let fields: serde_json::Map<String, serde_json::Value> = o
          .fields
          .iter()
          .map(|(k, v)| (k.clone(), v.to_wire_json()))
          .collect();
        serde_json::json!({ "typeName": o.type_name, "fields": fields })
      })
      .collect();
    serde_json::json!({
      "query": query,
      "mutation": mutation,
      "objects": objects,
    })
  }
}

/// Category of single fault injected into a generated program (when invalid or runtime-failing).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FaultKind {
  OperationTypeExistence,
  OperationNameUniqueness,
  LoneAnonymousOperation,
  SingleRootField,
  FieldSelections,
  FieldSelectionMerging,
  LeafFieldSelections,
  ArgumentNames,
  ArgumentUniqueness,
  RequiredArguments,
  FragmentNameUniqueness,
  FragmentSpreadTypeExistence,
  FragmentsOnCompositeTypes,
  FragmentsMustBeUsed,
  FragmentSpreadTargetDefined,
  FragmentSpreadsMustNotFormCycles,
  FragmentSpreadIsPossible,
  ValuesOfCorrectType,
  InputObjectFieldNames,
  InputObjectFieldUniqueness,
  InputObjectRequiredFields,
  DirectivesAreDefined,
  DirectivesAreInValidLocations,
  DirectivesAreUniquePerLocation,
  VariableUniqueness,
  VariablesAreInputTypes,
  AllVariableUsesDefined,
  AllVariablesUsed,
  AllVariableUsagesAreAllowed,
  VariableCoercion,
  OperationSelection,
}

impl FaultKind {
  pub const ALL: &'static [Self] = &[
    Self::OperationTypeExistence,
    Self::OperationNameUniqueness,
    Self::LoneAnonymousOperation,
    Self::SingleRootField,
    Self::FieldSelections,
    Self::FieldSelectionMerging,
    Self::LeafFieldSelections,
    Self::ArgumentNames,
    Self::ArgumentUniqueness,
    Self::RequiredArguments,
    Self::FragmentNameUniqueness,
    Self::FragmentSpreadTypeExistence,
    Self::FragmentsOnCompositeTypes,
    Self::FragmentsMustBeUsed,
    Self::FragmentSpreadTargetDefined,
    Self::FragmentSpreadsMustNotFormCycles,
    Self::FragmentSpreadIsPossible,
    Self::ValuesOfCorrectType,
    Self::InputObjectFieldNames,
    Self::InputObjectFieldUniqueness,
    Self::InputObjectRequiredFields,
    Self::DirectivesAreDefined,
    Self::DirectivesAreInValidLocations,
    Self::DirectivesAreUniquePerLocation,
    Self::VariableUniqueness,
    Self::VariablesAreInputTypes,
    Self::AllVariableUsesDefined,
    Self::AllVariablesUsed,
    Self::AllVariableUsagesAreAllowed,
    Self::VariableCoercion,
    Self::OperationSelection,
  ];
}

/// One complete differential test case generated from a single `u64` seed.
#[derive(Clone, Debug)]
pub struct Program {
  pub seed: u64,
  pub schema_sdl: String,
  pub document: String,
  pub operation_kind: OpKind,
  pub operation_name: Option<String>,
  /// Variables JSON object text (e.g. `"{}"` or `"{\"x\":1}"`).
  pub variables_json: String,
  pub world: ResolverWorld,
  /// When true (subscriptions), compare parsing + §5 validation without executing a stream.
  pub validate_only: bool,
  /// When true, `morandi` exercises the `Values::reads` fast-path on pure value fields.
  pub use_fast_read: bool,
  pub intended_fault: Option<FaultKind>,
}

/// Request envelope sent as one NDJSON line to `oracle.mjs`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OracleRequest<'a> {
  pub schema: &'a str,
  pub document: &'a str,
  pub operation_kind: &'a str,
  pub operation_name: Option<&'a str>,
  pub variables: serde_json::Value,
  pub world: serde_json::Value,
  pub validate_only: bool,
}

/// One segment of a GraphQL error `path` (§7.1.6).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PathSeg {
  Field(String),
  Index(i64),
}

impl fmt::Display for PathSeg {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Field(s) => f.write_str(s),
      Self::Index(i) => write!(f, "{i}"),
    }
  }
}

/// Normalized GraphQL execution error entry (`path` + diagnostic message).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorEntry {
  pub path: Option<Vec<PathSeg>>,
  pub message: String,
}

/// Normalized outcome of running a [`Program`] through either `morandi` or `graphql-js`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineOutcome {
  SchemaError(Vec<String>),
  SyntaxError(Vec<String>),
  ValidationError {
    /// Sorted unique GraphQL §5 rule section identifiers (e.g. `"5.3.1"`).
    rules: Vec<String>,
    /// Raw engine-native rule identifiers / messages for debugging.
    details: Vec<String>,
  },
  /// Returned when `validate_only == true` and the document is valid.
  Valid,
  Execution {
    /// Whether the response map contained a `data` entry (`false` for request errors such as
    /// variable coercion or `GetOperation` refusal; `true` for execution results, including
    /// `data: null` on non-null root propagation).
    has_data: bool,
    /// Order-preserving `data` value (or `OrderedJson::Null` when `data: null` or `!has_data`).
    data: OrderedJson,
    /// Execution or request errors in engine-emitted order.
    errors: Vec<ErrorEntry>,
  },
}
