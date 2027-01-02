//! Executes a [`Program`] end-to-end through `morandi` (`morandi-parser`, `morandi-compiler`,
//! and `morandi-proto`) and normalizes its verdict into [`EngineOutcome`].

use std::collections::{BTreeMap, BTreeSet};

use morandi_compiler::graphql::{Budget, Collect, Rule, Schema, Scratch, validate_executable};
use morandi_parser::graphql::{
  ast::OperationDefinition,
  syntactic::{self, executable_document, type_system_document},
};
use morandi_proto::{
  ArgumentSource, Executor, Leaf, Values,
  coerce::{Build, Coerced, Input, Literal, Refusal, coerce_literal, coerce_variable_values},
  get_operation,
  json::{self, DEFAULT_MAX_DEPTH, Json, write_response_with},
};

use crate::{
  model::{EngineOutcome, ErrorEntry, FieldPlan, PathSeg, Program, ResolverWorld, WorldVal},
  ordered_json::OrderedJson,
};

/// Dynamic value representation shared between `coerce::Build` (variables and arguments) and
/// `Values` (runtime resolver results).
#[derive(Clone, Debug, PartialEq)]
enum DynVal {
  Null,
  Bool(bool),
  Int(i32),
  Float(f64),
  Str(String),
  Enum(String),
  List(Vec<DynVal>),
  InputObject(Vec<(String, DynVal)>),
  RootQuery,
  RootMutation,
  ObjRef { idx: usize, type_name: String },
}

struct DynBuild;

impl Build for DynBuild {
  type Value = DynVal;

  fn null(&mut self) -> Self::Value {
    DynVal::Null
  }

  fn int(&mut self, v: i32) -> Self::Value {
    DynVal::Int(v)
  }

  fn float(&mut self, v: f64) -> Self::Value {
    DynVal::Float(v)
  }

  fn string(&mut self, v: &str) -> Self::Value {
    DynVal::Str(v.to_owned())
  }

  fn boolean(&mut self, v: bool) -> Self::Value {
    DynVal::Bool(v)
  }

  fn enum_value(&mut self, name: &str) -> Self::Value {
    DynVal::Enum(name.to_owned())
  }

  fn list(&mut self, items: Vec<Self::Value>) -> Self::Value {
    DynVal::List(items)
  }

  fn object(&mut self, fields: Vec<(&str, Self::Value)>) -> Self::Value {
    DynVal::InputObject(fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
  }

  fn custom_scalar(&mut self, name: &str, _input: &impl Input) -> Result<Self::Value, Refusal> {
    Err(Refusal::new(format!("unsupported custom scalar {name}")))
  }

  fn custom_scalar_literal(
    &mut self,
    name: &str,
    _literal: &impl Literal,
  ) -> Result<Self::Value, Refusal> {
    Err(Refusal::new(format!("unsupported custom scalar {name}")))
  }
}

fn materialize_world_val(val: &WorldVal, world: &ResolverWorld) -> DynVal {
  match val {
    WorldVal::Null => DynVal::Null,
    WorldVal::Bool(b) => DynVal::Bool(*b),
    WorldVal::Int(n) => DynVal::Int(*n),
    WorldVal::Float(f) => DynVal::Float(*f),
    WorldVal::Str(s) => DynVal::Str(s.clone()),
    WorldVal::Enum(e) => DynVal::Enum(e.clone()),
    WorldVal::List(items) => DynVal::List(
      items
        .iter()
        .map(|i| materialize_world_val(i, world))
        .collect(),
    ),
    WorldVal::ObjRef(idx) => {
      let type_name = world
        .objects
        .get(*idx)
        .map(|o| o.type_name.clone())
        .unwrap_or_default();
      DynVal::ObjRef {
        idx: *idx,
        type_name,
      }
    }
  }
}

fn format_canonical_number(f: f64) -> String {
  if f == 0.0 {
    return "0".to_owned();
  }
  if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
    return format!("{}", f as i64);
  }
  format!("{f}")
}

fn format_canonical_val(val: &DynVal) -> String {
  match val {
    DynVal::Null => "null".to_owned(),
    DynVal::Bool(b) => if *b { "true" } else { "false" }.to_owned(),
    DynVal::Int(n) => n.to_string(),
    DynVal::Float(f) => format_canonical_number(*f),
    DynVal::Str(s) | DynVal::Enum(s) => serde_json::to_string(s).expect("string JSON escapes"),
    DynVal::List(items) => {
      let parts: Vec<String> = items.iter().map(format_canonical_val).collect();
      format!("[{}]", parts.join(","))
    }
    DynVal::InputObject(fields) => {
      let mut sorted: Vec<(&str, &DynVal)> = fields.iter().map(|(k, v)| (k.as_str(), v)).collect();
      sorted.sort_by_key(|(a, _)| *a);
      let parts: Vec<String> = sorted
        .into_iter()
        .map(|(k, v)| {
          format!(
            "{}:{}",
            serde_json::to_string(k).expect("key JSON escapes"),
            format_canonical_val(v)
          )
        })
        .collect();
      format!("{{{}}}", parts.join(","))
    }
    DynVal::RootQuery | DynVal::RootMutation | DynVal::ObjRef { .. } => "undefined".to_owned(),
  }
}

fn format_canonical_args(args: &BTreeMap<String, DynVal>) -> String {
  let parts: Vec<String> = args
    .iter()
    .map(|(k, v)| format!("{k}={}", format_canonical_val(v)))
    .collect();
  parts.join(",")
}

fn write_dyn_leaf<W: core::fmt::Write>(
  val: &DynVal,
  json: &mut Json<W>,
) -> Result<(), json::Error> {
  match val {
    DynVal::Null => json.null(),
    DynVal::Bool(b) => json.bool(*b),
    DynVal::Int(n) => json.int_leaf(i64::from(*n)),
    DynVal::Float(f) => json.double(*f),
    DynVal::Str(s) | DynVal::Enum(s) => json.string(s),
    DynVal::List(_)
    | DynVal::InputObject(_)
    | DynVal::RootQuery
    | DynVal::RootMutation
    | DynVal::ObjRef { .. } => json.null(),
  }
}

struct ValueSpace<'a> {
  schema: &'a Schema,
  world: &'a ResolverWorld,
  coerced_vars: Coerced<DynVal>,
  use_fast_read: bool,
  step: i32,
}

impl Values for ValueSpace<'_> {
  type Value = DynVal;

  fn is_null(&self, value: &Self::Value) -> bool {
    matches!(value, DynVal::Null)
  }

  fn as_bool(&self, value: &Self::Value) -> Option<bool> {
    match value {
      DynVal::Bool(b) => Some(*b),
      _ => None,
    }
  }

  fn as_str<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str> {
    match value {
      DynVal::Str(s) => Some(s.as_str()),
      _ => None,
    }
  }

  fn list_len(&self, value: &Self::Value) -> Option<usize> {
    match value {
      DynVal::List(items) => Some(items.len()),
      _ => None,
    }
  }

  fn list_item(&mut self, value: &Self::Value, index: usize) -> Self::Value {
    match value {
      DynVal::List(items) => items[index].clone(),
      _ => DynVal::Null,
    }
  }

  fn type_name<'a>(&'a self, value: &'a Self::Value) -> Option<&'a str> {
    match value {
      DynVal::ObjRef { type_name, .. } => Some(type_name.as_str()),
      _ => None,
    }
  }

  fn coerce_leaf(&mut self, value: Self::Value, leaf: Leaf<'_>) -> Option<Self::Value> {
    match leaf {
      Leaf::Int => match value {
        DynVal::Int(n) => Some(DynVal::Int(n)),
        DynVal::Float(f)
          if f.is_finite()
            && f.fract() == 0.0
            && f >= f64::from(i32::MIN)
            && f <= f64::from(i32::MAX) =>
        {
          Some(DynVal::Int(f as i32))
        }
        _ => None,
      },
      Leaf::Float => match value {
        DynVal::Float(f) if f.is_finite() => Some(DynVal::Float(f)),
        DynVal::Int(n) => Some(DynVal::Float(f64::from(n))),
        _ => None,
      },
      Leaf::String => match value {
        DynVal::Str(s) => Some(DynVal::Str(s)),
        _ => None,
      },
      Leaf::Boolean => match value {
        DynVal::Bool(b) => Some(DynVal::Bool(b)),
        _ => None,
      },
      Leaf::Id => match value {
        DynVal::Str(s) => Some(DynVal::Str(s)),
        DynVal::Int(n) => Some(DynVal::Str(n.to_string())),
        _ => None,
      },
      Leaf::Enum(enum_leaf) => match value {
        DynVal::Enum(s) | DynVal::Str(s) => {
          let sym = self.schema.sym(s.as_bytes())?;
          if self.schema.has_enum_value(enum_leaf.id(), sym) {
            Some(DynVal::Enum(s))
          } else {
            None
          }
        }
        _ => None,
      },
      Leaf::Scalar(_) => Some(value),
      _ => None,
    }
  }

  fn variable(&mut self, name: &str) -> Option<Self::Value> {
    self.coerced_vars.get(name).cloned()
  }

  fn reads(&self, field: morandi_compiler::schema::FieldRow) -> bool {
    if !self.use_fast_read {
      return false;
    }
    self
      .schema
      .field_at(field)
      .is_some_and(|def| self.schema.inputs(def.args()).is_empty())
  }

  fn read(
    &mut self,
    field: morandi_compiler::schema::FieldRow,
    parent: &Self::Value,
  ) -> Option<Self::Value> {
    let DynVal::ObjRef { idx, .. } = parent else {
      return None;
    };
    let field_def = self.schema.field_at(field)?;
    let field_name = self.schema.name(field_def.name());
    let inst = self.world.objects.get(*idx)?;
    match inst.fields.get(field_name) {
      None => Some(DynVal::Null),
      Some(FieldPlan::Value(w)) => Some(materialize_world_val(w, self.world)),
      Some(_) => None,
    }
  }

  fn write_leaf<W: core::fmt::Write>(&self, value: &Self::Value, json: &mut Json<W>) -> bool {
    write_dyn_leaf(value, json).is_ok()
  }
}

/// Maps a `morandi_compiler::graphql::Rule` to its GraphQL September 2025 §5 section string.
pub fn rule_to_section(rule: Rule) -> &'static str {
  match rule {
    Rule::OperationTypeExistence => "5.2.1.1",
    Rule::OperationNameUniqueness => "5.2.2.1",
    Rule::LoneAnonymousOperation => "5.2.3.1",
    Rule::SingleRootField => "5.2.4.1",
    Rule::FieldSelections => "5.3.1",
    Rule::FieldSelectionMerging => "5.3.2",
    Rule::LeafFieldSelections => "5.3.3",
    Rule::ArgumentNames => "5.4.1",
    Rule::ArgumentUniqueness => "5.4.2",
    Rule::RequiredArguments => "5.4.3",
    Rule::FragmentNameUniqueness => "5.5.1.1",
    Rule::FragmentSpreadTypeExistence => "5.5.1.2",
    Rule::FragmentsOnCompositeTypes => "5.5.1.3",
    Rule::FragmentsMustBeUsed => "5.5.1.4",
    Rule::FragmentSpreadTargetDefined => "5.5.2.1",
    Rule::FragmentSpreadsMustNotFormCycles => "5.5.2.2",
    Rule::FragmentSpreadIsPossible => "5.5.2.3",
    Rule::ValuesOfCorrectType => "5.6.1",
    Rule::InputObjectFieldNames => "5.6.2",
    Rule::InputObjectFieldUniqueness => "5.6.3",
    Rule::InputObjectRequiredFields => "5.6.4",
    Rule::DirectivesAreDefined => "5.7.1",
    Rule::DirectivesAreInValidLocations => "5.7.2",
    Rule::DirectivesAreUniquePerLocation => "5.7.3",
    Rule::VariableUniqueness => "5.8.1",
    Rule::VariablesAreInputTypes => "5.8.2",
    Rule::AllVariableUsesDefined => "5.8.3",
    Rule::AllVariablesUsed => "5.8.4",
    Rule::AllVariableUsagesAreAllowed => "5.8.5",
    Rule::MergeDepthBudget => "budget:merge-depth",
    Rule::MergeWorkBudget => "budget:merge-work",
    Rule::ValidationWorkBudget => "budget:validation-work",
    Rule::NoSchemaIntrospection => "policy:no-schema-introspection",
    _ => "unknown-rule",
  }
}

/// Runs `program` through `morandi` (parser -> schema -> validator -> coercion -> executor -> JSON).
pub fn run_morandi(program: &Program) -> EngineOutcome {
  let type_doc = match syntactic::parse(type_system_document, program.schema_sdl.as_str()) {
    Ok(doc) => doc,
    Err(err) => return EngineOutcome::SchemaError(vec![format!("{err:?}")]),
  };
  let schema = match Schema::build(&type_doc) {
    Ok(schema) => schema,
    Err(errs) => return EngineOutcome::SchemaError(vec![format!("{errs:?}")]),
  };

  let exec_doc = match syntactic::parse(executable_document, program.document.as_str()) {
    Ok(doc) => doc,
    Err(err) => return EngineOutcome::SyntaxError(vec![format!("{err:?}")]),
  };

  let mut scratch = Scratch::new();
  let mut diags = Vec::new();
  if let Err(_invalid) = validate_executable(
    &schema,
    &exec_doc,
    &mut scratch,
    &Budget::default(),
    &mut Collect::new(&mut diags),
  ) {
    let mut rules_set = BTreeSet::new();
    let mut details = Vec::with_capacity(diags.len());
    for d in &diags {
      let sec = rule_to_section(d.rule());
      rules_set.insert(sec.to_owned());
      details.push(format!("{:?} ({sec}): {}", d.rule(), d.display(&schema)));
    }
    return EngineOutcome::ValidationError {
      rules: rules_set.into_iter().collect(),
      details,
    };
  }

  if program.validate_only {
    return EngineOutcome::Valid;
  }

  let op = match get_operation(&exec_doc, program.operation_name.as_deref()) {
    Ok(op) => op,
    Err(start_err) => {
      return EngineOutcome::Execution {
        has_data: false,
        data: OrderedJson::Null,
        errors: vec![ErrorEntry {
          path: None,
          message: format!("{start_err}"),
        }],
      };
    }
  };

  let tape = match json::read(&program.variables_json, DEFAULT_MAX_DEPTH) {
    Ok(tape) => tape,
    Err(err) => {
      return EngineOutcome::Execution {
        has_data: false,
        data: OrderedJson::Null,
        errors: vec![ErrorEntry {
          path: None,
          message: format!("variables JSON error: {err}"),
        }],
      };
    }
  };

  let mut builder = DynBuild;
  let coerced_vars = match coerce_variable_values(&schema, op, &tape.root(), &mut builder) {
    Ok(coerced) => coerced,
    Err(var_errs) => {
      let errors = var_errs
        .errors()
        .iter()
        .map(|e| ErrorEntry {
          path: None,
          message: e.to_string(),
        })
        .collect();
      return EngineOutcome::Execution {
        has_data: false,
        data: OrderedJson::Null,
        errors,
      };
    }
  };

  let mut space = ValueSpace {
    schema: &schema,
    world: &program.world,
    coerced_vars,
    use_fast_read: program.use_fast_read,
    step: 0,
  };
  let root_val = match op {
    OperationDefinition::Named(named) if named.operation_type().is_mutation() => {
      DynVal::RootMutation
    }
    _ => DynVal::RootQuery,
  };

  let mut executor = Executor::new(&schema, &exec_doc);
  if let Err(start_err) = executor.start(&mut space, program.operation_name.as_deref(), root_val) {
    return EngineOutcome::Execution {
      has_data: false,
      data: OrderedJson::Null,
      errors: vec![ErrorEntry {
        path: None,
        message: format!("{start_err}"),
      }],
    };
  }

  loop {
    while executor.poll_abandoned().is_some() {}
    let Some(req) = executor.poll_resolve(&mut space) else {
      break;
    };
    let req_id = req.id();
    let field_name = req.name().to_owned();
    let parent_clone = req.parent_value().clone();

    let mut arg_map: BTreeMap<String, DynVal> = BTreeMap::new();
    let mut arg_error: Option<String> = None;
    for arg in req.arguments() {
      let name = arg.name().to_owned();
      let coerced: Result<DynVal, String> = match arg.source() {
        ArgumentSource::Variable(v) => Ok(v.value().clone()),
        ArgumentSource::Literal(lit) => {
          coerce_literal(&schema, arg.ty(), *lit, &space.coerced_vars, &mut DynBuild)
            .map_err(|e| e.to_string())
        }
        ArgumentSource::SchemaDefault(def) => coerce_literal(
          &schema,
          arg.ty(),
          &def.root(),
          &space.coerced_vars,
          &mut DynBuild,
        )
        .map_err(|e| e.to_string()),
        _ => Err("unsupported argument source".to_owned()),
      };
      match coerced {
        Ok(val) => {
          arg_map.insert(name, val);
        }
        Err(err) => {
          arg_error = Some(err.to_string());
          break;
        }
      }
    }

    if let Some(msg) = arg_error {
      executor.handle_field_error(req_id, &msg);
      continue;
    }

    let plan = match &parent_clone {
      DynVal::RootQuery => program.world.query.get(&field_name),
      DynVal::RootMutation => program.world.mutation.get(&field_name),
      DynVal::ObjRef { idx, .. } => program
        .world
        .objects
        .get(*idx)
        .and_then(|o| o.fields.get(&field_name)),
      _ => None,
    };

    match plan {
      None => executor.handle_resolved(&mut space, req_id, DynVal::Null),
      Some(FieldPlan::Value(w)) => {
        let val = materialize_world_val(w, &program.world);
        executor.handle_resolved(&mut space, req_id, val);
      }
      Some(FieldPlan::EchoArgs { prefix }) => {
        let rendered = format!("{prefix}({})", format_canonical_args(&arg_map));
        executor.handle_resolved(&mut space, req_id, DynVal::Str(rendered));
      }
      Some(FieldPlan::MutationStep { base }) => {
        space.step += 1;
        let next = base + space.step;
        executor.handle_resolved(&mut space, req_id, DynVal::Int(next));
      }
      Some(FieldPlan::MutationEcho { prefix }) => {
        space.step += 1;
        let rendered = format!(
          "{prefix}#{}({})",
          space.step,
          format_canonical_args(&arg_map)
        );
        executor.handle_resolved(&mut space, req_id, DynVal::Str(rendered));
      }
      Some(FieldPlan::Error(msg)) => {
        executor.handle_field_error(req_id, msg);
      }
      Some(FieldPlan::MutationError { message }) => {
        space.step += 1;
        executor.handle_field_error(req_id, &format!("{message}#{}", space.step));
      }
    }
  }

  let response = executor
    .poll_response()
    .expect("executor must produce a response once no field requests remain");

  let mut buf = String::new();
  write_response_with(&mut buf, &response, &program.document, |val, j| {
    write_dyn_leaf(val, j)
  })
  .expect("writing execution response to String succeeds");

  parse_morandi_response_json(&buf)
}

fn parse_morandi_response_json(raw: &str) -> EngineOutcome {
  let root = OrderedJson::parse(raw).expect("morandi JSON response must parse cleanly");
  let has_data = root.has_key("data");
  let data = root.get("data").cloned().unwrap_or(OrderedJson::Null);
  let errors = match root.get("errors").and_then(OrderedJson::as_array) {
    Some(arr) => arr
      .iter()
      .map(|entry| {
        let message = entry
          .get("message")
          .and_then(OrderedJson::as_str)
          .unwrap_or("")
          .to_owned();
        let path = entry
          .get("path")
          .and_then(OrderedJson::as_array)
          .map(|segs| {
            segs
              .iter()
              .map(|seg| match seg {
                OrderedJson::Str(s) => PathSeg::Field(s.clone()),
                OrderedJson::Int(i) => PathSeg::Index(*i),
                other => PathSeg::Field(other.to_compact_json()),
              })
              .collect()
          });
        ErrorEntry { path, message }
      })
      .collect(),
    None => Vec::new(),
  };

  EngineOutcome::Execution {
    has_data,
    data,
    errors,
  }
}
