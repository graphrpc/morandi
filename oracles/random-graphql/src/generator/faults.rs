//! Single-fault program injection covering all 31 [`FaultKind`] variants.

use super::{schema::gen_schema, world::gen_world};
use crate::{
  model::{FaultKind, OpKind, Program},
  rng::Rng,
};

/// Generates a program with ONE targeted fault from [`FaultKind`] (~30% of seeds).
pub(super) fn generate_fault_program(
  seed: u64,
  rng: &mut Rng,
  fault: FaultKind,
  use_fast_read: bool,
) -> Program {
  let force_mut = match fault {
    FaultKind::OperationTypeExistence => Some(false),
    FaultKind::FieldSelections => Some(true),
    _ => None,
  };
  let force_sub = match fault {
    FaultKind::OperationTypeExistence => Some(false),
    FaultKind::SingleRootField => Some(true),
    _ => None,
  };
  let force_one_of = matches!(
    fault,
    FaultKind::ValuesOfCorrectType
      | FaultKind::VariableCoercion
      | FaultKind::AllVariableUsagesAreAllowed
  );
  let force_named = matches!(
    fault,
    FaultKind::FragmentSpreadIsPossible | FaultKind::FieldSelectionMerging
  );

  let schema = gen_schema(rng, force_mut, force_sub, force_one_of, force_named);
  let world = gen_world(rng, &schema);

  let mut op_kind = OpKind::Query;
  let mut op_name: Option<String> = None;
  let mut vars_json = "{}".to_owned();
  let mut validate_only = false;

  let document = match fault {
    FaultKind::OperationTypeExistence => {
      if rng.gen_bool(1, 2) {
        op_kind = OpKind::Mutation;
        "mutation { nope }".to_owned()
      } else {
        op_kind = OpKind::Subscription;
        validate_only = true;
        "subscription { nope }".to_owned()
      }
    }
    FaultKind::OperationNameUniqueness => {
      op_name = Some("Dup".to_owned());
      "query Dup { ping }\nquery Dup { count }".to_owned()
    }
    FaultKind::LoneAnonymousOperation => "{ ping }\nquery Named { count }".to_owned(),
    FaultKind::SingleRootField => {
      op_kind = OpKind::Subscription;
      validate_only = true;
      match rng.gen_range(5) {
        0 => "subscription { ticks events { id } }".to_owned(),
        1 => "subscription { __typename }".to_owned(),
        2 => "subscription { ticks @include(if: true) }".to_owned(),
        3 => "subscription { ...S }\nfragment S on Subscription { ticks events { id } }".to_owned(),
        _ => {
          "subscription { ...S @skip(if: false) }\nfragment S on Subscription { ticks }".to_owned()
        }
      }
    }
    FaultKind::FieldSelections => match rng.gen_range(6) {
      0 => "{ noSuchRootField }".to_owned(),
      1 => "{ alpha { id noSuchAlphaField } }".to_owned(),
      2 => "{ node { id noSuchIfaceField } }".to_owned(),
      3 => "{ result { noDirectUnionField } }".to_owned(),
      4 => {
        op_kind = OpKind::Mutation;
        "mutation { __schema { queryType { name } } }".to_owned()
      }
      _ => {
        op_kind = OpKind::Mutation;
        "mutation { __type(name: \"Alpha\") { name } }".to_owned()
      }
    },
    FaultKind::FieldSelectionMerging => match rng.gen_range(11) {
      0 => "{ k: ping k: count }".to_owned(),
      1 => "{ k: echo(i: 1) k: echo(i: 2) }".to_owned(),
      2 => "{ node { ... on Alpha { k: conflict } ... on Beta { k: conflict } } }".to_owned(),
      3 => "{ a: alpha { x: id } a: alpha { x: num } }".to_owned(),
      4 => "{ k: echo(fl: 1) k: echo(fl: 1.0) }".to_owned(),
      5 => "{ node { ... on Alpha { k: id } ... on Beta { k: label } } }".to_owned(),
      6 => "{ result { ... on Node { k: label } ... on Tagged { k: tag } } }".to_owned(),
      7 => "{ result { ... on Named { k: label } ... on Tagged { k: tag } } }".to_owned(),
      8 => "{ k: echo k: echo(i: 7) }".to_owned(),
      9 => "query Q($x: Int) { k: echo(i: $x) k: echo(i: 1) }".to_owned(),
      _ => "query Q($x: Int, $y: Int) { k: echo(i: $x) k: echo(i: $y) }".to_owned(),
    },
    FaultKind::LeafFieldSelections => {
      if rng.gen_bool(1, 2) {
        "{ ping { sub } }".to_owned()
      } else {
        "{ alpha }".to_owned()
      }
    }
    FaultKind::ArgumentNames => {
      if rng.gen_bool(1, 2) {
        "{ echo(unknownArg: 1) }".to_owned()
      } else {
        "{ ping @tag(unknownDirArg: 1) }".to_owned()
      }
    }
    FaultKind::ArgumentUniqueness => "{ echo(i: 1, i: 2) }".to_owned(),
    FaultKind::RequiredArguments => match rng.gen_range(3) {
      0 => "{ need(opt: \"a\") }".to_owned(),
      1 => "{ need(req: null, filter: { req: 1 }) }".to_owned(),
      _ => "{ ping @skip }".to_owned(),
    },
    FaultKind::FragmentNameUniqueness => {
      "{ ...F }\nfragment F on Query { ping }\nfragment F on Query { count }".to_owned()
    }
    FaultKind::FragmentSpreadTypeExistence => {
      if rng.gen_bool(1, 2) {
        "{ ...F }\nfragment F on NoSuchType { id }".to_owned()
      } else {
        "{ ... on NoSuchType { id } }".to_owned()
      }
    }
    FaultKind::FragmentsOnCompositeTypes => match rng.gen_range(3) {
      0 => "{ ...F }\nfragment F on Int { id }".to_owned(),
      1 => "{ ... on Status { id } }".to_owned(),
      _ => "{ ... on Filter { req } }".to_owned(),
    },
    FaultKind::FragmentsMustBeUsed => "{ ping }\nfragment Unused on Alpha { id }".to_owned(),
    FaultKind::FragmentSpreadTargetDefined => "{ ...MissingFragment }".to_owned(),
    FaultKind::FragmentSpreadsMustNotFormCycles => match rng.gen_range(3) {
      0 => "{ ...A }\nfragment A on Query { ping ...A }".to_owned(),
      1 => {
        "{ ...A }\nfragment A on Query { ping ...B }\nfragment B on Query { count ...A }".to_owned()
      }
      _ => "{ ping }\nfragment A on Query { ...B }\nfragment B on Query { ...A }".to_owned(),
    },
    FaultKind::FragmentSpreadIsPossible => match rng.gen_range(4) {
      0 => "{ alpha { ... on Beta { flag } } }".to_owned(),
      1 => "{ node { ... on Gamma { code } } }".to_owned(),
      2 => "{ alpha { ...F } }\nfragment F on Gamma { code }".to_owned(),
      _ => "{ tagged { ... on Named { title } } }".to_owned(),
    },
    FaultKind::ValuesOfCorrectType => match rng.gen_range(13) {
      0 => "{ echo(i: \"not-an-int\") }".to_owned(),
      1 => "{ echo(ok: 42) }".to_owned(),
      2 => "{ echo(st: NO_SUCH_STATUS) }".to_owned(),
      3 => "{ echo(choice: {}) }".to_owned(),
      4 => "{ echo(choice: { byId: \"a\", byCode: 1 }) }".to_owned(),
      5 => "{ echo(choice: { byId: null }) }".to_owned(),
      6 => "{ echo(i: 2147483648) }".to_owned(),
      7 => "{ echo(i: 1.0) }".to_owned(),
      8 => "{ echo(choice: { byId: 1.5 }) }".to_owned(),
      9 => "query Q($id: ID) { echo(choice: { byId: $id }) }".to_owned(),
      10 => "query Q($x: Int = \"bad\") { echo(i: $x) }".to_owned(),
      11 => "query Q($c: Choice = {}) { echo(choice: $c) }".to_owned(),
      _ => "query Q($c: Choice = { byId: null }) { echo(choice: $c) }".to_owned(),
    },
    FaultKind::InputObjectFieldNames => {
      if rng.gen_bool(1, 2) {
        "{ echo(filter: { req: 1, bogus: 2 }) }".to_owned()
      } else {
        "query Q($f: Filter = { req: 1, bogus: 2 }) { echo(filter: $f) }".to_owned()
      }
    }
    FaultKind::InputObjectFieldUniqueness => {
      "{ echo(filter: { req: 1, tag: \"a\", tag: \"b\" }) }".to_owned()
    }
    FaultKind::InputObjectRequiredFields => match rng.gen_range(3) {
      0 => "{ need(req: 1, filter: { tag: \"a\" }) }".to_owned(),
      1 => "{ need(req: 1, filter: { req: null }) }".to_owned(),
      _ => "query Q($f: Filter = { tag: \"a\" }) { echo(filter: $f) }".to_owned(),
    },
    FaultKind::DirectivesAreDefined => "{ ping @noSuchDirective }".to_owned(),
    FaultKind::DirectivesAreInValidLocations => {
      if rng.gen_bool(1, 2) {
        "query Q @tag { ping }".to_owned()
      } else {
        "query Q @skip(if: true) { ping }".to_owned()
      }
    }
    FaultKind::DirectivesAreUniquePerLocation => "{ ping @tag @tag }".to_owned(),
    FaultKind::VariableUniqueness => "query Q($x: Int, $x: Int) { echo(i: $x) }".to_owned(),
    FaultKind::VariablesAreInputTypes => {
      if rng.gen_bool(1, 2) {
        "query Q($x: Alpha) { ping }".to_owned()
      } else {
        "query Q($x: NoSuchType) { ping }".to_owned()
      }
    }
    FaultKind::AllVariableUsesDefined => {
      if rng.gen_bool(1, 2) {
        "{ echo(i: $undefinedVar) }".to_owned()
      } else {
        op_name = Some("Q1".to_owned());
        "query Q1($x: Int) { ...F }\nquery Q2 { ...F }\nfragment F on Query { echo(i: $x) }"
          .to_owned()
      }
    }
    FaultKind::AllVariablesUsed => {
      if rng.gen_bool(1, 2) {
        "query Q($unused: Int) { ping }".to_owned()
      } else {
        op_name = Some("Q1".to_owned());
        "query Q1($x: Int) { ping }\nquery Q2($y: Int) { echo(i: $y) }".to_owned()
      }
    }
    FaultKind::AllVariableUsagesAreAllowed => match rng.gen_range(7) {
      0 => "query Q($x: Int) { need(req: $x, filter: { req: 1 }) }".to_owned(),
      1 => "query Q($s: String) { echo(i: $s) }".to_owned(),
      2 => "query Q($b: Boolean) { ping @skip(if: $b) }".to_owned(),
      3 => "query Q($x: Int = null) { need(req: $x, filter: { req: 1 }) }".to_owned(),
      4 => "query Q($x: [Int]) { echo(list: $x) }".to_owned(),
      5 => "query Q($x: Int!) { echo(list: $x) }".to_owned(),
      _ => "query Q($v: Int = 2) { echo(choice: { byCode: $v }) }".to_owned(),
    },
    FaultKind::VariableCoercion => match rng.gen_range(16) {
      0 => {
        vars_json = "{}".to_owned();
        "query Q($x: Int!) { echo(i: $x) }".to_owned()
      }
      1 => {
        vars_json = r#"{"x":null}"#.to_owned();
        "query Q($x: Int!) { echo(i: $x) }".to_owned()
      }
      2 => {
        vars_json = r#"{"x":"bad"}"#.to_owned();
        "query Q($x: Int) { echo(i: $x) }".to_owned()
      }
      3 => {
        vars_json = r#"{"x":1.5}"#.to_owned();
        "query Q($x: Int) { echo(i: $x) }".to_owned()
      }
      4 => {
        vars_json = r#"{"st":"NO_SUCH"}"#.to_owned();
        "query Q($st: Status) { echo(st: $st) }".to_owned()
      }
      5 => {
        vars_json = r#"{"f":{"req":1,"extra":true}}"#.to_owned();
        "query Q($f: Filter) { echo(filter: $f) }".to_owned()
      }
      6 => {
        vars_json = r#"{"ch":{}}"#.to_owned();
        "query Q($ch: Choice) { echo(choice: $ch) }".to_owned()
      }
      7 => {
        vars_json = r#"{"ch":{"byId":"a","byCode":1}}"#.to_owned();
        "query Q($ch: Choice) { echo(choice: $ch) }".to_owned()
      }
      8 => {
        vars_json = r#"{"x":2147483648}"#.to_owned();
        "query Q($x: Int) { echo(i: $x) }".to_owned()
      }
      9 => {
        vars_json = r#"{"x":null}"#.to_owned();
        "query Q($x: Int! = 5) { echo(i: $x) }".to_owned()
      }
      10 => {
        vars_json = r#"{"ch":{"byId":null}}"#.to_owned();
        "query Q($ch: Choice) { echo(choice: $ch) }".to_owned()
      }
      11 => {
        vars_json = r#"{"b":1}"#.to_owned();
        "query Q($b: Boolean) { echo(ok: $b) }".to_owned()
      }
      12 => {
        vars_json = r#"{"s":123}"#.to_owned();
        "query Q($s: String) { echo(s: $s) }".to_owned()
      }
      13 => {
        vars_json = r#"{"id":1.5}"#.to_owned();
        "query Q($id: ID!) { echo(choice: { byId: $id }) }".to_owned()
      }
      14 => {
        vars_json = r#"{"ch":{"byId":"a","byCode":null}}"#.to_owned();
        "query Q($ch: Choice) { echo(choice: $ch) }".to_owned()
      }
      _ => {
        vars_json = r#"{"m":[[1,"bad"]]}"#.to_owned();
        "query Q($m: [[Int]]) { echo(nestedList: $m) }".to_owned()
      }
    },
    FaultKind::OperationSelection => {
      if rng.gen_bool(1, 2) {
        op_name = None;
        "query Q1 { ping }\nquery Q2 { count }".to_owned()
      } else {
        op_name = Some("DoesNotExist".to_owned());
        "query Q1 { ping }".to_owned()
      }
    }
  };

  Program {
    seed,
    schema_sdl: schema.to_sdl(),
    document,
    operation_kind: op_kind,
    operation_name: op_name,
    variables_json: vars_json,
    world,
    validate_only,
    use_fast_read,
    intended_fault: Some(fault),
  }
}
