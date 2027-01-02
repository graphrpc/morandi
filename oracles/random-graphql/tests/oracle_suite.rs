//! Unit and integration tests for the seeded plain-GraphQL differential oracle.

use std::{collections::BTreeSet, path::PathBuf};

use morandi_random_oracle::{
  compare::{Mismatch, SpecOpenDifference, compare, compare_for_op, diff_ordered_json},
  generator::generate,
  model::{EngineOutcome, ErrorEntry, FaultKind, OpKind, PathSeg},
  morandi_runner::run_morandi,
  node_oracle::NodeOracle,
  ordered_json::OrderedJson,
  rng::Rng,
  shrink::{program_size, shrink, shrink_with},
};

fn oracle_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn rng_is_deterministic() {
  let mut a = Rng::new(42);
  let mut b = Rng::new(42);
  for _ in 0..100 {
    assert_eq!(a.next_u64(), b.next_u64());
  }
  let mut c = Rng::new(43);
  assert_ne!(Rng::new(42).next_u64(), c.next_u64());
}

#[test]
fn ordered_json_detects_key_order_differences() {
  let a = OrderedJson::parse(r#"{"z":1,"a":{"second":2,"first":3}}"#).expect("valid json");
  let b = OrderedJson::parse(r#"{"a":{"second":2,"first":3},"z":1}"#).expect("valid json");
  assert_ne!(a, b);
  let msg = diff_ordered_json(&a, &b, "$").expect("order difference must be reported");
  assert!(
    msg.contains("field order differs"),
    "expected field-order diagnostic, got: {msg}"
  );

  let c = OrderedJson::parse(r#"{"z":1,"a":{"first":3,"second":2}}"#).expect("valid json");
  assert_ne!(a, c);
  let nested = diff_ordered_json(&a, &c, "$").expect("nested order difference must be reported");
  assert!(
    nested.contains("field order differs at $.a"),
    "expected nested field-order diagnostic, got: {nested}"
  );
}

#[test]
fn compare_flags_validation_rule_mismatch() {
  let m = EngineOutcome::ValidationError {
    rules: vec!["5.3.1".to_owned()],
    details: vec![],
  };
  let j = EngineOutcome::ValidationError {
    rules: vec!["5.3.3".to_owned()],
    details: vec![],
  };
  let cmp = compare(&m, &j);
  assert!(matches!(
    cmp.mismatch,
    Some(Mismatch::ValidationRuleMismatch { .. })
  ));
}

#[test]
fn compare_flags_error_path_mismatch_and_notes_error_order() {
  let p1 = Some(vec![PathSeg::Field("a".to_owned()), PathSeg::Index(0)]);
  let p2 = Some(vec![PathSeg::Field("b".to_owned())]);
  let p3 = Some(vec![PathSeg::Field("a".to_owned()), PathSeg::Index(1)]);

  let m_same_multiset = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::parse(r#"{"a":[null],"b":null}"#).unwrap(),
    errors: vec![
      ErrorEntry {
        path: p1.clone(),
        message: "m1".to_owned(),
      },
      ErrorEntry {
        path: p2.clone(),
        message: "m2".to_owned(),
      },
    ],
  };
  let j_reordered = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::parse(r#"{"a":[null],"b":null}"#).unwrap(),
    errors: vec![
      ErrorEntry {
        path: p2,
        message: "different wording".to_owned(),
      },
      ErrorEntry {
        path: p1,
        message: "other wording".to_owned(),
      },
    ],
  };
  let ok = compare(&m_same_multiset, &j_reordered);
  assert!(ok.mismatch.is_none());
  assert!(
    ok.spec_open_notes
      .contains(&SpecOpenDifference::ErrorListOrder)
  );
  assert!(
    ok.spec_open_notes
      .contains(&SpecOpenDifference::ErrorMessageText)
  );

  let j_wrong_path = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::parse(r#"{"a":[null],"b":null}"#).unwrap(),
    errors: vec![
      ErrorEntry {
        path: p3,
        message: "wrong index".to_owned(),
      },
      ErrorEntry {
        path: Some(vec![PathSeg::Field("b".to_owned())]),
        message: "b".to_owned(),
      },
    ],
  };
  let bad = compare(&m_same_multiset, &j_wrong_path);
  assert!(matches!(
    bad.mismatch,
    Some(Mismatch::ErrorPathMismatch { .. })
  ));
}

#[test]
fn compare_enforces_surviving_parent_and_mutation_root_error_paths() {
  // Query with nulled root (`data: null`): concurrent error cancellation inside nulled root is
  // noted as `NulledSubtreeErrorCancellation` (§6.2.1 / §6.4.4).
  let m_null_root = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::Null,
    errors: vec![ErrorEntry {
      path: Some(vec![PathSeg::Field("boom".to_owned())]),
      message: "boom".to_owned(),
    }],
  };
  let j_null_root = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::Null,
    errors: vec![
      ErrorEntry {
        path: Some(vec![
          PathSeg::Field("other".to_owned()),
          PathSeg::Field("leaf".to_owned()),
        ]),
        message: "other".to_owned(),
      },
      ErrorEntry {
        path: Some(vec![PathSeg::Field("boom".to_owned())]),
        message: "boom".to_owned(),
      },
    ],
  };
  let query_cmp = compare_for_op(&m_null_root, &j_null_root, OpKind::Query);
  assert!(query_cmp.mismatch.is_none());
  assert!(
    query_cmp
      .spec_open_notes
      .contains(&SpecOpenDifference::NulledSubtreeErrorCancellation)
  );

  // On a Mutation (§6.2.2 serial root execution), root-level error differences MUST STILL FAIL!
  let mut_cmp = compare_for_op(&m_null_root, &j_null_root, OpKind::Mutation);
  assert!(matches!(
    mut_cmp.mismatch,
    Some(Mismatch::ErrorPathMismatch { .. })
  ));

  // If a surviving parent field (`{"ok": null}`) drops an error, Query MUST STILL FAIL!
  let m_missing = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::parse(r#"{"ok":null,"w6":null}"#).unwrap(),
    errors: vec![ErrorEntry {
      path: Some(vec![PathSeg::Field("w6".to_owned()), PathSeg::Index(0)]),
      message: "w6".to_owned(),
    }],
  };
  let j_present = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::parse(r#"{"ok":null,"w6":null}"#).unwrap(),
    errors: vec![
      ErrorEntry {
        path: Some(vec![PathSeg::Field("ok".to_owned())]),
        message: "ok".to_owned(),
      },
      ErrorEntry {
        path: Some(vec![PathSeg::Field("w6".to_owned()), PathSeg::Index(1)]),
        message: "w6".to_owned(),
      },
    ],
  };
  let surviving_bad = compare_for_op(&m_missing, &j_present, OpKind::Query);
  assert!(matches!(
    surviving_bad.mismatch,
    Some(Mismatch::ErrorPathMismatch { .. })
  ));
}

#[test]
fn compare_default_value_allows_graphql_whitespace_and_rejects_token_changes() {
  let m = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::parse(r#"{"inputFields":[{"defaultValue":"{note: \"fdef\"}"}]}"#).unwrap(),
    errors: vec![],
  };
  let j_ws = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::parse(r#"{"inputFields":[{"defaultValue":"{ note: \"fdef\" }"}]}"#).unwrap(),
    errors: vec![],
  };
  let ok = compare(&m, &j_ws);
  assert!(ok.mismatch.is_none());
  assert!(
    ok.spec_open_notes
      .contains(&SpecOpenDifference::IntrospectionDefaultValueWhitespace)
  );

  let j_diff = EngineOutcome::Execution {
    has_data: true,
    data: OrderedJson::parse(r#"{"inputFields":[{"defaultValue":"{ note: \"other\" }"}]}"#)
      .unwrap(),
    errors: vec![],
  };
  let bad = compare(&m, &j_diff);
  assert!(matches!(bad.mismatch, Some(Mismatch::DataMismatch { .. })));
}

#[test]
fn spec_open_table_lists_sections_for_every_entry() {
  for diff in SpecOpenDifference::ALL {
    assert!(
      diff.section().contains('§'),
      "{:?} must cite a GraphQL spec section",
      diff
    );
    assert!(!diff.name().is_empty());
    assert!(!diff.summary().is_empty());
  }
}

#[test]
fn generator_is_deterministic_and_covers_valid_mix_and_all_faults() {
  let a = generate(1337);
  let b = generate(1337);
  assert_eq!(a.schema_sdl, b.schema_sdl);
  assert_eq!(a.document, b.document);
  assert_eq!(a.variables_json, b.variables_json);
  assert_eq!(a.operation_kind, b.operation_kind);
  assert_eq!(a.operation_name, b.operation_name);
  assert_eq!(a.intended_fault, b.intended_fault);

  let mut valid_count = 0usize;
  let mut fault_count = 0usize;
  let mut seen_faults = BTreeSet::new();
  let mut seen_kinds = BTreeSet::new();
  let mut seen_fast_read = [false; 2];

  for seed in 0..1000 {
    let p = generate(seed);
    seen_fast_read[usize::from(p.use_fast_read)] = true;
    match p.operation_kind {
      OpKind::Query => {
        seen_kinds.insert("query");
      }
      OpKind::Mutation => {
        seen_kinds.insert("mutation");
      }
      OpKind::Subscription => {
        seen_kinds.insert("subscription");
      }
    }
    if let Some(f) = p.intended_fault {
      fault_count += 1;
      seen_faults.insert(f);
    } else {
      valid_count += 1;
    }
  }

  assert!(
    (620..=780).contains(&valid_count),
    "expected ~70% valid programs out of 1000, got {valid_count} valid / {fault_count} fault"
  );
  assert_eq!(
    seen_kinds.len(),
    3,
    "must generate query, mutation, and subscription"
  );
  assert_eq!(seen_fast_read, [true, true]);
  for &fault in FaultKind::ALL {
    assert!(
      seen_faults.contains(&fault),
      "fault kind {fault:?} never generated in 1000 seeds"
    );
  }
}

#[test]
fn shrink_with_reduces_bloated_sdl_and_arg_lists_cleanly() {
  let mut p = generate(1);
  p.schema_sdl = "\
enum Unused { A B }
input Choice @oneOf {
  byId: ID
  byCode: Int
}
type Query {
  ping: String
  echo(i: Int = 7, s: String, choice: Choice): String
}
"
  .to_owned();
  p.document = "query Q($v: Int = 2) {\n  ping\n  echo(choice: { byCode: $v })\n}".to_owned();
  p.variables_json = r#"{"unused":1}"#.to_owned();

  let synth_eval = |cand: &morandi_random_oracle::model::Program| {
    let m = run_morandi(cand);
    if matches!(
      m,
      EngineOutcome::SchemaError(_) | EngineOutcome::SyntaxError(_)
    ) {
      return Some((m.clone(), m));
    }
    let has_bug = cand.schema_sdl.contains("@oneOf")
      && cand.schema_sdl.contains("byCode: Int")
      && cand.document.contains("byCode: $v");
    let j = if has_bug {
      EngineOutcome::ValidationError {
        rules: vec!["5.8.5".to_owned()],
        details: vec![],
      }
    } else {
      m.clone()
    };
    Some((m, j))
  };

  let (m0, j0) = synth_eval(&p).unwrap();
  let mm0 = compare_for_op(&m0, &j0, p.operation_kind)
    .mismatch
    .expect("initial synthetic mismatch");
  let minimized = shrink_with(&p, m0, j0, mm0, synth_eval);

  assert!(
    program_size(&minimized.program) < program_size(&p),
    "shrinker must reduce program size"
  );
  assert!(!minimized.program.schema_sdl.contains("enum Unused"));
  assert!(!minimized.program.schema_sdl.contains("i: Int"));
  assert!(!minimized.program.schema_sdl.contains("byId: ID"));
  assert_eq!(minimized.program.variables_json, "{}");
  assert!(minimized.program.world.query.is_empty());
  assert!(minimized.program.world.objects.is_empty());
  assert!(!minimized.program.use_fast_read);
}

#[test]
fn morandi_and_graphql_js_agree_on_seeded_batch() {
  let dir = oracle_dir();
  assert!(
    dir.join("node_modules/graphql/package.json").exists(),
    "graphql@17.2.0 must be installed in {}; run `npm ci --ignore-scripts` there",
    dir.display()
  );

  let mut oracle = NodeOracle::spawn(&dir).expect("spawn graphql-js v17.2.0 worker");
  let mut executed = 0usize;
  let mut validated_only = 0usize;
  let mut rejected = 0usize;

  for seed in 0..200 {
    let program = generate(seed);
    let m = run_morandi(&program);
    let j = oracle.run(&program).expect("graphql-js execution");
    let cmp = compare_for_op(&m, &j, program.operation_kind);
    assert!(
      cmp.mismatch.is_none(),
      "seed={seed} mismatch: {:?}\nschema:\n{}\ndocument:\n{}\nvariables: {}\nmorandi: {m:?}\ngraphql-js: {j:?}",
      cmp.mismatch,
      program.schema_sdl,
      program.document,
      program.variables_json
    );
    match m {
      EngineOutcome::Execution { .. } => executed += 1,
      EngineOutcome::Valid => validated_only += 1,
      EngineOutcome::ValidationError { .. } => rejected += 1,
      other => panic!("seed={seed} unexpected outcome: {other:?}"),
    }
  }

  assert!(
    executed > 100,
    "expected >100 executed programs, got {executed}"
  );
  assert!(
    validated_only > 5,
    "expected >5 validate-only subscriptions, got {validated_only}"
  );
  assert!(
    rejected > 30,
    "expected >30 validation rejections, got {rejected}"
  );
}

#[test]
fn shrinker_handles_agreeing_seed_without_crashing() {
  let dir = oracle_dir();
  let mut oracle = NodeOracle::spawn(&dir).expect("spawn graphql-js v17.2.0 worker");
  let program = generate(7);
  let before = program_size(&program);
  assert!(before > 0);
  let m = run_morandi(&program);
  let j = oracle.run(&program).expect("graphql-js eval");
  let synthetic = Mismatch::StageMismatch {
    morandi_stage: "valid",
    js_stage: "syntax_error",
  };
  let out = shrink(&mut oracle, &program, m, j, synthetic);
  assert_eq!(out.program.seed, 7);
  assert_eq!(program_size(&out.program), before);
}
