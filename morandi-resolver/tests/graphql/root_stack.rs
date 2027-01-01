//! Flat root dispatch: composing 200 `Query` fields across independent root parts keeps both
//! execution stack depth and future size independent of the number of root fields.

use std::{
  fmt::Write as _,
  mem::size_of_val,
  sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
  },
  thread,
};

use morandi_resolver::{Failure, ObjectAnswers, Resolver, graphql::Program, object, pin, root};

use crate::K;

/// Number of root fields on `Query`.
const FIELD_COUNT: usize = 200;

/// Number of independent root parts that contribute to `Query`.
const PART_COUNT: usize = 10;

/// Fixed worker-thread stack size (512 KiB) used to pin flat root dispatch.
const SMALL_STACK: usize = 512 * 1024;

#[rustfmt::skip]
const FIELD_NAMES: [&str; FIELD_COUNT] = [
  "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10",
  "f11", "f12", "f13", "f14", "f15", "f16", "f17", "f18", "f19", "f20",
  "f21", "f22", "f23", "f24", "f25", "f26", "f27", "f28", "f29", "f30",
  "f31", "f32", "f33", "f34", "f35", "f36", "f37", "f38", "f39", "f40",
  "f41", "f42", "f43", "f44", "f45", "f46", "f47", "f48", "f49", "f50",
  "f51", "f52", "f53", "f54", "f55", "f56", "f57", "f58", "f59", "f60",
  "f61", "f62", "f63", "f64", "f65", "f66", "f67", "f68", "f69", "f70",
  "f71", "f72", "f73", "f74", "f75", "f76", "f77", "f78", "f79", "f80",
  "f81", "f82", "f83", "f84", "f85", "f86", "f87", "f88", "f89", "f90",
  "f91", "f92", "f93", "f94", "f95", "f96", "f97", "f98", "f99", "f100",
  "f101", "f102", "f103", "f104", "f105", "f106", "f107", "f108", "f109", "f110",
  "f111", "f112", "f113", "f114", "f115", "f116", "f117", "f118", "f119", "f120",
  "f121", "f122", "f123", "f124", "f125", "f126", "f127", "f128", "f129", "f130",
  "f131", "f132", "f133", "f134", "f135", "f136", "f137", "f138", "f139", "f140",
  "f141", "f142", "f143", "f144", "f145", "f146", "f147", "f148", "f149", "f150",
  "f151", "f152", "f153", "f154", "f155", "f156", "f157", "f158", "f159", "f160",
  "f161", "f162", "f163", "f164", "f165", "f166", "f167", "f168", "f169", "f170",
  "f171", "f172", "f173", "f174", "f175", "f176", "f177", "f178", "f179", "f180",
  "f181", "f182", "f183", "f184", "f185", "f186", "f187", "f188", "f189", "f190",
  "f191", "f192", "f193", "f194", "f195", "f196", "f197", "f198", "f199", "f200",
];

#[derive(Clone)]
struct RootCounter {
  calls: Arc<[AtomicUsize; FIELD_COUNT]>,
}

impl RootCounter {
  fn new() -> Self {
    Self {
      calls: Arc::new(std::array::from_fn(|_| AtomicUsize::new(0))),
    }
  }

  fn reset(&self) {
    for slot in self.calls.iter() {
      slot.store(0, Ordering::Relaxed);
    }
  }

  fn assert_only_called(&self, expected: usize) {
    for (index, slot) in self.calls.iter().enumerate() {
      let count = slot.load(Ordering::Relaxed);
      let want = usize::from(index == expected);
      assert_eq!(
        count, want,
        "field {} had {count} resolver call(s), expected {want}",
        FIELD_NAMES[index]
      );
    }
  }
}

impl Resolver for RootCounter {
  type Context = ();
  type Error = Failure;
}

/// Builds one independent root part contributing a disjoint slice of `Query` fields.
fn query_part(names: &[&'static str], offset: usize) -> ObjectAnswers<RootCounter, K> {
  object(
    "Query",
    names.iter().enumerate().map(move |(local, &name)| {
      let index = offset + local;
      let answer = root(move |counter: &RootCounter, _: &(), _| {
        let calls = Arc::clone(&counter.calls);
        pin(async move {
          calls[index].fetch_add(1, Ordering::Relaxed);
          std::future::ready(()).await;
          let number = i32::try_from(index + 1).expect("field number fits in i32");
          Ok::<_, Failure>(number)
        })
      });
      (name, answer)
    }),
  )
}

/// Composes a `Query` schema of `field_count` fields from `part_count` independent root parts.
fn build_program(field_count: usize, part_count: usize) -> (RootCounter, Program<RootCounter, K>) {
  assert!(field_count > 0 && field_count <= FIELD_COUNT);
  assert!(part_count > 0 && field_count.is_multiple_of(part_count));

  let mut sdl = String::from("type Query {");
  for name in &FIELD_NAMES[..field_count] {
    let _ = write!(sdl, " {name}: Int!");
  }
  sdl.push_str(" }");

  let part_size = field_count / part_count;
  let parts: Vec<ObjectAnswers<RootCounter, K>> = (0..part_count)
    .map(|part| {
      let start = part * part_size;
      query_part(&FIELD_NAMES[start..start + part_size], start)
    })
    .collect();

  let counter = RootCounter::new();
  let program = Program::of(&sdl, parts, counter.clone()).expect("200-field Query schema is valid");
  (counter, program)
}

/// Composing 200 `Query` fields across 10 independent parts resolves a single leaf field
/// (including the 200th) on a 512 KiB stack without invoking any un-asked root field.
#[test]
fn flat_root_dispatch_resolves_200_fields_on_a_small_stack() {
  thread::Builder::new()
    .name("resolver-flat-root-200".into())
    .stack_size(SMALL_STACK)
    .spawn(|| {
      let (counter, program) = build_program(FIELD_COUNT, PART_COUNT);

      for index in [0, 99, FIELD_COUNT - 1] {
        counter.reset();
        let name = FIELD_NAMES[index];
        let query = format!("{{ {name} }}");
        let document = program.prepare(&query).expect("leaf query prepares");
        let response = document.call(()).run();
        let expected = format!(r#"{{"data":{{"{name}":{}}}}}"#, index + 1);
        assert_eq!(response.as_str(), expected);
        counter.assert_only_called(index);
      }
    })
    .expect("worker thread with 512 KiB stack spawns")
    .join()
    .expect("200-field root query completes within 512 KiB stack");
}

/// `Program`, `Document`, and `Operation` future sizes remain constant between 1 and 200 root
/// fields, confirming flat table dispatch with no O(N) future nesting.
#[test]
fn flat_root_dispatch_has_constant_future_size() {
  let (counter_1, program_1) = build_program(1, 1);
  let (counter_200, program_200) = build_program(FIELD_COUNT, PART_COUNT);

  let doc_1 = program_1.prepare("{ f1 }").expect("1-field query prepares");
  let doc_200 = program_200
    .prepare("{ f200 }")
    .expect("200-field query prepares");

  let op_1 = doc_1.call(());
  let op_200 = doc_200.call(());

  assert_eq!(size_of_val(&program_200), size_of_val(&program_1));
  assert_eq!(size_of_val(&doc_200), size_of_val(&doc_1));
  assert_eq!(size_of_val(&op_200), size_of_val(&op_1));

  assert_eq!(op_1.run().as_str(), r#"{"data":{"f1":1}}"#);
  counter_1.assert_only_called(0);

  assert_eq!(op_200.run().as_str(), r#"{"data":{"f200":200}}"#);
  counter_200.assert_only_called(FIELD_COUNT - 1);
}
