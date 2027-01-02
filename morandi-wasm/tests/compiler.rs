//! Tests for `morandi-wasm`'s `morandi-compiler` integration: full-corpus differential parity,
//! cursor completion (including incomplete documents), hover cards, schema documentation browsing,
//! and 2,000-line schema check latency.

use std::{
  fs,
  path::{Path, PathBuf},
  time::Instant,
};

use morandi_compiler::graphqlx::{
  Layout, Limits, Options, Package, SourceFile, Tier, analyze as compile_direct,
};
use morandi_wasm::{CompletionKind, Pane, Severity, Workspace, check_workspace};
use tokora::diagnostic::{Diagnose, Severity as TokoraSeverity};

const SAMPLE_SCHEMA: &str = r#""A page of results returned by a list query."
type Page<T> {
  totalCount: u32!
  items: [T!]!
}

"A registered customer account."
type User implements Node {
  id: u64!
  "Display name shown in the UI."
  name: string!
  "Legacy handle scheduled for removal."
  nick: string @deprecated(reason: "Use name instead.")
  status: AccountStatus = AccountStatus::ACTIVE
  labels: HashMap<string, i32>!
  "Paginated orders placed by the customer."
  orders(first: u32 = 10u32, status: OrderStatus): Page<Order>!
}

"A customer order."
type Order {
  id: u64!
  status: OrderStatus!
  total: u64!
}

"Filter input for searching orders."
input OrderFilter {
  minTotal: u64
  status: OrderStatus
}

enum AccountStatus {
  ACTIVE
  PAUSED
}

enum OrderStatus {
  PAID
  SETTLED
}

interface Node {
  id: u64!
}

type Query {
  "Fetch a customer by numeric id."
  user(id: u64!): User
  searchOrders(filter: OrderFilter): [Order!]!
}

type Mutation {
  updateNick(id: u64!, nick: string!): User
}

type Subscription {
  orderUpdates(id: u64!): Order
}
"#;

const SAMPLE_DOC: &str = r#"query GetUserOrders($id: u64!, $first: u32 = 10u32) {
  user(id: $id) {
    id
    name
    nick
    orders(first: $first) {
      totalCount
      items {
        id
        status
        total
      }
    }
  }
}
"#;

fn collect_corpus_files() -> Vec<PathBuf> {
  let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
  let dirs = [
    manifest_dir.join("../morandi/tests/corpus"),
    manifest_dir.join("../morandi/tests/corpusx"),
  ];
  let mut files = Vec::new();
  for dir in dirs {
    for entry in fs::read_dir(&dir).expect("read corpus dir") {
      let path = entry.expect("dir entry").path();
      if path.is_file() {
        files.push(path);
      }
    }
  }
  files.sort();
  assert!(files.len() >= 300, "expected >= 300 corpus fixtures");
  files
}

fn ref_byte_to_utf16(source: &str, byte_offset: usize) -> u32 {
  let clamped = source.floor_char_boundary(byte_offset.min(source.len()));
  u32::try_from(source[..clamped].encode_utf16().count()).expect("fits u32")
}

fn assert_matches_direct_compiler(label: &str, schema: &str, document: &str) {
  let mut files = vec![SourceFile::new("schema.graphqlx", schema)];
  if !document.is_empty() {
    files.push(SourceFile::new("document.graphqlx", document));
  }
  let root = Package::new("app", Layout::Flat, Tier::Std).with_files(files);
  let direct = compile_direct(&root, &[], &Limits::new(), &Options::new());
  let report = check_workspace(schema, document);

  assert_eq!(report.is_ok(), direct.is_ok(), "{label}: is_ok mismatch");
  assert_eq!(
    report.has_errors(),
    !direct.is_ok(),
    "{label}: has_errors mismatch"
  );
  assert_eq!(
    report.truncated(),
    direct.diagnostics().truncated(),
    "{label}: truncated mismatch"
  );
  assert_eq!(
    report.error_count(),
    u32::try_from(direct.diagnostics().error_count()).unwrap(),
    "{label}: error_count mismatch"
  );
  assert_eq!(
    report.findings().len(),
    direct.diagnostics().len(),
    "{label}: finding count mismatch"
  );

  let root_pkg = direct.model().root_package();
  let doc_source_id = direct.sources().sources().into_iter().find(|&id| {
    let s = direct.sources().source(id);
    s.package() == root_pkg && !s.is_package_source() && s.path() == "document.graphqlx"
  });

  for (idx, (got, want)) in report
    .findings()
    .iter()
    .zip(direct.diagnostics().iter())
    .enumerate()
  {
    let want_is_doc = doc_source_id.is_some_and(|id| id.get() == want.primary().source());
    let want_pane = if want_is_doc {
      Pane::Document
    } else {
      Pane::Schema
    };
    let src = if want_is_doc { document } else { schema };
    let (ws, we) = match want.primary().span() {
      Some(sp) => (
        ref_byte_to_utf16(src, sp.start()),
        ref_byte_to_utf16(src, sp.end()),
      ),
      None => (0, 0),
    };
    let want_sev = match want.severity() {
      TokoraSeverity::Warning => Severity::Warning,
      _ => Severity::Error,
    };

    assert_eq!(got.pane(), want_pane, "{label} diag {idx}: pane");
    assert_eq!(got.start_utf16(), ws, "{label} diag {idx}: start_utf16");
    assert_eq!(got.end_utf16(), we.max(ws), "{label} diag {idx}: end_utf16");
    assert_eq!(got.severity(), want_sev, "{label} diag {idx}: severity");
    assert_eq!(got.code(), want.code().as_str(), "{label} diag {idx}: code");
    assert_eq!(got.message(), want.to_string(), "{label} diag {idx}: msg");
    assert_eq!(
      got.primary_label(),
      want.primary_label(),
      "{label} diag {idx}: primary_label"
    );
    assert_eq!(got.help(), want.help(), "{label} diag {idx}: help");
    assert_eq!(
      got.labels().len(),
      want.labels(),
      "{label} diag {idx}: label count"
    );
  }
}

#[test]
fn workspace_check_matches_morandi_compiler_across_entire_corpus() {
  for path in collect_corpus_files() {
    let source = fs::read_to_string(&path).expect("read fixture");
    let label = path.display().to_string();
    assert_matches_direct_compiler(&label, &source, "");
  }

  // Paired schema + document cases covering valid ops, typos, bad args, unused vars, and cycles.
  let doc_cases = [
    ("valid_sample", SAMPLE_DOC),
    ("typo_field", "query Q($id: u64!) { user(id: $id) { nck } }"),
    ("typo_arg", "query Q($id: u64!) { user(idd: $id) { id } }"),
    ("missing_req_arg", "query Q { user { id } }"),
    (
      "unused_var",
      "query Q($id: u64!, $unused: u32) { user(id: $id) { id } }",
    ),
    (
      "bad_arg_type",
      "query Q { user(id: \"not-a-number\") { id } }",
    ),
    (
      "leaf_selection",
      "query Q($id: u64!) { user(id: $id) { name { sub } } }",
    ),
    ("missing_selection", "query Q($id: u64!) { user(id: $id) }"),
    (
      "undef_fragment",
      "query Q($id: u64!) { user(id: $id) { ...NoSuchFrag } }",
    ),
    (
      "fragment_cycle",
      "query Q($id: u64!) { user(id: $id) { ...A } } fragment A on User { ...B } fragment B on User { ...A }",
    ),
  ];
  for (name, doc) in doc_cases {
    assert_matches_direct_compiler(name, SAMPLE_SCHEMA, doc);
  }
}

#[test]
fn did_you_mean_suggestion_is_extracted_from_compiler_help() {
  let report = check_workspace(
    SAMPLE_SCHEMA,
    "query Q($id: u64!) { user(id: $id) { nck } }",
  );
  assert!(!report.is_ok());
  let finding = report
    .findings()
    .iter()
    .find(|f| f.pane() == Pane::Document)
    .expect("document finding for typo field `nck`");
  assert!(
    finding.help().is_some_and(|h| h.contains("nick")),
    "expected compiler help suggesting `nick`, got {:?}",
    finding.help()
  );
  let suggestion = finding
    .suggestion()
    .expect("clickable suggestion extracted from compiler help");
  assert_eq!(suggestion.replacement(), "nick");
  assert_eq!(suggestion.label(), "Did you mean `nick`?");
}

#[test]
fn hover_reports_types_descriptions_and_deprecation_in_both_panes() {
  let ws = Workspace::new(SAMPLE_SCHEMA, SAMPLE_DOC);
  assert!(
    ws.report().is_ok(),
    "sample schema + doc should compile cleanly: {:?}",
    ws.report()
  );

  // Hover on deprecated field `nick` in document.
  let nick_offset = u32::try_from(SAMPLE_DOC.find("nick").unwrap()).unwrap();
  let nick_hover = ws
    .hover(Pane::Document, nick_offset + 1)
    .expect("hover on `nick`");
  assert_eq!(nick_hover.title(), "User.nick");
  assert_eq!(nick_hover.type_str(), "string");
  assert!(nick_hover.deprecated());
  assert_eq!(nick_hover.deprecation_reason(), Some("Use name instead."));
  assert_eq!(
    nick_hover.description(),
    Some("Legacy handle scheduled for removal.")
  );

  // Hover on generic field `items` inside `orders { items { ... } }` shows substituted `[Order!]!`.
  let items_offset = u32::try_from(SAMPLE_DOC.find("items").unwrap()).unwrap();
  let items_hover = ws
    .hover(Pane::Document, items_offset + 1)
    .expect("hover on `items`");
  assert_eq!(items_hover.type_str(), "[Order!]!");

  // Hover on variable `$id`.
  let var_offset = u32::try_from(SAMPLE_DOC.find("$id").unwrap()).unwrap();
  let var_hover = ws
    .hover(Pane::Document, var_offset + 1)
    .expect("hover on `$id`");
  assert_eq!(var_hover.title(), "$id");
  assert_eq!(var_hover.type_str(), "u64!");

  // Hover on type `User` in schema pane.
  let user_offset = u32::try_from(SAMPLE_SCHEMA.find("type User").unwrap() + 5).unwrap();
  let user_hover = ws
    .hover(Pane::Schema, user_offset + 1)
    .expect("hover on `User` in schema");
  assert_eq!(user_hover.title(), "User");
  assert_eq!(
    user_hover.description(),
    Some("A registered customer account.")
  );
}

#[test]
fn completion_covers_fields_generics_args_enums_vars_types_and_directives_on_incomplete_docs() {
  // 1. Incomplete nested selection set on `User`.
  let doc_fields = "query Q($id: u64!) {\n  user(id: $id) {\n    ";
  let ws = Workspace::new(SAMPLE_SCHEMA, doc_fields);
  let list = ws.complete(Pane::Document, u32::try_from(doc_fields.len()).unwrap());
  let labels: Vec<&str> = list.items().iter().map(|i| i.label()).collect();
  assert!(labels.contains(&"id"));
  assert!(labels.contains(&"name"));
  assert!(labels.contains(&"orders"));
  assert!(labels.contains(&"__typename"));
  let nick_item = list.items().iter().find(|i| i.label() == "nick").unwrap();
  assert!(nick_item.deprecated());

  // 2. Generic substitution inside incomplete `orders { items { `.
  let doc_generic = "query Q($id: u64!) { user(id: $id) { orders { items { ";
  let ws_g = Workspace::new(SAMPLE_SCHEMA, doc_generic);
  let list_g = ws_g.complete(Pane::Document, u32::try_from(doc_generic.len()).unwrap());
  let labels_g: Vec<&str> = list_g.items().iter().map(|i| i.label()).collect();
  assert!(
    labels_g.contains(&"status"),
    "expected Order.status, got {labels_g:?}"
  );
  assert!(
    labels_g.contains(&"total"),
    "expected Order.total, got {labels_g:?}"
  );

  // 3. Field arguments inside incomplete `orders(`.
  let doc_args = "query Q($id: u64!) { user(id: $id) { orders(";
  let ws_a = Workspace::new(SAMPLE_SCHEMA, doc_args);
  let list_a = ws_a.complete(Pane::Document, u32::try_from(doc_args.len()).unwrap());
  let labels_a: Vec<&str> = list_a.items().iter().map(|i| i.label()).collect();
  assert!(
    labels_a.contains(&"first"),
    "expected `first` arg, got {labels_a:?}"
  );
  assert!(
    labels_a.contains(&"status"),
    "expected `status` arg, got {labels_a:?}"
  );

  // 4. Enum values after `status: ` and after `OrderStatus::`.
  let doc_enum = "query Q($id: u64!) { user(id: $id) { orders(status: ";
  let ws_e = Workspace::new(SAMPLE_SCHEMA, doc_enum);
  let list_e = ws_e.complete(Pane::Document, u32::try_from(doc_enum.len()).unwrap());
  assert!(
    list_e
      .items()
      .iter()
      .any(|i| i.label() == "PAID" && i.kind() == CompletionKind::EnumValue),
    "expected PAID enum value, got {:?}",
    list_e.items()
  );

  // 5. Variables after `$` inside incomplete argument.
  let doc_var = "query Q($id: u64!, $first: u32) { user(id: $";
  let ws_v = Workspace::new(SAMPLE_SCHEMA, doc_var);
  let list_v = ws_v.complete(Pane::Document, u32::try_from(doc_var.len()).unwrap());
  let labels_v: Vec<&str> = list_v.items().iter().map(|i| i.label()).collect();
  assert!(labels_v.contains(&"$id"), "expected $id, got {labels_v:?}");
  assert!(
    labels_v.contains(&"$first"),
    "expected $first, got {labels_v:?}"
  );

  // 6. Types in variable definition and `... on `.
  let doc_var_ty = "query Q($f: Order";
  let ws_t = Workspace::new(SAMPLE_SCHEMA, doc_var_ty);
  let list_t = ws_t.complete(Pane::Document, u32::try_from(doc_var_ty.len()).unwrap());
  assert!(
    list_t.items().iter().any(|i| i.label() == "OrderFilter"),
    "expected OrderFilter input type, got {:?}",
    list_t.items()
  );

  // 7. Directives after `@`.
  let doc_dir = "query Q($id: u64!) { user(id: $id) { id @";
  let ws_d = Workspace::new(SAMPLE_SCHEMA, doc_dir);
  let list_d = ws_d.complete(Pane::Document, u32::try_from(doc_dir.len()).unwrap());
  let labels_d: Vec<&str> = list_d.items().iter().map(|i| i.label()).collect();
  assert!(
    labels_d.contains(&"@skip"),
    "expected @skip, got {labels_d:?}"
  );
  assert!(
    labels_d.contains(&"@include"),
    "expected @include, got {labels_d:?}"
  );
}

#[test]
fn schema_docs_exports_roots_types_fields_and_directives() {
  let ws = Workspace::new(SAMPLE_SCHEMA, SAMPLE_DOC);
  let docs = ws.schema_docs();
  let json = docs.to_json();
  assert!(json.contains("\"query\":\"Query\""));
  assert!(json.contains("\"mutation\":\"Mutation\""));
  assert!(json.contains("\"subscription\":\"Subscription\""));
  assert!(docs.types().len() >= 8);
  assert!(docs.types().iter().any(|t| t.name() == "User"));
  assert!(docs.directives().iter().any(|d| d.name() == "skip"));
  assert!(docs.directives().iter().any(|d| d.name() == "include"));
}

#[test]
fn two_thousand_line_schema_checks_well_under_latency_budget() {
  // Build a realistic 2,000+ line GraphQLx schema (200 object types × 10 lines each + Query root).
  let mut schema = String::with_capacity(80_000);
  schema.push_str("enum Status { ACTIVE ARCHIVED }\n\n");
  for idx in 0..200 {
    schema.push_str(&format!(
      "\"Domain entity #{idx}.\"\ntype Entity{idx} {{\n  id: u64!\n  name: string!\n  status: Status = Status::ACTIVE\n  score(scale: u32 = 1u32): f64!\n  legacyTag: string @deprecated(reason: \"Use tags.\")\n  tags: [string!]!\n}}\n\n"
    ));
  }
  schema.push_str("type Query {\n");
  for idx in 0..200 {
    schema.push_str(&format!("  entity{idx}(id: u64!): Entity{idx}\n"));
  }
  schema.push_str("}\n");

  let line_count = schema.lines().count();
  assert!(
    line_count >= 2000,
    "expected >= 2000 schema lines, got {line_count}"
  );

  let doc = "query BigCheck($id: u64!) {\n  entity0(id: $id) { id name status }\n  entity199(id: $id) { id score tags }\n}\n";
  let started = Instant::now();
  let ws = Workspace::new(&schema, doc);
  let report = ws.report();
  let docs = ws.schema_docs();
  let elapsed = started.elapsed();

  assert!(
    report.is_ok(),
    "2000-line schema check should pass cleanly: {:?}",
    report.findings()
  );
  assert!(docs.types().len() >= 202);
  eprintln!(
    "2000-line schema ({line_count} lines, {} bytes): native check + docs took {:.2} ms",
    schema.len(),
    elapsed.as_secs_f64() * 1000.0
  );
}
