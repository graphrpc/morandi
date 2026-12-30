use quote::ToTokens;
use morandi_compiler::graphqlx::{DefId, MemberId, Model, Namespace, schema};
use syn::{ImplItem, ImplItemFn, Item};
use tokora::diagnostic::{Diagnose, Severity};
use vitrina_codegen::{Family, MapRow, SetRow, VecKey};

use crate::{
  Accessor, CodegenOptions, DiagnosticKind, Shape,
  names::methods,
  test_support::{analyze, analyze_with_base, begin, every_accessor, generate},
};

fn waive_query_root() -> CodegenOptions {
  every_accessor().with_waived([schema::MISSING_QUERY_ROOT_OPERATION_TYPE])
}

/// The same, asking for no accessor.
fn waive_no_accessor() -> CodegenOptions {
  CodegenOptions::new().with_waived([schema::MISSING_QUERY_ROOT_OPERATION_TYPE])
}

fn def_id(model: &Model, canonical: &str) -> DefId {
  model
    .lookup(Namespace::Type, canonical)
    .unwrap_or_else(|| panic!("no type `{canonical}`"))
}

fn field_id(model: &Model, owner: &str, name: &str) -> MemberId {
  let def = model.def(def_id(model, owner));
  def
    .fields()
    .into_iter()
    .chain(def.input_fields())
    .find(|&id| model.member(id).name() == name)
    .unwrap_or_else(|| panic!("no field `{owner}.{name}`"))
}

#[test]
fn a_plain_field_that_is_not_default_has_no_clear_without_or_take() {
  let analysis = analyze(&[(
    "schema.graphqlx",
    "type Inner { x: Int }\n\
     type Query {\n\
       nz: NonZeroU32!\n\
       inner: Inner!\n\
       count: Int!\n\
       name: String!\n\
     }\n",
  )]);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let (tables, reported) = begin(&analysis, &every_accessor());
  assert!(reported.is_empty(), "{reported:#?}");
  let model = analysis.model();
  let claims = tables.claims();

  for name in ["nz", "inner"] {
    let plan = claims.plan(field_id(model, "^::app::Query", name)).unwrap();
    assert!(plan.has(Family::Get), "{name}");
    assert!(plan.has(Family::Set), "{name}");
    assert!(plan.has(Family::With), "{name}");
    assert!(plan.has(Family::Update), "{name}");
    assert!(!plan.has(Family::Clear), "{name}");
    assert!(!plan.has(Family::Without), "{name}");
    assert!(!plan.has(Family::Take), "{name}");
  }

  for name in ["count", "name"] {
    let plan = claims.plan(field_id(model, "^::app::Query", name)).unwrap();
    assert!(plan.has(Family::Clear), "{name}");
    assert!(plan.has(Family::Without), "{name}");
    assert!(plan.has(Family::Take), "{name}");
  }
}

#[test]
fn a_bool_field_toggles_and_an_optional_bool_does_not() {
  let analysis = analyze(&[(
    "schema.graphqlx",
    "type Flags { active: Boolean!  maybe: Boolean }\n",
  )]);
  let (tables, reported) = begin(&analysis, &waive_query_root());
  assert!(reported.is_empty(), "{reported:#?}");
  let model = analysis.model();
  let claims = tables.claims();

  let active = claims
    .plan(field_id(model, "^::app::Flags", "active"))
    .unwrap();
  assert!(active.has(Family::Toggle));
  assert!(active.has(Family::SetIf));
  assert!(active.has(Family::WithIf));
  assert!(!active.has(Family::MaybeSet));
  assert!(!active.has(Family::MaybeWith));

  let maybe = claims
    .plan(field_id(model, "^::app::Flags", "maybe"))
    .unwrap();
  assert!(!maybe.has(Family::Toggle));
  assert!(!maybe.has(Family::SetIf));
  assert!(!maybe.has(Family::WithIf));
  assert!(maybe.has(Family::MaybeSet));
  assert!(maybe.has(Family::MaybeWith));
}

#[test]
fn a_vec_field_has_every_row_and_the_seven_reads() {
  let options = waive_query_root();
  let analysis = analyze_with_base(
    &[(
      "schema.graphqlx",
      "use ^::codegen::rust\n\
       type Post {\n\
         tags: [String!]! @rust(item: \"tag\")\n\
         labels: [String!]!\n\
       }\n",
    )],
    &options,
  );
  let (tables, reported) = begin(&analysis, &options);
  assert!(reported.is_empty(), "{reported:#?}");
  let model = analysis.model();
  let claims = tables.claims();

  let tags_id = field_id(model, "^::app::Post", "tags");
  let tags = claims.plan(tags_id).unwrap();
  assert!(tags.has(Family::With));
  assert!(tags.has(Family::Clear));
  assert!(tags.has(Family::Without));
  assert!(tags.has(Family::Take));
  for key in VecKey::ALL {
    assert!(tags.has(Family::Vec(key)), "tags missing {key:?}");
  }
  let singular = tags.singular().map(|s| s.to_string());
  assert_eq!(singular.as_deref(), Some("tag"));
  assert_eq!(
    methods::field_method_name("tags", Family::Vec(VecKey::Push), Some("tag")).as_deref(),
    Some("push_tag")
  );
  assert_eq!(
    methods::field_method_name("tags", Family::Vec(VecKey::With), Some("tag")).as_deref(),
    Some("with_tag")
  );
  assert_eq!(
    methods::field_method_name("tags", Family::With, Some("tag")).as_deref(),
    Some("with_tags")
  );
  assert_eq!(
    methods::field_method_name("tags", Family::Vec(VecKey::Len), Some("tag")).as_deref(),
    Some("tags_len")
  );
  assert_eq!(
    methods::field_method_name("tags", Family::Vec(VecKey::At), Some("tag")).as_deref(),
    Some("tag_at")
  );
  assert_eq!(
    methods::field_method_name("tags", Family::Vec(VecKey::Contains), Some("tag")).as_deref(),
    Some("contains_tag")
  );
  assert_eq!(
    methods::field_method_name("tags", Family::Vec(VecKey::Iter), Some("tag")).as_deref(),
    Some("tags_iter")
  );

  // Without `@rust(item:)`, `VecKey::With` is absent while the `with` family itself stays on.
  let labels = claims
    .plan(field_id(model, "^::app::Post", "labels"))
    .unwrap();
  assert!(labels.has(Family::With));
  assert!(!labels.has(Family::Vec(VecKey::With)));
  for key in VecKey::ALL {
    if key != VecKey::With {
      assert!(labels.has(Family::Vec(key)), "labels missing {key:?}");
    }
  }
}

#[test]
fn const_goes_where_vitrina_allows_it() {
  let analysis = analyze(&[(
    "schema.graphqlx",
    "type Sample {\n\
       n: Int!\n\
       flag: Boolean!\n\
       optN: Int\n\
       optStr: String\n\
       xs: [Int!]!\n\
     }\n",
  )]);
  let (tables, reported) = begin(&analysis, &waive_query_root());
  assert!(reported.is_empty(), "{reported:#?}");
  let model = analysis.model();
  let claims = tables.claims();

  let n = claims.plan(field_id(model, "^::app::Sample", "n")).unwrap();
  for family in [
    Family::Get,
    Family::Mut,
    Family::Ref,
    Family::RefMut,
    Family::Set,
    Family::With,
  ] {
    assert!(n.is_const(family), "Int! {family:?} should be const");
  }
  for family in [
    Family::Clear,
    Family::Without,
    Family::Update,
    Family::Take,
    Family::Into,
  ] {
    assert!(!n.is_const(family), "Int! {family:?} must not be const");
  }

  let flag = claims
    .plan(field_id(model, "^::app::Sample", "flag"))
    .unwrap();
  for family in [Family::Toggle, Family::SetIf, Family::WithIf] {
    assert!(flag.is_const(family), "Boolean! {family:?} should be const");
  }

  let opt_n = claims
    .plan(field_id(model, "^::app::Sample", "optN"))
    .unwrap();
  for family in [
    Family::Get,
    Family::Mut,
    Family::Ref,
    Family::RefMut,
    Family::Set,
    Family::With,
    Family::Clear,
    Family::Without,
    Family::MaybeSet,
    Family::MaybeWith,
  ] {
    assert!(opt_n.is_const(family), "Int {family:?} should be const");
  }
  for family in [Family::Update, Family::Take, Family::Into] {
    assert!(!opt_n.is_const(family), "Int {family:?} must not be const");
  }

  let opt_str = claims
    .plan(field_id(model, "^::app::Sample", "optStr"))
    .unwrap();
  assert!(!opt_str.is_const(Family::Get));
  assert!(opt_str.is_const(Family::Mut));
  assert!(opt_str.is_const(Family::Ref));
  assert!(opt_str.is_const(Family::RefMut));
  for family in [
    Family::Set,
    Family::With,
    Family::Clear,
    Family::Without,
    Family::MaybeSet,
    Family::MaybeWith,
  ] {
    assert!(
      !opt_str.is_const(family),
      "String {family:?} must not be const"
    );
  }

  let xs = claims
    .plan(field_id(model, "^::app::Sample", "xs"))
    .unwrap();
  assert!(xs.is_const(Family::Get));
  assert!(xs.is_const(Family::Mut));
  assert!(!xs.is_const(Family::Set));
  assert!(!xs.is_const(Family::Vec(VecKey::Push)));
}

fn app_methods(file: &syn::File, struct_name: &str) -> Vec<ImplItemFn> {
  let items = file
    .items
    .iter()
    .find_map(|item| match item {
      Item::Mod(m) if m.ident == "app" => m.content.as_ref().map(|(_, items)| items.as_slice()),
      _ => None,
    })
    .expect("`pub mod app`");
  items
    .iter()
    .filter_map(|item| match item {
      Item::Impl(imp) if imp.trait_.is_none() => {
        let self_ty = imp.self_ty.to_token_stream().to_string().replace(' ', "");
        let matches = self_ty == struct_name
          || self_ty
            .strip_prefix(struct_name)
            .is_some_and(|rest| rest.starts_with('<'));
        matches.then(|| {
          imp.items.iter().filter_map(|m| match m {
            ImplItem::Fn(f) => Some(f.clone()),
            _ => None,
          })
        })
      }
      _ => None,
    })
    .flatten()
    .collect()
}

fn compact_predicates(func: &ImplItemFn) -> Vec<String> {
  func
    .sig
    .generics
    .where_clause
    .as_ref()
    .map(|wc| {
      wc.predicates
        .iter()
        .map(|p| p.to_token_stream().to_string().replace(' ', ""))
        .collect()
    })
    .unwrap_or_default()
}

#[test]
fn a_non_null_map_is_map_shaped_with_stated_types() {
  let options = waive_query_root();
  let analysis = analyze_with_base(
    &[(
      "schema.graphqlx",
      "use ^::codegen::rust\n\
       type Doc {\n\
         scores: HashMap<string, Int>! @rust(item: \"score\")\n\
       }\n",
    )],
    &options,
  );
  let (tables, reported) = begin(&analysis, &options);
  assert!(reported.is_empty(), "{reported:#?}");
  let model = analysis.model();
  let scores_id = field_id(model, "^::app::Doc", "scores");

  let Shape::Map { key, value } = tables.field_type(scores_id).unwrap().shape() else {
    panic!("expected Shape::Map");
  };
  assert_eq!(
    key
      .as_ref()
      .unwrap()
      .to_token_stream()
      .to_string()
      .replace(' ', ""),
    "::packvec::Utf8Bytes"
  );
  assert_eq!(
    value
      .as_ref()
      .unwrap()
      .to_token_stream()
      .to_string()
      .replace(' ', ""),
    "::core::option::Option<::core::primitive::i32>"
  );

  let plan = tables.claims().plan(scores_id).unwrap();
  for &row in MapRow::ALL {
    assert!(plan.has(Family::Map(row)), "missing {row:?}");
    assert!(
      !plan.is_const(Family::Map(row)),
      "{row:?} must not be const"
    );
  }
  for family in [Family::Clear, Family::Without, Family::Take] {
    assert!(plan.has(family), "missing {family:?}");
    assert!(!plan.is_const(family), "{family:?} must not be const");
  }

  let output = generate(&analysis, &options);
  let file = syn::parse_file(output.file().expect("emits file")).expect("output parses");
  let methods = app_methods(&file, "Doc");
  let find = |name: &str| {
    methods
      .iter()
      .find(|f| f.sig.ident == name)
      .unwrap_or_else(|| panic!("missing method `{name}`"))
  };
  for name in [
    "insert_score",
    "get_score",
    "get_score_mut",
    "contains_score",
    "remove_score",
    "with_score",
    "scores_extend",
    "scores_retain",
    "scores_len",
    "scores_is_empty",
    "take_scores",
    "clear_scores",
    "without_scores",
  ] {
    assert!(
      find(name).sig.constness.is_none(),
      "`{name}` must not be const"
    );
  }
}

#[test]
fn a_non_null_set_is_members_shaped() {
  let options = waive_query_root();
  let analysis = analyze_with_base(
    &[(
      "schema.graphqlx",
      "use ^::codegen::rust\n\
       type Doc {\n\
         tags: BTreeSet<string>! @rust(item: \"tag\")\n\
         flags: HashSet<string>!\n\
       }\n",
    )],
    &options,
  );
  let (tables, reported) = begin(&analysis, &options);
  assert!(reported.is_empty(), "{reported:#?}");
  let model = analysis.model();
  let tags_id = field_id(model, "^::app::Doc", "tags");
  let flags_id = field_id(model, "^::app::Doc", "flags");

  let Shape::Set { member } = tables.field_type(tags_id).unwrap().shape() else {
    panic!("expected Shape::Set");
  };
  assert_eq!(
    member
      .as_ref()
      .unwrap()
      .to_token_stream()
      .to_string()
      .replace(' ', ""),
    "::packvec::Utf8Bytes"
  );

  let tags_plan = tables.claims().plan(tags_id).unwrap();
  for &row in SetRow::ALL {
    assert!(tags_plan.has(Family::Members(row)), "tags missing {row:?}");
    assert!(!tags_plan.is_const(Family::Members(row)));
  }

  let flags_plan = tables.claims().plan(flags_id).unwrap();
  assert!(flags_plan.has(Family::With));
  assert!(!flags_plan.has(Family::Members(SetRow::With)));
  for &row in SetRow::ALL {
    if row != SetRow::With {
      assert!(
        flags_plan.has(Family::Members(row)),
        "flags missing {row:?}"
      );
    }
  }

  let output = generate(&analysis, &options);
  let file = syn::parse_file(output.file().expect("emits file")).expect("output parses");
  let methods = app_methods(&file, "Doc");
  let names: Vec<String> = methods.iter().map(|f| f.sig.ident.to_string()).collect();
  for expected in [
    "insert_tag",
    "contains_tag",
    "remove_tag",
    "with_tag",
    "tags_extend",
    "tags_retain",
    "tags_len",
    "tags_is_empty",
    "take_tags",
    "flags_insert",
    "flags_contains",
    "flags_remove",
    "flags_extend",
    "flags_retain",
    "flags_len",
    "flags_is_empty",
    "with_flags",
  ] {
    assert!(
      names.iter().any(|n| n == expected),
      "missing `{expected}` in {names:?}"
    );
  }
}

#[test]
fn a_nullable_map_or_set_is_option_shaped() {
  let analysis = analyze(&[(
    "schema.graphqlx",
    "type Doc {\n\
       scores: HashMap<string, Int>\n\
       tags: BTreeSet<string>\n\
     }\n",
  )]);
  let options = waive_query_root();
  let (tables, reported) = begin(&analysis, &options);
  assert!(reported.is_empty(), "{reported:#?}");
  let model = analysis.model();
  for name in ["scores", "tags"] {
    let id = field_id(model, "^::app::Doc", name);
    assert!(
      matches!(tables.field_type(id).unwrap().shape(), Shape::Option { .. }),
      "{name} should be Option-shaped"
    );
    let plan = tables.claims().plan(id).unwrap();
    assert!(plan.has(Family::MaybeSet), "{name}");
    assert!(plan.has(Family::MaybeWith), "{name}");
    assert!(
      plan
        .enabled()
        .iter()
        .all(|&(f, _)| !matches!(f, Family::Map(_) | Family::Members(_))),
      "{name} must not have map/members rows"
    );
  }
  let output = generate(&analysis, &options);
  let file = syn::parse_file(output.file().expect("emits file")).expect("output parses");
  let names: Vec<String> = app_methods(&file, "Doc")
    .into_iter()
    .map(|f| f.sig.ident.to_string())
    .collect();
  for absent in ["scores_insert", "scores_len", "tags_insert", "tags_len"] {
    assert!(!names.iter().any(|n| n == absent), "unexpected `{absent}`");
  }
}

#[test]
fn an_extern_map_with_no_recorded_collection_is_plain() {
  let analysis = analyze(&[(
    "schema.graphqlx",
    "scalar CustomMap<K, V> @map @extern(lang: \"rust\", type: \"custom::Map\")\n\
     scalar CustomSet<T> @set @extern(lang: \"rust\", type: \"custom::Set\")\n\
     type Doc {\n\
       m: CustomMap<string, Int>!\n\
       s: CustomSet<string>!\n\
     }\n",
  )]);
  let options = waive_query_root();
  let (tables, reported) = begin(&analysis, &options);
  assert!(reported.is_empty(), "{reported:#?}");
  let model = analysis.model();
  for name in ["m", "s"] {
    let id = field_id(model, "^::app::Doc", name);
    assert_eq!(tables.field_type(id).unwrap().shape(), &Shape::Plain);
    let plan = tables.claims().plan(id).unwrap();
    assert!(
      plan
        .enabled()
        .iter()
        .all(|&(f, _)| !matches!(f, Family::Map(_) | Family::Members(_)))
    );
  }
  let output = generate(&analysis, &options);
  let file = syn::parse_file(output.file().expect("emits file")).expect("output parses");
  let names: Vec<String> = app_methods(&file, "Doc")
    .into_iter()
    .map(|f| f.sig.ident.to_string())
    .collect();
  assert!(names.iter().any(|n| n == "m"));
  assert!(names.iter().any(|n| n == "s"));
  assert!(!names.iter().any(|n| n == "m_insert"));
  assert!(!names.iter().any(|n| n == "s_insert"));
}

#[test]
fn claims_include_the_tables_rows() {
  let options = waive_query_root();
  let analysis = analyze_with_base(
    &[(
      "schema.graphqlx",
      "use ^::codegen::rust\n\
       type Doc {\n\
         scores: HashMap<string, Int>! @rust(item: \"score\")\n\
         get_score: Int!\n\
         tags: BTreeSet<string>! @rust(item: \"tag\")\n\
         contains_tag: Boolean!\n\
       }\n",
    )],
    &options,
  );
  let (tables, reported) = begin(&analysis, &options);
  let model = analysis.model();
  let scores_plan = tables
    .claims()
    .plan(field_id(model, "^::app::Doc", "scores"))
    .unwrap();
  assert!(!scores_plan.has(Family::Map(MapRow::Get)));
  assert!(scores_plan.is_skipped(Family::Map(MapRow::Get)));
  assert!(scores_plan.has(Family::Map(MapRow::Insert)));

  let tags_plan = tables
    .claims()
    .plan(field_id(model, "^::app::Doc", "tags"))
    .unwrap();
  assert!(!tags_plan.has(Family::Members(SetRow::Contains)));
  assert!(tags_plan.is_skipped(Family::Members(SetRow::Contains)));
  assert!(tags_plan.has(Family::Members(SetRow::Insert)));

  // Phase 2 gives `get_score` and `contains_tag` to their field getters, dropping `scores`' `Get`
  // and `tags`' `Contains`. Phase 3 runs in member order, so `scores`' `GetMut` (`get_score_mut`)
  // claims that name before field `get_score`'s `Mut` family reaches it.
  let get_score_plan = tables
    .claims()
    .plan(field_id(model, "^::app::Doc", "get_score"))
    .unwrap();
  assert!(scores_plan.has(Family::Map(MapRow::GetMut)));
  assert!(!get_score_plan.has(Family::Mut));
  assert!(get_score_plan.is_skipped(Family::Mut));

  let dropped: Vec<_> = reported
    .iter()
    .filter(|d| d.code() == DiagnosticKind::MethodDropped.code())
    .collect();
  assert_eq!(dropped.len(), 3, "{reported:#?}");
  assert!(dropped.iter().all(|d| d.severity() == Severity::Warning));

  let output = generate(&analysis, &options);
  let file = syn::parse_file(output.file().expect("emits file")).expect("output parses");
  let names: Vec<String> = app_methods(&file, "Doc")
    .into_iter()
    .map(|f| f.sig.ident.to_string())
    .collect();
  assert_eq!(
    names.iter().filter(|n| n.as_str() == "get_score").count(),
    1
  );
  assert_eq!(
    names
      .iter()
      .filter(|n| n.as_str() == "contains_tag")
      .count(),
    1
  );
  assert!(names.iter().any(|n| n == "insert_score"));
  assert!(names.iter().any(|n| n == "insert_tag"));
}

#[test]
fn a_generic_maps_rows_bind_their_stated_types() {
  let analysis = analyze(&[(
    "schema.graphqlx",
    "type Index<K, V> where K: MapKey {\n\
       m: HashMap<K, V>!\n\
       s: BTreeSet<K>!\n\
       k: K\n\
     }\n",
  )]);
  let output = generate(&analysis, &waive_query_root());
  let file = syn::parse_file(output.file().expect("emits file")).expect("output parses");
  let methods = app_methods(&file, "Index");
  let find = |name: &str| {
    methods
      .iter()
      .find(|f| f.sig.ident == name)
      .unwrap_or_else(|| panic!("missing method `{name}`"))
  };

  let m_insert = compact_predicates(find("m_insert"));
  assert!(
    m_insert
      .iter()
      .any(|p| p == "::std::collections::HashMap<K::NonNull,V>:::vitrina::Mapping"),
    "m_insert missing Mapping predicate: {m_insert:#?}"
  );
  assert!(
    m_insert.iter().any(|p| {
      p == "::vitrina::__private::KeyCtx<Self>:::vitrina::__private::Witness<K::NonNull,Out=::vitrina::Key<::std::collections::HashMap<K::NonNull,V>>>"
    }),
    "m_insert missing Key witness predicate: {m_insert:#?}"
  );
  assert!(
    m_insert.iter().any(|p| {
      p == "::vitrina::__private::ValueCtx<Self>:::vitrina::__private::Witness<V,Out=::vitrina::Value<::std::collections::HashMap<K::NonNull,V>>>"
    }),
    "m_insert missing Value witness predicate: {m_insert:#?}"
  );

  let m_get = compact_predicates(find("m_get"));
  assert!(
    m_get
      .iter()
      .any(|p| p == "::std::collections::HashMap<K::NonNull,V>:::vitrina::MapLookup<__VitrinaI>"),
    "m_get missing MapLookup predicate: {m_get:#?}"
  );
  assert!(
    m_get.iter().any(|p| {
      p == "::vitrina::__private::ValueCtx<Self>:::vitrina::__private::Witness<V,Out=::vitrina::Value<::std::collections::HashMap<K::NonNull,V>>>"
    }),
    "m_get missing Value witness predicate: {m_get:#?}"
  );

  let s_insert = compact_predicates(find("s_insert"));
  assert!(
    s_insert
      .iter()
      .any(|p| p == "::std::collections::BTreeSet<K::NonNull>:::vitrina::Set"),
    "s_insert missing Set predicate: {s_insert:#?}"
  );
  assert!(
    s_insert.iter().any(|p| {
      p == "Self:::vitrina::__private::Witness<K::NonNull,Out=::vitrina::Member<::std::collections::BTreeSet<K::NonNull>>>"
    }),
    "s_insert missing Member witness predicate: {s_insert:#?}"
  );
}

#[test]
fn item_applies_to_a_non_null_list_map_or_set() {
  let options = waive_query_root();
  let analysis = analyze_with_base(
    &[(
      "schema.graphqlx",
      "use ^::codegen::rust\n\
       type Sample {\n\
         badPrim: Int! @rust(item: \"n\")\n\
         badOptList: [Int] @rust(item: \"n\")\n\
         okList: [Int]! @rust(item: \"n\")\n\
         okMap: HashMap<string, Int>! @rust(item: \"score\")\n\
         okSet: BTreeSet<string>! @rust(item: \"tag\")\n\
       }\n",
    )],
    &options,
  );
  let (_, reported) = begin(&analysis, &options);
  let misuse: Vec<_> = reported
    .iter()
    .filter(|d| d.code() == DiagnosticKind::RustMisuse.code())
    .collect();
  assert_eq!(misuse.len(), 2, "{reported:#?}");
}

#[test]
fn a_presence_field_has_the_methods_of_a_nullable_one() {
  let options = waive_query_root();
  let generated = |schema: &str| {
    let text = format!("use ^::codegen::rust\n{schema}\n");
    let analysis = analyze_with_base(&[("schema.graphqlx", &text)], &options);
    let output = generate(&analysis, &options);
    let file = output
      .file()
      .unwrap_or_else(|| panic!("{schema}: {:#?}", output.diagnostics()));
    let dropped = output
      .diagnostics()
      .iter()
      .filter(|diagnostic| diagnostic.code() == DiagnosticKind::MethodDropped.code())
      .count();
    (syn::parse_file(file).expect("valid Rust"), dropped)
  };
  // The methods a reader calls: vitrina's own helpers are no part of them.
  let names = |file: &syn::File, owner: &str| {
    app_methods(file, owner)
      .iter()
      .map(|method| method.sig.ident.to_string())
      .filter(|name| !name.starts_with("__"))
      .collect::<Vec<_>>()
  };

  for ty in ["Int", "String", "[Int!]", "Color", "Other"] {
    let (file, _) = generated(&format!(
      "enum Color {{ RED }}  input Other {{ y: Int }}  \
       input Asks {{ x: {ty} @rust(presence: true) }}  input Plain {{ x: {ty} }}"
    ));
    let (mut asks, mut plain) = (names(&file, "Asks"), names(&file, "Plain"));
    asks.sort();
    plain.sort();
    assert!(plain.iter().any(|name| name == "maybe_set_x"), "{plain:?}");
    assert_eq!(asks, plain, "{ty}");
  }

  // `set_x` is the getter of the second field, so the setter of the first is dropped. Its
  // `maybe_set_x`, an entry of the same family to vitrina, stays.
  let (file, dropped) = generated("input I { x: Int @rust(presence: true)  set_x: Int }");
  assert_eq!(dropped, 1);
  let methods = app_methods(&file, "I");
  let set_x: Vec<_> = methods
    .iter()
    .filter(|method| method.sig.ident == "set_x")
    .collect();
  assert_eq!(set_x.len(), 1);
  assert_eq!(
    set_x[0].sig.inputs.len(),
    1,
    "the getter takes `&self` alone"
  );
  assert!(
    methods
      .iter()
      .any(|method| method.sig.ident == "maybe_set_x")
  );
}

#[test]
fn a_field_of_a_defaultable_struct_can_be_cleared() {
  let opts = "enum Color { RED GREEN }\n\
              input Opts { limit: Int! = 10  color: Color! = RED  tags: [String!]! = [\"a\"] }\n";
  let three = ["clear_opts", "without_opts", "take_opts"];
  for (query, on, off) in [
    ("input Q { opts: Opts! = {}  after: String }\n", true, false),
    (
      "input Q { opts: Opts! @heap  after: String }\n",
      true,
      false,
    ),
    // An `Option`'s own methods, with the switch or without.
    ("input Q { opts: Opts  after: String }\n", true, true),
  ] {
    for (switch, expected) in [(true, on), (false, off)] {
      let options = waive_query_root().with_default_impls(switch);
      let analysis = analyze_with_base(&[("schema.graphqlx", &format!("{opts}{query}"))], &options);
      let output = generate(&analysis, &options);
      let file = output
        .file()
        .unwrap_or_else(|| panic!("no file: {:#?}", output.diagnostics()));
      for name in three {
        let method = format!("fn {name}(");
        assert_eq!(file.contains(&method), expected, "{query}{switch}: {name}");
      }
    }
  }
}

/// The public methods of `name` in the file that `text` and `options` make, in the file's order.
fn written_methods(text: &str, options: &CodegenOptions, name: &str) -> Vec<String> {
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], options);
  assert!(
    analysis
      .diagnostics()
      .iter()
      .all(|report| report.code() == schema::MISSING_QUERY_ROOT_OPERATION_TYPE),
    "{:#?}",
    analysis.diagnostics()
  );
  let output = generate(&analysis, options);
  assert!(
    output.diagnostics().is_empty(),
    "{:#?}",
    output.diagnostics()
  );
  methods_in(
    &syn::parse_file(output.file().expect("a file"))
      .expect("it parses")
      .items,
    name,
  )
}

/// The public methods of the inherent impls of `name` among `items` and the modules below.
fn methods_in(items: &[Item], name: &str) -> Vec<String> {
  let mut methods = Vec::new();
  for item in items {
    match item {
      Item::Mod(below) => {
        if let Some((_, items)) = &below.content {
          methods.extend(methods_in(items, name));
        }
      }
      Item::Impl(inherent) if inherent.trait_.is_none() => {
        let of = inherent.self_ty.to_token_stream().to_string();
        if of.split([':', ' ', '<']).any(|part| part == name) {
          methods.extend(inherent.items.iter().filter_map(|item| match item {
            ImplItem::Fn(method) if matches!(method.vis, syn::Visibility::Public(_)) => {
              Some(method.sig.ident.to_string())
            }
            _ => None,
          }));
        }
      }
      _ => {}
    }
  }
  methods
}

const EVERY_START: &str = "use ^::codegen::rust\n\
  input All {\n\
    given: Int!\n\
    listed: [Int!]!\n\
    empty: Int\n\
    five: Int! = 5\n\
    six: Int = 6\n\
    null: Int = null\n\
    absent: Int @rust(presence: true)\n\
    rust: Int @rust(default: \"Some(7)\")\n\
  }\n";

#[test]
fn a_type_has_what_makes_and_reads_every_value_and_no_more() {
  let mut methods = written_methods(EVERY_START, &waive_no_accessor(), "All");
  methods.sort();
  let mut expected = vec![String::from("new")];
  for field in [
    "given", "listed", "empty", "five", "six", "null", "absent", "rust",
  ] {
    expected.extend([String::from(field), format!("into_{field}")]);
  }
  for field in ["empty", "five", "six", "null", "absent", "rust"] {
    expected.push(format!("with_{field}"));
  }
  // `with_x` takes no null, and `new` starts these at something else than theirs.
  for field in ["six", "absent", "rust"] {
    expected.push(format!("maybe_with_{field}"));
  }
  expected.sort();
  assert_eq!(methods, expected);
}

#[test]
fn a_family_that_is_asked_for_is_written_and_no_other() {
  let plain = written_methods(EVERY_START, &waive_no_accessor(), "All");
  let every = Accessor::ALL
    .into_iter()
    .filter(|family| !matches!(family, Accessor::Unwrap | Accessor::TryUnwrap));
  let mut seen = plain.len();
  for family in every {
    let options = waive_no_accessor().with_accessors([family]);
    let asked = written_methods(EVERY_START, &options, "All");
    assert!(plain.iter().all(|method| asked.contains(method)));
    let has_use = !matches!(
      family,
      Accessor::Toggle | Accessor::SetIf | Accessor::WithIf | Accessor::Map | Accessor::Members
    );
    assert_eq!(asked.len() > plain.len(), has_use, "{family:?}: {asked:?}");
    seen += asked.len() - plain.len();
  }
  let all = written_methods(EVERY_START, &waive_query_root(), "All");
  assert_eq!(seen, all.len(), "each method is of one family");
}

#[test]
fn a_schema_asks_for_one_type_in_place_of_the_options() {
  let text = "use ^::codegen::rust\n\
    type A @rust(accessors: [\"set\", \"mut\"]) { x: Int! y(z: Int!): Int! }\n\
    type B @rust(accessors: []) { x: Int! }\n\
    type C { x: Int! }\n\
    union U @rust(accessors: [\"unwrap\"]) = A | B\n\
    union V = A | B\n";
  let options = waive_no_accessor()
    .with_accessors([Accessor::Take])
    .with_arguments(Some(crate::ArgumentOptions::new()));
  let methods = |name| written_methods(text, &options, name);
  assert_eq!(
    methods("A"),
    [
      "new", "x", "x_mut", "into_x", "set_x", "y", "y_mut", "into_y", "set_y"
    ]
  );
  assert_eq!(
    methods("AYArgs"),
    ["new", "z", "z_mut", "into_z", "set_z"],
    "the struct of a field's arguments is the type's"
  );
  assert_eq!(methods("B"), ["new", "x", "into_x"]);
  assert_eq!(methods("C"), ["new", "x", "into_x", "take_x"]);
  assert_eq!(
    methods("U"),
    [
      "is_a",
      "unwrap_a",
      "unwrap_a_ref",
      "unwrap_a_mut",
      "is_b",
      "unwrap_b",
      "unwrap_b_ref",
      "unwrap_b_mut"
    ]
  );
  assert_eq!(methods("V"), ["is_a", "is_b"]);
}

#[test]
fn a_word_that_names_no_family_and_a_place_that_has_none_are_refused() {
  let options = waive_no_accessor();
  for (text, message) in [
    (
      "type A @rust(accessors: [\"set\", \"get\"]) { x: Int! }",
      "`@rust(accessors:)` names no family of accessors: `get`",
    ),
    (
      "enum E @rust(accessors: [\"set\"]) { A }",
      "`@rust(accessors:)` does not apply here",
    ),
    (
      "type A { x: Int! @rust(accessors: [\"set\"]) }",
      "`@rust(accessors:)` does not apply here",
    ),
  ] {
    let text = format!("use ^::codegen::rust\n{text}\n");
    let analysis = analyze_with_base(&[("schema.graphqlx", &text)], &options);
    let output = generate(&analysis, &options);
    let reports: Vec<_> = output.diagnostics().iter().collect();
    let [report] = reports[..] else {
      panic!("{text}: {reports:#?}");
    };
    assert_eq!(report.code(), DiagnosticKind::RustMisuse.code(), "{text}");
    assert!(report.to_string().contains(message), "{text}: {report:?}");
  }
}

/// A literal that writes a null where `new` starts at it calls nothing for it.
#[test]
fn a_null_that_new_starts_at_is_left_to_it() {
  let options = waive_no_accessor();
  let text = "input P { a: Int b: Int = 1 c: Int = null }\n\
    input Q { p: P! = { a: null, b: null, c: null } }\n";
  let analysis = analyze(&[("schema.graphqlx", text)]);
  let output = generate(&analysis, &options);
  let file = output.file().expect("a file").replace([' ', '\n'], "");
  assert!(
    file.contains("P::new().maybe_with_b(::core::option::Option::None)"),
    "{file}"
  );
  assert!(!file.contains("maybe_with_a") && !file.contains("maybe_with_c"));
}

#[test]
fn dropped_needed_methods_get_stand_ins_on_example_input() {
  let text = "type Query { f(input: Example): Int }\n\
    input Example {\n\
      x: Int\n\
      withX: Boolean!\n\
      y: Int = 1\n\
      maybeWithY: Boolean!\n\
      new: Int!\n\
      intoNew: Boolean!\n\
    }\n";
  let options = CodegenOptions::new();
  let analysis = analyze(&[("schema.graphqlx", text)]);
  assert!(analysis.is_ok(), "{:#?}", analysis.diagnostics());
  let output = generate(&analysis, &options);
  let file = syn::parse_file(output.file().expect("emits file")).expect("parses");
  let mut methods = methods_in(&file.items, "Example");
  methods.sort();
  let mut expected = vec![
    "new",
    "x",
    "into_x",
    "set_x",
    "with_x",
    "into_with_x",
    "y",
    "into_y",
    "with_y",
    "maybe_set_y",
    "maybe_with_y",
    "into_maybe_with_y",
    "new_ref",
    "into_new",
    "into_into_new",
  ];
  expected.sort();
  assert_eq!(methods, expected);

  let warnings: Vec<String> = output
    .diagnostics()
    .iter()
    .map(|d| {
      assert_eq!(d.code(), DiagnosticKind::MethodDropped.code(), "{d}");
      assert_eq!(d.severity(), Severity::Warning, "{d}");
      d.to_string()
    })
    .collect();
  assert_eq!(warnings.len(), 4, "{warnings:#?}");
  assert!(
    warnings
      .iter()
      .any(|w| w.contains("`with_x`") && w.contains("`set_x`")),
    "{warnings:#?}"
  );
  assert!(
    warnings
      .iter()
      .any(|w| w.contains("`maybe_with_y`") && w.contains("`maybe_set_y`")),
    "{warnings:#?}"
  );
  assert!(
    warnings
      .iter()
      .any(|w| w.contains("`new`") && w.contains("`new_ref`")),
    "{warnings:#?}"
  );
  assert!(
    warnings
      .iter()
      .any(|w| w.contains("`into_new`") && !w.contains("in its place")),
    "{warnings:#?}"
  );
}

#[test]
fn each_needed_family_stand_in_works_alone() {
  let options = waive_no_accessor();
  for (schema, ty, dropped, stand_in, expected) in [
    (
      "input Row { x: Int  withX: Boolean! }",
      "Row",
      "with_x",
      "set_x",
      vec!["new", "x", "into_x", "set_x", "with_x", "into_with_x"],
    ),
    (
      "input Row { y: Int = 1  maybeWithY: Boolean! }",
      "Row",
      "maybe_with_y",
      "maybe_set_y",
      vec![
        "new",
        "y",
        "into_y",
        "with_y",
        "maybe_set_y",
        "maybe_with_y",
        "into_maybe_with_y",
      ],
    ),
    (
      "use ^::codegen::rust\ninput Row { y: Int @rust(presence: true)  maybeWithY: Boolean! }",
      "Row",
      "maybe_with_y",
      "maybe_set_y",
      vec![
        "new",
        "y",
        "into_y",
        "with_y",
        "maybe_set_y",
        "maybe_with_y",
        "into_maybe_with_y",
      ],
    ),
    (
      "input Row { new: Int! }",
      "Row",
      "new",
      "new_ref",
      vec!["new", "new_ref", "into_new"],
    ),
    (
      "input Row { new: Int }",
      "Row",
      "new",
      "new_ref",
      vec!["new", "new_ref", "into_new", "with_new"],
    ),
  ] {
    let analysis = analyze_with_base(&[("schema.graphqlx", schema)], &options);
    let output = generate(&analysis, &options);
    let file = syn::parse_file(
      output
        .file()
        .unwrap_or_else(|| panic!("{schema}: {:#?}", output.diagnostics())),
    )
    .expect("parses");
    let mut methods = methods_in(&file.items, ty);
    methods.sort();
    let mut expected: Vec<&str> = expected;
    expected.sort();
    assert_eq!(methods, expected, "{schema}");

    let reports: Vec<_> = output.diagnostics().iter().collect();
    let [report] = reports[..] else {
      panic!("{schema}: expected 1 warning, got {reports:#?}");
    };
    assert_eq!(report.code(), DiagnosticKind::MethodDropped.code());
    assert_eq!(report.severity(), Severity::Warning);
    let rendered = report.to_string();
    assert!(
      rendered.contains(&format!("`{dropped}`")) && rendered.contains(&format!("`{stand_in}`")),
      "{schema}: {rendered}"
    );
  }

  // An optional `with_x` on a parameter field is not needed, so dropping it neither adds `set_x`
  // nor errors when `set_x` is also taken.
  let with_only = waive_no_accessor().with_accessors([Accessor::With]);
  let analysis = analyze(&[(
    "schema.graphqlx",
    "input Row { x: Int!  withX: Boolean!  setX: Boolean! }",
  )]);
  let output = generate(&analysis, &with_only);
  assert!(output.file().is_some(), "{:#?}", output.diagnostics());
  assert!(
    output
      .diagnostics()
      .iter()
      .all(|d| d.severity() == Severity::Warning),
    "{:#?}",
    output.diagnostics()
  );
}

#[test]
fn taken_stand_in_is_an_error_at_the_member() {
  for options in [waive_no_accessor(), waive_query_root()] {
    for (schema, member_name, dropped, stand_in) in [
      (
        "input Row { x: Int  withX: Boolean!  setX: Boolean! }",
        "x",
        "with_x",
        "set_x",
      ),
      (
        "input Row { y: Int = 1  maybeWithY: Boolean!  maybeSetY: Boolean! }",
        "y",
        "maybe_with_y",
        "maybe_set_y",
      ),
      (
        "input Row { new: Int!  newRef: Boolean! }",
        "new",
        "new",
        "new_ref",
      ),
    ] {
      let analysis = analyze(&[("schema.graphqlx", schema)]);
      let output = generate(&analysis, &options);
      assert!(output.file().is_none(), "{schema}");
      let errors: Vec<_> = output
        .diagnostics()
        .iter()
        .filter(|d| d.severity() == Severity::Error)
        .collect();
      let [error] = errors[..] else {
        panic!(
          "{schema}: expected 1 error, got {:#?}",
          output.diagnostics()
        );
      };
      assert_eq!(error.code(), DiagnosticKind::NameCollision.code());
      assert_eq!(
        error.primary(),
        analysis
          .model()
          .member(field_id(analysis.model(), "^::app::Row", member_name))
          .location(),
        "{schema}"
      );
      let rendered = error.to_string();
      assert!(
        rendered.contains(&format!("`{dropped}`")) && rendered.contains(&format!("`{stand_in}`")),
        "{schema}: {rendered}"
      );
      assert!(
        error
          .help()
          .is_some_and(|help| help.contains("@rust(name:")),
        "{schema}: {rendered}"
      );
    }
  }
}

#[test]
fn stand_in_does_not_steal_from_an_asked_for_family() {
  // `flag_if` is declared before `flag`, and its dropped `with_flag_if` has stand-in
  // `set_flag_if`. Because `flag`'s asked-for `SetIf` (`set_flag_if`) claims in Phase 3 before
  // Phase 4 stand-ins, `flag` keeps `set_flag_if` and `flag_if` reports a `NameCollision` error.
  let options = waive_no_accessor().with_accessors([Accessor::SetIf]);
  let analysis = analyze(&[(
    "schema.graphqlx",
    "input Row { flag_if: Int  with_flag_if: Boolean!  flag: Boolean! }",
  )]);
  let (tables, reported) = begin(&analysis, &options);
  let model = analysis.model();
  let flag = tables
    .claims()
    .plan(field_id(model, "^::app::Row", "flag"))
    .unwrap();
  assert!(flag.has(Family::SetIf));

  let errors: Vec<_> = reported
    .iter()
    .filter(|d| d.severity() == Severity::Error)
    .collect();
  let [error] = errors[..] else {
    panic!("expected 1 error, got {reported:#?}");
  };
  assert_eq!(error.code(), DiagnosticKind::NameCollision.code());
  assert_eq!(
    error.primary(),
    model
      .member(field_id(model, "^::app::Row", "flag_if"))
      .location()
  );
  assert!(error.to_string().contains("`set_flag_if`"), "{error}");
}

#[test]
fn private_serde_default_name_is_reserved_only_when_written() {
  use crate::SerdeOptions;

  let serde_only = waive_no_accessor().with_serde(Some(SerdeOptions::new()));
  let serde_with_public = serde_only.clone().with_schema_defaults(true);

  // With serde + `schema_defaults`, serde calls public `default_x`, so `__default_x` is not
  // written and `y` keeps its getter `__default_x`.
  let text = "use ^::codegen::rust\n\
    input I { x: Int = 1  y: Int @rust(name: \"__default_x\") }\n";
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &serde_with_public);
  let output = generate(&analysis, &serde_with_public);
  assert!(
    output.diagnostics().is_empty(),
    "{:#?}",
    output.diagnostics()
  );
  let file = syn::parse_file(output.file().expect("emits file")).expect("parses");
  let methods = methods_in(&file.items, "I");
  assert!(methods.iter().any(|m| m == "default_x"), "{methods:?}");
  assert!(methods.iter().any(|m| m == "__default_x"), "{methods:?}");
  assert!(
    !methods.iter().any(|m| m == "__default_x_ref"),
    "{methods:?}"
  );

  // Without `schema_defaults`, serde writes private `__default_x`, so `y`'s getter is dropped
  // and receives the stand-in `__default_x_ref`.
  let analysis = analyze_with_base(&[("schema.graphqlx", text)], &serde_only);
  let output = generate(&analysis, &serde_only);
  let file = syn::parse_file(output.file().expect("emits file")).expect("parses");
  let methods = methods_in(&file.items, "I");
  assert!(!methods.iter().any(|m| m == "__default_x"), "{methods:?}");
  assert!(
    methods.iter().any(|m| m == "__default_x_ref"),
    "{methods:?}"
  );

  // With serde + `schema_defaults`, when `default_x` is taken by another field, serde falls back
  // to private `__default_x`, so `__default_x` is still reserved and `y` gets `__default_x_ref`.
  let taken = "use ^::codegen::rust\n\
    input Taken { x: Int = 1  default_x: Int  y: Int @rust(name: \"__default_x\") }\n";
  let analysis = analyze_with_base(&[("schema.graphqlx", taken)], &serde_with_public);
  let output = generate(&analysis, &serde_with_public);
  let file = syn::parse_file(output.file().expect("emits file")).expect("parses");
  let methods = methods_in(&file.items, "Taken");
  assert!(methods.iter().any(|m| m == "default_x"), "{methods:?}");
  assert!(
    methods.iter().any(|m| m == "__default_x_ref"),
    "{methods:?}"
  );
  assert!(!methods.iter().any(|m| m == "__default_x"), "{methods:?}");

  // A bare type parameter's schema default does not generate a serde default function, so
  // `__default_max` is not reserved even without `schema_defaults`.
  let bare_param = "use ^::codegen::rust\n\
    input Range<T = Int> { max: T = 10  other: Int @rust(name: \"__default_max\") }\n";
  let analysis = analyze_with_base(&[("schema.graphqlx", bare_param)], &serde_only);
  let output = generate(&analysis, &serde_only);
  assert!(
    output.diagnostics().is_empty(),
    "{:#?}",
    output.diagnostics()
  );
  let file = syn::parse_file(output.file().expect("emits file")).expect("parses");
  let methods = methods_in(&file.items, "Range");
  assert!(methods.iter().any(|m| m == "__default_max"), "{methods:?}");
}
