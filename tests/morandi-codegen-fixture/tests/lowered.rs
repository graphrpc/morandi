//! The `lowered` tree: its items under serde in the JSON of a lowered GraphQLx schema.

use std::collections::{BTreeMap, HashMap};

use morandi_codegen_fixture::{
  lowered::app::{
    AliasDefaults, Blob, BlobFilter, BlobHit, BlobPatch, BlobPick, BothIndex, Bounded, Filter,
    HashIndex, Hit, Indexes, Opts, Patch, Pick, QueryFindArgs, Record, ReprWide, ScoredValue,
    TreeIndex,
  },
  lowered_deserialize::app as de_only,
  lowered_native::app as native_only,
  lowered_root::app as generic_root,
  lowered_serialize::app as ser_only,
};
use morandi_compiler::graphqlx::{
  Layout, Limits, Lowering, Options, Package, SourceFile, Tier, analyze,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{from_str, to_string};

/// What `json` reads as, written again.
fn read<T: Serialize + DeserializeOwned>(json: &str) -> String {
  let value: T = from_str(json).unwrap_or_else(|error| panic!("{json}: {error}"));
  to_string(&value).unwrap_or_else(|error| panic!("{json}: {error}"))
}

/// Why `json` is not read as a `T`.
fn refused<T: DeserializeOwned>(json: &str) -> String {
  match from_str::<T>(json) {
    Ok(_) => panic!("{json} was read"),
    Err(error) => error.to_string(),
  }
}

/// Asserts that `json` reads as a `T` that is written as `json`.
fn round<T: Serialize + DeserializeOwned>(json: &str) {
  assert_eq!(read::<T>(json), json);
}

#[test]
fn wide_integers_maps_and_sets_round_trip_full_and_with_missing_nullables() {
  round::<Record>(
    r#"{"a":"-9007199254740993","b":"18446744073709551615","c":["-170141183460469231731687303715884105728","170141183460469231731687303715884105727"],"d":["7",null],"e":42,"f":4294967295,"g":"99","ratio":1.5,"label":"ok","note":"hi","counts":[{"key":"x","value":1}],"byId":[{"key":"2","value":["-3","4"]}],"nested":[{"key":"outer","value":[{"key":"inner","value":"5"}]}],"wideSet":["8"],"textSet":["tag"]}"#,
  );

  // Nullable fields (`b`, `d`, `note`, `byId`) missing on input read as `None` and write as `null`.
  let missing = r#"{"a":"1","c":["2"],"e":3,"f":4,"g":"5","ratio":1.5,"label":"ok","counts":[],"nested":[],"wideSet":[],"textSet":[]}"#;
  let nulls = r#"{"a":"1","b":null,"c":["2"],"d":null,"e":3,"f":4,"g":"5","ratio":1.5,"label":"ok","note":null,"counts":[],"byId":null,"nested":[],"wideSet":[],"textSet":[]}"#;
  assert_eq!(read::<Record>(missing), nulls);
  round::<Record>(nulls);

  // Bare numbers for wide integers and duplicate map keys are refused.
  refused::<Record>(
    r#"{"a":1,"c":["2"],"e":3,"f":4,"g":"5","ratio":1.5,"label":"ok","counts":[],"nested":[],"wideSet":[],"textSet":[]}"#,
  );
  refused::<Record>(
    r#"{"a":"1","c":["2"],"e":3,"f":4,"g":"5","ratio":1.5,"label":"ok","counts":[{"key":"x","value":1},{"key":"x","value":2}],"nested":[],"wideSet":[],"textSet":[]}"#,
  );
  // A missing non-null field with a form is still refused.
  assert!(
    refused::<Record>(
      r#"{"c":["2"],"e":3,"f":4,"g":"5","ratio":1.5,"label":"ok","counts":[],"nested":[],"wideSet":[],"textSet":[]}"#
    )
    .contains("`a`")
  );
}

#[test]
fn an_inputs_defaults_work_left_out_and_given() {
  assert_eq!(
    read::<Opts>("{}"),
    r#"{"first":"10","max":"5","plain":1,"by":null,"note":null}"#
  );
  round::<Opts>(
    r#"{"first":"-7","max":"42","plain":3,"by":[{"key":"a","value":"9"}],"note":"hi"}"#,
  );
  round::<Opts>(r#"{"first":"10","max":null,"plain":1,"by":null,"note":null}"#);
  refused::<Opts>(r#"{"first":null}"#);
  refused::<Opts>(r#"{"first":10}"#);
}

#[test]
fn a_default_the_item_cannot_hold_stays_required() {
  assert!(refused::<Bounded<i32>>(r#"{"plain":null}"#).contains("`l`"));
  assert!(refused::<Bounded<i32>>(r#"{"l":null}"#).contains("`plain`"));
  round::<Bounded<i32>>(r#"{"l":null,"plain":null}"#);
  round::<Bounded<i32>>(r#"{"l":[{"key":"1","value":2}],"plain":[3]}"#);
}

#[test]
fn a_presence_tells_absent_from_null_with_a_form() {
  round::<Patch>("{}");
  round::<Patch>(r#"{"limit":null,"bio":null}"#);
  round::<Patch>(r#"{"limit":"7","bio":"a"}"#);
  round::<Patch>(r#"{"limit":"7"}"#);
  round::<Patch>(r#"{"bio":"a"}"#);
  refused::<Patch>(r#"{"limit":7}"#);
}

#[test]
fn a_one_of_and_an_input_union_write_wide_integers_as_strings() {
  round::<Pick>(r#"{"id":"7"}"#);
  round::<Pick>(r#"{"name":"a"}"#);
  refused::<Pick>(r#"{"id":7}"#);

  round::<Filter>(r#"{"u64":"7"}"#);
  round::<Filter>(r#"{"byName":{"name":"a"}}"#);
  refused::<Filter>(r#"{"u64":7}"#);
}

#[test]
fn a_fields_arguments_struct_uses_the_lowered_form() {
  assert_eq!(
    read::<QueryFindArgs>(r#"{"id":"7"}"#),
    r#"{"id":"7","first":"10","by":null}"#
  );
  round::<QueryFindArgs>(r#"{"id":"7","first":"-2","by":[{"key":"k","value":"9"}]}"#);
  assert!(refused::<QueryFindArgs>("{}").contains("`id`"));
  refused::<QueryFindArgs>(r#"{"id":7}"#);
}

#[test]
fn a_map_keyed_by_an_integer_reads_back_inside_a_union_and_interface() {
  round::<Hit>(
    r#"{"__typename":"Scores","scores":[{"key":1,"value":2}],"wide":"170141183460469231731687303715884105727"}"#,
  );
  round::<Hit>(r#"{"__typename":"Note","text":"ok"}"#);
  round::<ScoredValue>(
    r#"{"__typename":"Scores","scores":[{"key":1,"value":2}],"wide":"-170141183460469231731687303715884105728"}"#,
  );
}

#[test]
fn generic_map_types_compile_and_round_trip_for_both_and_each_derive_alone() {
  round::<HashIndex<i32>>(r#"{"m":[{"key":1,"value":2}]}"#);
  round::<TreeIndex<i32>>(r#"{"m":[{"key":1,"value":2},{"key":3,"value":4}]}"#);
  round::<BothIndex<Option<i32>>>(r#"{"m":[{"key":1,"value":2}],"k":3}"#);
  round::<BothIndex<Option<i32>>>(r#"{"m":[{"key":1,"value":2}],"k":null}"#);
  round::<Indexes>(
    r#"{"hash":{"m":[{"key":1,"value":2}]},"tree":{"m":[{"key":3,"value":4}]},"both":{"m":[{"key":5,"value":6}],"k":7}}"#,
  );

  let ser_hash = ser_only::HashIndex::new(HashMap::from([(1_i32, 2_i32)]));
  assert_eq!(
    to_string(&ser_hash).unwrap(),
    r#"{"m":[{"key":1,"value":2}]}"#
  );
  let ser_tree = ser_only::TreeIndex::new(BTreeMap::from([(1_i32, 2_i32), (3_i32, 4_i32)]));
  assert_eq!(
    to_string(&ser_tree).unwrap(),
    r#"{"m":[{"key":1,"value":2},{"key":3,"value":4}]}"#
  );

  let de_hash: de_only::HashIndex<i32> = from_str(r#"{"m":[{"key":1,"value":2}]}"#).unwrap();
  assert_eq!(de_hash.m().get(&1), Some(&2));
  let de_tree: de_only::TreeIndex<i32> =
    from_str(r#"{"m":[{"key":1,"value":2},{"key":3,"value":4}]}"#).unwrap();
  assert_eq!(de_tree.m().get(&3), Some(&4));
}

#[test]
fn repr_writes_itself_while_unrouted_fields_use_lowered_form() {
  // Without `@repr`, `plainU64`, `plainBytes`, and `plainMap` use the lowered form; every `@repr`
  // field writes itself by its own serde, including when naming the same Rust type.
  let full = r#"{"plainU64":"7","plainBytes":"/w==","plainMap":[{"key":"2","value":"/w=="}],"sameU64":7,"sameI64Opt":-9,"sameU128":340282366920938463463374607431768211455,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11,12],"sameMap":{"2":[255]},"otherCustom":42,"otherBytes":[255],"otherInt":99}"#;
  round::<ReprWide>(full);

  let lowered: ReprWide = from_str(full).unwrap();
  assert_eq!(lowered.plain_u64(), 7);
  assert_eq!(lowered.plain_bytes(), &[0xff]);
  assert_eq!(
    lowered.plain_map().get(&2).map(packvec::Bytes::as_slice),
    Some(&[0xff][..])
  );
  let alias_ref: &::core::num::NonZeroU64 = lowered.same_non_zero_alias();
  assert_eq!(alias_ref.get(), 6);
  assert_eq!(lowered.same_non_zero_comma().get(), 8);
  assert_eq!(lowered.same_bytes(), &[0xff]);
  assert_eq!(lowered.same_vec_u64(), &[11, 12]);
  assert_eq!(
    lowered.same_map().get(&2).map(packvec::Bytes::as_slice),
    Some(&[0xff][..])
  );
  assert_eq!(lowered.other_bytes(), &[0xff]);

  // Nullable `@repr` field missing on input reads as `None` and writes `null`.
  assert_eq!(
    read::<ReprWide>(
      r#"{"plainU64":"7","plainBytes":"/w==","plainMap":[],"sameU64":7,"sameU128":1,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11],"sameMap":{},"otherCustom":42,"otherBytes":[255],"otherInt":99}"#
    ),
    r#"{"plainU64":"7","plainBytes":"/w==","plainMap":[],"sameU64":7,"sameI64Opt":null,"sameU128":1,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11],"sameMap":{},"otherCustom":42,"otherBytes":[255],"otherInt":99}"#
  );

  // Unrouted fields refuse native JSON; `@repr` fields refuse lowered JSON where their own serde
  // expects numbers/arrays/objects.
  refused::<ReprWide>(
    r#"{"plainU64":7,"plainBytes":"/w==","plainMap":[],"sameU64":7,"sameI64Opt":-9,"sameU128":1,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11],"sameMap":{},"otherCustom":42,"otherBytes":[255],"otherInt":99}"#,
  );
  refused::<ReprWide>(
    r#"{"plainU64":"7","plainBytes":[255],"plainMap":[],"sameU64":7,"sameI64Opt":-9,"sameU128":1,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11],"sameMap":{},"otherCustom":42,"otherBytes":[255],"otherInt":99}"#,
  );
  refused::<ReprWide>(
    r#"{"plainU64":"7","plainBytes":"/w==","plainMap":{"2":[255]},"sameU64":7,"sameI64Opt":-9,"sameU128":1,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11],"sameMap":{},"otherCustom":42,"otherBytes":[255],"otherInt":99}"#,
  );
  refused::<ReprWide>(
    r#"{"plainU64":"7","plainBytes":"/w==","plainMap":[],"sameU64":"7","sameI64Opt":-9,"sameU128":1,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11],"sameMap":{},"otherCustom":42,"otherBytes":[255],"otherInt":99}"#,
  );
  refused::<ReprWide>(
    r#"{"plainU64":"7","plainBytes":"/w==","plainMap":[],"sameU64":7,"sameI64Opt":-9,"sameU128":1,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11],"sameMap":[{"key":"2","value":"/w=="}],"otherCustom":42,"otherBytes":[255],"otherInt":99}"#,
  );

  // With `lowered_form` off, every field uses native JSON and preserves native getter types.
  let native_json = r#"{"plainU64":7,"plainBytes":[255],"plainMap":{"2":[255]},"sameU64":7,"sameI64Opt":-9,"sameU128":1,"sameNonZero":5,"sameNonZeroAlias":6,"sameNonZeroComma":8,"sameBytes":[255],"sameVecU64":[11,12],"sameMap":{"2":[255]},"otherCustom":42,"otherBytes":[255],"otherInt":99}"#;
  round::<native_only::ReprWide>(native_json);
  let native: native_only::ReprWide = from_str(native_json).unwrap();
  let native_alias_ref: &::core::num::NonZeroU64 = native.same_non_zero_alias();
  assert_eq!(native_alias_ref.get(), 6);
  assert_eq!(native.same_non_zero_comma().get(), 8);
  assert_eq!(native.same_bytes(), &[0xff]);
  assert_eq!(native.same_vec_u64(), &[11, 12]);
  assert_eq!(
    native.same_map().get(&2).map(packvec::Bytes::as_slice),
    Some(&[0xff][..])
  );
  assert_eq!(native.other_bytes(), &[0xff]);
}

#[test]
fn bytes_uses_base64_in_fields_lists_maps_and_unions_matching_compiler() {
  let blob_json = r#"{"raw":"/w==","opt":"ABA=","list":["","ABCD"],"byId":[{"key":1,"value":"/w=="}],"nested":[{"key":"7","value":["","ABA="]}]}"#;
  round::<Blob>(blob_json);
  let blob: Blob = from_str(blob_json).unwrap();
  assert_eq!(blob.raw(), &[0xff]);
  assert_eq!(blob.opt(), Some(&[0x00, 0x10][..]));
  assert_eq!(blob.list().len(), 2);
  assert_eq!(blob.list()[0].as_slice(), b"");
  assert_eq!(blob.list()[1].as_slice(), &[0x00, 0x10, 0x83]);
  assert_eq!(
    blob.by_id().get(&1).map(packvec::Bytes::as_slice),
    Some(&[0xff][..])
  );
  assert_eq!(
    blob.nested().get(&7).map(|list| list[1].as_slice()),
    Some(&[0x00, 0x10][..])
  );

  // Nullable bytes field missing on input reads as `None` and writes `null`.
  let missing_opt = r#"{"raw":"","list":[],"byId":[],"nested":[]}"#;
  let null_opt = r#"{"raw":"","opt":null,"list":[],"byId":[],"nested":[]}"#;
  assert_eq!(read::<Blob>(missing_opt), null_opt);

  // Presence, oneOf, input union, and object union all use Base64.
  round::<BlobPatch>("{}");
  round::<BlobPatch>(r#"{"raw":null}"#);
  round::<BlobPatch>(r#"{"raw":"/w=="}"#);
  round::<BlobPick>(r#"{"raw":"/w=="}"#);
  round::<BlobPick>(r#"{"name":"a"}"#);
  round::<BlobFilter>(r#"{"bytes":"/w=="}"#);
  round::<BlobFilter>(r#"{"byName":{"name":"a"}}"#);
  round::<BlobHit>(
    r#"{"__typename":"Blob","raw":"/w==","opt":null,"list":["ABA="],"byId":[{"key":1,"value":"ABCD"}],"nested":[]}"#,
  );

  // Raw byte arrays and malformed Base64 are refused.
  refused::<Blob>(r#"{"raw":[255],"opt":null,"list":[],"byId":[],"nested":[]}"#);
  refused::<Blob>(r#"{"raw":"/w","opt":null,"list":[],"byId":[],"nested":[]}"#);
  refused::<BlobPick>(r#"{"raw":[255]}"#);
  refused::<BlobFilter>(r#"{"bytes":[255]}"#);

  // Hold the generated Base64 JSON against the compiler's own lowering of the same byte strings.
  let all_bytes: Vec<u8> = (0u8..=255).collect();
  let samples: &[(&str, &[u8])] = &[
    ("empty", &[]),
    ("zero", &[0x00]),
    ("ff", &[0xff]),
    ("one_ascii", b"f"),
    ("two_bytes", &[0x00, 0x10]),
    ("two_high", &[0xfb, 0xff]),
    ("three_bytes", &[0x00, 0x10, 0x83]),
    ("three_high", &[0xfb, 0xff, 0xbf]),
    ("phrase", b"hello world!"),
    ("all", &all_bytes),
  ];
  let mut schema = String::from("input Samples {\n");
  for &(name, bytes) in samples {
    schema.push_str(&format!("  {name}: bytes! = ["));
    for (index, &byte) in bytes.iter().enumerate() {
      if index > 0 {
        schema.push_str(", ");
      }
      schema.push_str(&byte.to_string());
    }
    schema.push_str("]\n");
  }
  schema.push_str("}\ntype Query { s(x: Samples): Int }\n");

  let root = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("schema.graphqlx", schema.as_str())]);
  let analysis = analyze(&root, &[], &Limits::new(), &Options::new());
  assert!(
    analysis.diagnostics().is_empty(),
    "{:#?}",
    analysis.diagnostics()
  );
  let lowered = Lowering::new().lower(&analysis).expect("schema lowers");
  let sdl = lowered.sdl();

  for &(name, bytes) in samples {
    let prefix = format!("  {name}: Bytes! = ");
    let compiler_literal = sdl
      .lines()
      .find_map(|line| line.strip_prefix(&prefix))
      .unwrap_or_else(|| panic!("missing `{name}` in lowered SDL:\n{sdl}"));
    let expected_b64: String = from_str(compiler_literal).expect("valid quoted Base64");
    let blob = Blob::new(
      packvec::Bytes::from(bytes.to_vec()),
      vec![packvec::Bytes::from(bytes.to_vec())],
      HashMap::from([(1_i32, packvec::Bytes::from(bytes.to_vec()))]),
      HashMap::from([(7_u64, vec![packvec::Bytes::from(bytes.to_vec())])]),
    );
    let written = to_string(&blob).unwrap();
    let expected_json = format!(
      r#"{{"raw":{compiler_literal},"opt":null,"list":[{compiler_literal}],"byId":[{{"key":1,"value":{compiler_literal}}}],"nested":[{{"key":"7","value":[{compiler_literal}]}}]}}"#
    );
    assert_eq!(written, expected_json, "{name} ({expected_b64})");
    let back: Blob = from_str(&written).unwrap();
    assert_eq!(back.raw(), bytes, "{name}");
    assert_eq!(back.list()[0].as_slice(), bytes, "{name}");
  }
}

#[test]
fn generic_root_with_plain_arg_and_generic_interface_round_trip_in_lowered_json() {
  round::<generic_root::Page<i32>>(r#"{"n":7,"wide":"9"}"#);
  refused::<generic_root::Page<i32>>(r#"{"n":7,"wide":9}"#);

  round::<generic_root::NodeU64NonNullValue>(r#"{"__typename":"Item","id":"9"}"#);
  refused::<generic_root::NodeU64NonNullValue>(r#"{"__typename":"Item","id":9}"#);

  // Schema `@repr(for: HashMap, type: "BTreeMap")` keeps lowered entries, while a position-level
  // `@repr` writes itself as a JSON object.
  let routed_json = r#"{"entries":[{"key":"2","value":"/w=="}],"positionRepr":{"2":[255]}}"#;
  round::<generic_root::RoutedMap>(routed_json);
  let routed: generic_root::RoutedMap = from_str(routed_json).unwrap();
  let entries: &BTreeMap<u64, packvec::Bytes> = routed.entries();
  assert_eq!(
    entries.get(&2).map(packvec::Bytes::as_slice),
    Some(&[0xff][..])
  );
  refused::<generic_root::RoutedMap>(r#"{"entries":{"2":[255]},"positionRepr":{"2":[255]}}"#);
  refused::<generic_root::RoutedMap>(
    r#"{"entries":[{"key":"2","value":"/w=="}],"positionRepr":[{"key":"2","value":"/w=="}]}"#,
  );

  // Generic scalars routed via `@extern` or `schema @repr(for: ..)` use their own serde as fields,
  // in lists, and at the operation root (`Page<Ref<u64!>!>`).
  round::<generic_root::Page<morandi_codegen_fixture::Ref<u64>>>(r#"{"n":7,"wide":"9"}"#);
  refused::<generic_root::Page<morandi_codegen_fixture::Ref<u64>>>(r#"{"n":"7","wide":"9"}"#);
  round::<generic_root::RoutedScalar>(r#"{"direct":7,"list":[[1,2]],"schemaRouted":9}"#);
  refused::<generic_root::RoutedScalar>(r#"{"direct":"7","list":[[1,2]],"schemaRouted":9}"#);
}

#[test]
fn alias_type_parameter_defaults_round_trip_in_lowered_json() {
  let lowered_json = r#"{"ids":["1","2"],"counts":[{"key":"a","value":"3"}],"users":[{"key":"7","value":{"name":"ada"}}]}"#;
  round::<AliasDefaults>(lowered_json);

  let parsed: AliasDefaults = from_str(lowered_json).unwrap();
  assert_eq!(parsed.ids(), &[1_u64, 2_u64]);
  assert_eq!(parsed.counts().get("a"), Some(&3_u64));
  assert_eq!(
    parsed.users().get(&7_u64).map(|user| user.name()),
    Some("ada")
  );

  // Bare numbers and object maps are refused in lowered form.
  refused::<AliasDefaults>(
    r#"{"ids":[1,2],"counts":[{"key":"a","value":"3"}],"users":[{"key":"7","value":{"name":"ada"}}]}"#,
  );
  refused::<AliasDefaults>(
    r#"{"ids":["1","2"],"counts":{"a":"3"},"users":[{"key":"7","value":{"name":"ada"}}]}"#,
  );
  refused::<AliasDefaults>(
    r#"{"ids":["1","2"],"counts":[{"key":"a","value":3}],"users":[{"key":"7","value":{"name":"ada"}}]}"#,
  );
  refused::<AliasDefaults>(
    r#"{"ids":["1","2"],"counts":[{"key":"a","value":"3"}],"users":[{"key":7,"value":{"name":"ada"}}]}"#,
  );

  // With `lowered_form` off, the same aliases read and write native JSON.
  round::<native_only::AliasDefaults>(
    r#"{"ids":[1,2],"counts":{"a":3},"users":{"7":{"name":"ada"}}}"#,
  );
}
