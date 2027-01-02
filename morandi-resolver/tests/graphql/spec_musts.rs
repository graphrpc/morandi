//! End-to-end GraphQL September 2025 execution and coercion specification tests for
//! `morandi-resolver`.

use std::{
  pin::Pin,
  sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
  },
  task::{Context, Poll, Waker},
};

use futures_util::{StreamExt as _, stream};
use morandi_resolver::{
  Answers, Failure, Input, Kind, Member, Resolver, Root, Shape, Type, Utf8Bytes, Written,
  arguments,
  graphql::{Program, Response},
  input, now, object, pin, read, source,
};

use super::shop::schema;
use crate::K;

const SDL: &str = r#"
  scalar EvenInt

  input Box {
    req: Int! = 7
  }

  input Strict {
    req: Int!
  }

  input Choice @oneOf {
    a: Int
    b: String
  }

  type Query {
    ok: String
    nan: Float
    posInf: Float
    negInf: Float
    finite: Float
    mustPosInf: Float!
    mustNegInf: Float!
    flag(b: Boolean): Boolean
    boxVal(b: Box!): Int
    strictVal(s: Strict!): Int
    pick(c: Choice!): String
    even(n: EvenInt!): Int
    echo(n: Int! = 9): Int
  }
"#;

struct SpecResolver;

impl Resolver for SpecResolver {
  type Context = ();
  type Error = Failure;
}

struct BoxInput {
  req: i32,
}

input!(BoxInput = "Box" { req: "req" });

struct StrictInput {
  req: i32,
}

input!(StrictInput = "Strict" { req: "req" });

enum ChoiceInput {
  A(i32),
  B(Utf8Bytes),
}

impl<K: Kind> Input<K> for ChoiceInput {
  fn describe() -> Type {
    Type::Named("Choice")
  }

  fn read(written: &Written<K>) -> Result<Self, Failure> {
    let Written::Object(fields) = written else {
      return Err(written.mismatch("an object"));
    };
    let mut keys = fields.iter().map(|(name, _)| name);
    match (keys.next(), keys.next()) {
      (Some("a"), None) => fields.get("a").map(Self::A),
      (Some("b"), None) => fields.get("b").map(Self::B),
      _ => Err(Failure::new("expected exactly one of `a` or `b`")),
    }
  }

  fn shape() -> Shape<K> {
    Shape::object::<Self>([
      Member::of::<Option<i32>>("a"),
      Member::of::<Option<Utf8Bytes>>("b"),
    ])
  }
}

struct EvenInt(i32);

impl<K: Kind> Input<K> for EvenInt {
  fn describe() -> Type {
    Type::Named("EvenInt")
  }

  fn read(written: &Written<K>) -> Result<Self, Failure> {
    let Written::Int(value) = written else {
      return Err(Failure::new("EvenInt requires an integer"));
    };
    let Ok(n) = i32::try_from(*value) else {
      return Err(Failure::new("EvenInt out of 32-bit range"));
    };
    if n % 2 != 0 {
      return Err(Failure::new("EvenInt must be even"));
    }
    Ok(Self(n))
  }
}

struct FlagArgs {
  b: Option<bool>,
}
arguments!(FlagArgs { b: "b" });

struct BoxArgs {
  b: BoxInput,
}
arguments!(BoxArgs { b: "b" });

struct StrictArgs {
  s: StrictInput,
}
arguments!(StrictArgs { s: "s" });

struct PickArgs {
  c: ChoiceInput,
}
arguments!(PickArgs { c: "c" });

struct EvenArgs {
  n: EvenInt,
}
arguments!(EvenArgs { n: "n" });

struct EchoArgs {
  n: i32,
}
arguments!(EchoArgs { n: "n" });

fn spec_program() -> Program<SpecResolver, K> {
  let query = object(
    "Query",
    [
      ("ok", read(|_: &Root| String::from("yes"))),
      ("nan", read(|_: &Root| Some(f64::NAN))),
      ("posInf", read(|_: &Root| Some(f64::INFINITY))),
      ("negInf", read(|_: &Root| Some(f64::NEG_INFINITY))),
      ("finite", read(|_: &Root| Some(2.5_f64))),
      ("mustPosInf", read(|_: &Root| f64::INFINITY)),
      ("mustNegInf", read(|_: &Root| f64::NEG_INFINITY)),
      (
        "flag",
        now(|_: &SpecResolver, _: &Root, args: &FlagArgs, _| Ok::<_, Failure>(args.b)),
      ),
      (
        "boxVal",
        now(|_: &SpecResolver, _: &Root, args: &BoxArgs, _| Ok::<_, Failure>(Some(args.b.req))),
      ),
      (
        "strictVal",
        now(|_: &SpecResolver, _: &Root, args: &StrictArgs, _| Ok::<_, Failure>(Some(args.s.req))),
      ),
      (
        "pick",
        now(|_: &SpecResolver, _: &Root, args: &PickArgs, _| {
          Ok::<_, Failure>(Some(match &args.c {
            ChoiceInput::A(n) => format!("a:{n}"),
            ChoiceInput::B(s) => format!("b:{}", s.as_str()),
          }))
        }),
      ),
      (
        "even",
        now(|_: &SpecResolver, _: &Root, args: &EvenArgs, _| Ok::<_, Failure>(Some(args.n.0))),
      ),
      (
        "echo",
        now(|_: &SpecResolver, _: &Root, args: &EchoArgs, _| Ok::<_, Failure>(Some(args.n))),
      ),
    ],
  );
  let answers = [query].into_iter().collect::<Answers<SpecResolver, K>>();
  Program::new(answers.check(&schema(SDL)).unwrap(), SpecResolver)
}

fn run_with_json(program: &Program<SpecResolver, K>, query: &str, vars_json: &str) -> String {
  let doc = program
    .prepare(query)
    .unwrap_or_else(|err| panic!("query did not prepare: {err}\n{query}"));
  let mut op = doc.call(()).with_json(vars_json);
  let polled = Pin::new(&mut op).poll(&mut Context::from_waker(Waker::noop()));
  match polled {
    Poll::Ready(response) => response.into_string(),
    Poll::Pending => panic!("unexpected pending operation"),
  }
}

/// §2.2 & §6: descriptions on executable operations, fragments, and variables do not affect
/// execution or serialized response output.
#[test]
fn descriptions_on_operations_fragments_and_variables_do_not_change_response() {
  let program = spec_program();
  let plain = r#"
    query Run($n: Int! = 9) {
      ...Parts
    }
    fragment Parts on Query {
      ok
      echo(n: $n)
    }
  "#;
  let described = r#"
    "Operation description"
    query Run(
      "Variable description"
      $n: Int! = 9
    ) {
      ...Parts
    }
    """Fragment description"""
    fragment Parts on Query {
      ok
      echo(n: $n)
    }
  "#;

  for vars in ["{}", r#"{"n": 15}"#] {
    assert_eq!(
      run_with_json(&program, plain, vars),
      run_with_json(&program, described, vars),
      "vars={vars}"
    );
  }
  assert_eq!(
    run_with_json(&program, described, "{}"),
    r#"{"data":{"ok":"yes","echo":9}}"#
  );
}

/// §3.5.2: Float result coercion rejects `NaN`, `+Infinity`, and `-Infinity` with execution errors,
/// nulling nullable fields while keeping finite siblings intact and bubbling errors for non-null
/// `Float!` fields.
#[test]
fn float_result_coercion_rejects_nan_and_both_infinities() {
  let program = spec_program();

  let nullable = run_with_json(&program, "{ nan posInf negInf finite }", "{}");
  assert_eq!(
    nullable,
    concat!(
      r#"{"errors":["#,
      r#"{"message":"Expected a value of type \"Float\" but received an incompatible value for field \"Query.nan\".","locations":[{"line":1,"column":3}],"path":["nan"]},"#,
      r#"{"message":"Expected a value of type \"Float\" but received an incompatible value for field \"Query.posInf\".","locations":[{"line":1,"column":7}],"path":["posInf"]},"#,
      r#"{"message":"Expected a value of type \"Float\" but received an incompatible value for field \"Query.negInf\".","locations":[{"line":1,"column":14}],"path":["negInf"]}"#,
      r#"],"data":{"nan":null,"posInf":null,"negInf":null,"finite":2.5}}"#,
    )
  );

  for field in ["mustPosInf", "mustNegInf"] {
    let query = format!("{{ {field} finite }}");
    let response = run_with_json(&program, &query, "{}");
    assert!(
      response.contains(&format!(r#""path":["{field}"]"#)) && response.ends_with(r#""data":null}"#),
      "non-null non-finite Float! must bubble to data:null: {response}"
    );
  }
}

/// §3.5.4: Boolean input coercion accepts only JSON booleans and rejects integers, floats, strings,
/// lists, and objects as request errors (no `data` key).
#[test]
fn boolean_variable_input_coercion_rejects_non_booleans_as_request_errors() {
  let program = spec_program();
  let query = "query($b: Boolean) { flag(b: $b) }";

  assert_eq!(
    run_with_json(&program, query, r#"{"b": true}"#),
    r#"{"data":{"flag":true}}"#
  );
  assert_eq!(
    run_with_json(&program, query, r#"{"b": false}"#),
    r#"{"data":{"flag":false}}"#
  );

  for bad in [
    r#"{"b": 0}"#,
    r#"{"b": 1}"#,
    r#"{"b": 1.0}"#,
    r#"{"b": "true"}"#,
    r#"{"b": "false"}"#,
    r#"{"b": [true]}"#,
    r#"{"b": {}}"#,
  ] {
    let response = run_with_json(&program, query, bad);
    assert!(
      response.contains(r#""errors""#) && !response.contains(r#""data""#),
      "non-boolean variable {bad} must produce a request error with no data key: {response}"
    );
  }
}

/// §3.10: variable-supplied Input Object fields raise execution errors when runtime `null` reaches
/// a non-null field, while absent variables fall back to variable defaults and then field defaults.
#[test]
fn input_object_variable_null_and_default_fallback_end_to_end() {
  let program = spec_program();

  // Runtime null into defaulted non-null field -> execution error (sibling `ok` still resolves).
  let null_box = run_with_json(
    &program,
    "query($v: Int) { boxVal(b: { req: $v }) ok }",
    r#"{"v": null}"#,
  );
  assert!(
    null_box.contains(r#""path":["boxVal"]"#)
      && null_box.ends_with(r#""data":{"boxVal":null,"ok":"yes"}}"#),
    "unexpected null_box response: {null_box}"
  );

  // Runtime null overriding variable default into non-defaulted non-null field -> execution error.
  let null_strict = run_with_json(
    &program,
    "query($v: Int = 5) { strictVal(s: { req: $v }) ok }",
    r#"{"v": null}"#,
  );
  assert!(
    null_strict.contains(r#""path":["strictVal"]"#)
      && null_strict.ends_with(r#""data":{"strictVal":null,"ok":"yes"}}"#),
    "unexpected null_strict response: {null_strict}"
  );

  // Absent variable with variable default -> variable default `5` takes precedence over field
  // default `7`.
  assert_eq!(
    run_with_json(
      &program,
      "query($v: Int = 5) { boxVal(b: { req: $v }) }",
      "{}",
    ),
    r#"{"data":{"boxVal":5}}"#
  );

  // Absent variable without variable default -> falls back to field default `7`.
  assert_eq!(
    run_with_json(&program, "query($v: Int) { boxVal(b: { req: $v }) }", "{}",),
    r#"{"data":{"boxVal":7}}"#
  );
}

/// §3.10.1 & §5.6.1: a `@oneOf` Input Object requires a non-null variable when constructed via a
/// literal (`{ a: $v }`), and rejects empty, null-valued, or multi-field `@oneOf` variable inputs.
#[test]
fn one_of_input_object_literal_with_variable_errors_at_execution_time() {
  let program = spec_program();

  // Nullable variable in `@oneOf` literal is refused at document preparation (§5.6.1 / §5.8.5).
  assert!(
    program
      .prepare("query($v: Int) { pick(c: { a: $v }) ok }")
      .is_err(),
    "nullable variable in @oneOf input object literal must be refused"
  );

  // Non-null variable in `@oneOf` literal succeeds for a value and refuses null / absent.
  let lit_query = "query($v: Int!) { pick(c: { a: $v }) ok }";
  assert_eq!(
    run_with_json(&program, lit_query, r#"{"v": 42}"#),
    r#"{"data":{"pick":"a:42","ok":"yes"}}"#
  );
  for bad_vars in [r#"{"v": null}"#, "{}"] {
    let response = run_with_json(&program, lit_query, bad_vars);
    assert!(
      response.contains(r#""errors""#) && !response.contains(r#""data""#),
      "@oneOf non-null variable failure ({bad_vars}) must return request error: {response}"
    );
  }

  // Variable of `@oneOf` Input Object type itself must contain exactly one non-null entry.
  let var_query = "query($c: Choice!) { pick(c: $c) ok }";
  assert_eq!(
    run_with_json(&program, var_query, r#"{"c": {"a": 42}}"#),
    r#"{"data":{"pick":"a:42","ok":"yes"}}"#
  );
  for bad_vars in [
    r#"{"c": {}}"#,
    r#"{"c": {"a": null}}"#,
    r#"{"c": {"a": 1, "b": "hi"}}"#,
  ] {
    let response = run_with_json(&program, var_query, bad_vars);
    assert!(
      response.contains(r#""errors""#) && !response.contains(r#""data""#),
      "@oneOf variable failure ({bad_vars}) must return request error: {response}"
    );
  }
}

/// §6.4.1: an uncoercible custom-scalar literal on a regular user field raises an execution error
/// while a valid literal or already-coerced variable succeeds, and an invalid variable is refused
/// as a request error before execution.
#[test]
fn coerced_custom_scalar_literal_fails_as_execution_error_while_variable_passes_through() {
  let program = spec_program();

  // Valid literal succeeds.
  assert_eq!(
    run_with_json(&program, "{ even(n: 4) ok }", "{}"),
    r#"{"data":{"even":4,"ok":"yes"}}"#
  );

  // Uncoercible literal on user field -> execution error at `even`, sibling `ok` resolves.
  let bad_lit = run_with_json(&program, "{ even(n: 3) ok }", "{}");
  assert!(
    bad_lit.contains(r#""path":["even"]"#)
      && bad_lit.contains("EvenInt must be even")
      && bad_lit.ends_with(r#""data":{"even":null,"ok":"yes"}}"#),
    "unexpected bad literal response: {bad_lit}"
  );

  // Valid variable passes through coerced value.
  assert_eq!(
    run_with_json(
      &program,
      "query($n: EvenInt!) { even(n: $n) ok }",
      r#"{"n": 6}"#
    ),
    r#"{"data":{"even":6,"ok":"yes"}}"#
  );

  // Invalid variable fails during `CoerceVariableValues` as a request error (no `data` key).
  let bad_var = run_with_json(
    &program,
    "query($n: EvenInt!) { even(n: $n) ok }",
    r#"{"n": 3}"#,
  );
  assert!(
    bad_var.contains(r#""errors""#)
      && bad_var.contains("EvenInt must be even")
      && !bad_var.contains(r#""data""#),
    "invalid variable must be a request error without data: {bad_var}"
  );
}

/// §6.2.3.2: if executing a subscription event raises an internal error (here, an event row
/// panicking when dropped by the session during the second event), the response stream cancels
/// and drops the source stream, emits an internal error, and completes without polling further
/// events.
#[test]
fn subscription_internal_error_during_event_cancels_source_and_completes_stream() {
  struct Tick {
    n: i32,
  }
  impl Drop for Tick {
    fn drop(&mut self) {
      if self.n == 2 && !std::thread::panicking() {
        panic!("internal failure releasing event 2");
      }
    }
  }
  morandi_resolver::object!(Tick = "Tick");

  struct LiveSource(Arc<AtomicUsize>);
  impl Drop for LiveSource {
    fn drop(&mut self) {
      self.0.fetch_sub(1, Ordering::Relaxed);
    }
  }

  #[derive(Clone, Default)]
  struct FaultyMarket {
    live_sources: Arc<AtomicUsize>,
    polled: Arc<Mutex<Vec<i32>>>,
  }

  impl Resolver for FaultyMarket {
    type Context = ();
    type Error = Failure;
  }

  let sub_sdl = "
    type Query { ok: Int! }
    type Subscription { ticks: Tick }
    type Tick { n: Int! }
  ";
  let market = FaultyMarket::default();
  let answers = [
    object("Query", [("ok", read(|_: &Root| 1))]),
    object(
      "Subscription",
      [(
        "ticks",
        source(|market: &FaultyMarket, _: &(), _| {
          let market = market.clone();
          pin(async move {
            market.live_sources.fetch_add(1, Ordering::Relaxed);
            let guard = LiveSource(Arc::clone(&market.live_sources));
            let events = stream::iter([1, 2, 3, 4]).map(move |n| {
              let _keep_alive = &guard;
              market.polled.lock().unwrap().push(n);
              Ok::<_, Failure>(Some(Tick { n }))
            });
            Ok::<_, Failure>(events)
          })
        }),
      )],
    ),
    object(
      "Tick",
      [(
        "n",
        now(|_: &FaultyMarket, tick: &Tick, _: &(), _| Ok::<_, Failure>(tick.n)),
      )],
    ),
  ]
  .into_iter()
  .collect::<Answers<FaultyMarket, K>>();

  let program = Program::new(answers.check(&schema(sub_sdl)).unwrap(), market.clone());
  let doc = program.prepare("subscription { ticks { n } }").unwrap();
  let responses: Vec<String> = doc
    .call(())
    .responses()
    .run()
    .map(Response::into_string)
    .collect();

  assert_eq!(
    responses,
    [
      r#"{"data":{"ticks":{"n":1}}}"#,
      r#"{"errors":[{"message":"internal error"}],"data":null}"#,
    ]
  );
  assert_eq!(
    market.live_sources.load(Ordering::Relaxed),
    0,
    "source stream must be cancelled/dropped after internal event error"
  );
  assert_eq!(
    *market.polled.lock().unwrap(),
    [1, 2],
    "source stream must not be polled past the failing event"
  );
}
