//! Repeated names across `SchemaError` diagnostics share one allocation, measured rather than
//! asserted.
//!
//! # What is being claimed
//!
//! A schema refusal can produce up to a ceiling's worth of diagnostics (16,384 for
//! [`MAX_INTERFACE_IMPLEMENTATION_MISMATCHES`], [`MAX_MISSING_TRANSITIVE_INTERFACES`], and
//! [`MAX_MISSING_REQUIRED_INPUT_OBJECT_FIELDS`]) that all name the same long owner or subject. On
//! targets with pointer-width atomics, `SchemaBuilder` caches one shared `Arc<str>` per distinct
//! spelling so the allocation and peak live memory of the error list scale with the name's length
//! plus a constant per error, not with their product.
//!
//! Excluded from Miri: every test here measures allocator bytes across 16,384 diagnostics, which
//! is a cost property rather than a soundness question.
#![cfg(all(
  any(feature = "std", feature = "alloc"),
  feature = "graphql",
  not(miri)
))]
#![allow(missing_docs)]

use std::{
  alloc::{GlobalAlloc, Layout, System},
  cell::Cell,
  fmt::Write as _,
};

use morandi_compiler::schema::{
  MAX_INTERFACE_IMPLEMENTATION_MISMATCHES, MAX_MISSING_REQUIRED_INPUT_OBJECT_FIELDS, Schema,
  SchemaErrorKind, SchemaErrors,
};
use morandi_parser::graphql::syntactic::{self, type_system_document};

// ---------------------------------------------------------------------------------------------
// the counting allocator
// ---------------------------------------------------------------------------------------------

thread_local! {
  /// Total bytes requested on this thread.
  static BYTES: Cell<u64> = const { Cell::new(0) };
  /// Currently live bytes on this thread.
  static LIVE: Cell<i64> = const { Cell::new(0) };
  /// Peak live bytes observed during the active measurement on this thread.
  static PEAK: Cell<i64> = const { Cell::new(0) };
}

struct Counting;

/// Counts total requested bytes and tracks peak live bytes on the current thread while forwarding
/// every operation to the system allocator.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    record_alloc(layout.size());
    unsafe { System.alloc(layout) }
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    record_alloc(layout.size());
    unsafe { System.alloc_zeroed(layout) }
  }

  unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
    record_realloc(layout.size(), new_size);
    unsafe { System.realloc(ptr, layout, new_size) }
  }

  unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
    record_dealloc(layout.size());
    unsafe { System.dealloc(ptr, layout) }
  }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn record_alloc(size: usize) {
  let _ = BYTES.try_with(|bytes| bytes.set(bytes.get() + size as u64));
  let _ = LIVE.try_with(|live| {
    let now = live.get() + size as i64;
    live.set(now);
    let _ = PEAK.try_with(|peak| {
      if now > peak.get() {
        peak.set(now);
      }
    });
  });
}

fn record_realloc(old_size: usize, new_size: usize) {
  let _ = BYTES.try_with(|bytes| bytes.set(bytes.get() + new_size.saturating_sub(old_size) as u64));
  let _ = LIVE.try_with(|live| {
    let now = live.get() + (new_size as i64 - old_size as i64);
    live.set(now);
    let _ = PEAK.try_with(|peak| {
      if now > peak.get() {
        peak.set(now);
      }
    });
  });
}

fn record_dealloc(size: usize) {
  let _ = LIVE.try_with(|live| live.set(live.get() - size as i64));
}

#[derive(Debug, Clone, Copy)]
struct Usage {
  total_bytes: u64,
  peak_live_bytes: u64,
}

/// Runs `body` and returns the total bytes requested and the peak live byte increase on this
/// thread.
fn measure<T>(body: impl FnOnce() -> T) -> (T, Usage) {
  let bytes_before = BYTES.with(Cell::get);
  let live_before = LIVE.with(Cell::get);
  PEAK.with(|peak| peak.set(live_before));
  let out = body();
  let total_bytes = BYTES.with(Cell::get) - bytes_before;
  let peak_live_bytes = (PEAK.with(Cell::get) - live_before).max(0) as u64;
  (
    out,
    Usage {
      total_bytes,
      peak_live_bytes,
    },
  )
}

fn build_refused(sdl: &str) -> (SchemaErrors, Usage) {
  let doc =
    syntactic::parse::<str, _>(type_system_document, sdl).expect("fixture SDL must parse cleanly");
  let (result, usage) = measure(|| Schema::build(&doc));
  let errors = result.expect_err("fixture schema must be refused");
  (errors, usage)
}

// ---------------------------------------------------------------------------------------------
// fixtures
// ---------------------------------------------------------------------------------------------

/// Length added to the repeated name in the long variant of each pair.
///
/// Repeating a 16 KiB name across 16,384 errors without sharing costs 256 MiB of live copies; with
/// sharing the long variant adds only a small constant multiple of `LONG_PAD`.
const LONG_PAD: usize = 16 * 1024;

/// A schema that trips [`MAX_MISSING_REQUIRED_INPUT_OBJECT_FIELDS`] with every diagnostic naming
/// the same input object as its `owner`.
fn omitted_input_fields_sdl(pad: usize) -> (String, String) {
  const REQUIRED_FIELDS: usize = 128;
  const LITERALS: usize = MAX_MISSING_REQUIRED_INPUT_OBJECT_FIELDS / REQUIRED_FIELDS + 1;

  let owner = format!("LongInput{}", "a".repeat(pad));
  let mut sdl = String::with_capacity(pad * 2 + 4096);
  let _ = writeln!(sdl, "input {owner} {{");
  for i in 0..REQUIRED_FIELDS {
    let _ = writeln!(sdl, "  r{i}: Int!");
  }
  sdl.push_str("}\n");
  let _ = writeln!(sdl, "directive @d(items: [{owner}!]) on OBJECT");
  sdl.push_str("type Query @d(items: [");
  for i in 0..LITERALS {
    if i > 0 {
      sdl.push(',');
    }
    sdl.push_str("{}");
  }
  sdl.push_str("]) { ok: Int }\n");
  (owner, sdl)
}

/// A schema that trips [`MAX_INTERFACE_IMPLEMENTATION_MISMATCHES`] with every diagnostic naming
/// the same missing field as its `subject`.
fn missing_interface_field_sdl(pad: usize) -> (String, String) {
  const INTERFACES: usize = 128;
  const OBJECTS: usize = MAX_INTERFACE_IMPLEMENTATION_MISMATCHES / INTERFACES + 1;

  let field = format!("longField{}", "f".repeat(pad));
  let mut sdl = String::with_capacity(INTERFACES * (pad + 32) + OBJECTS * 1024);
  for i in 0..INTERFACES {
    let _ = writeln!(sdl, "interface I{i} {{ {field}: Int }}");
  }
  let mut implements_list = String::new();
  for i in 0..INTERFACES {
    if i > 0 {
      implements_list.push_str(" & ");
    }
    let _ = write!(implements_list, "I{i}");
  }
  for o in 0..OBJECTS {
    let _ = writeln!(sdl, "type O{o} implements {implements_list} {{ ok: Int }}");
  }
  sdl.push_str("type Query { ok: Int }\n");
  (field, sdl)
}

// ---------------------------------------------------------------------------------------------
// tests
// ---------------------------------------------------------------------------------------------

#[test]
fn the_gate_counts() {
  let (_, usage) = measure(|| {
    let buf = vec![0u8; 64 * 1024];
    core::hint::black_box(&buf);
  });
  assert!(
    usage.total_bytes >= 64 * 1024 && usage.peak_live_bytes >= 64 * 1024,
    "the counting allocator did not observe a 64 KiB allocation: {usage:?}"
  );
}

#[test]
fn repeated_long_owner_across_ceiling_shares_one_allocation() {
  let (short_owner, short_sdl) = omitted_input_fields_sdl(0);
  let (long_owner, long_sdl) = omitted_input_fields_sdl(LONG_PAD);

  let (short_errors, short_usage) = build_refused(&short_sdl);
  let (long_errors, long_usage) = build_refused(&long_sdl);

  assert_eq!(short_errors.len(), MAX_MISSING_REQUIRED_INPUT_OBJECT_FIELDS);
  assert_eq!(long_errors.len(), MAX_MISSING_REQUIRED_INPUT_OBJECT_FIELDS);
  assert!(!short_errors.is_exhaustive());
  assert!(!long_errors.is_exhaustive());
  assert!(short_errors.iter().all(|error| {
    error.kind() == SchemaErrorKind::MissingRequiredInputObjectField
      && error.owner() == Some(short_owner.as_str())
  }));
  assert!(long_errors.iter().all(|error| {
    error.kind() == SchemaErrorKind::MissingRequiredInputObjectField
      && error.owner() == Some(long_owner.as_str())
  }));

  let _ = (short_usage, long_usage);
  #[cfg(all(target_has_atomic = "ptr", not(morandi_seam_fallback)))]
  {
    let first_ptr = long_errors[0].owner().expect("owner present").as_ptr();
    assert!(
      long_errors
        .iter()
        .all(|error| error.owner().expect("owner present").as_ptr() == first_ptr),
      "expected every diagnostic to share the same owner allocation"
    );

    let budget = (LONG_PAD as u64) * 16 + 128 * 1024;
    let total_delta = long_usage
      .total_bytes
      .saturating_sub(short_usage.total_bytes);
    let peak_delta = long_usage
      .peak_live_bytes
      .saturating_sub(short_usage.peak_live_bytes);
    assert!(
      total_delta <= budget,
      "lengthening one repeated owner by {LONG_PAD} bytes across {} errors added {total_delta} \
       total bytes (short={short_usage:?}, long={long_usage:?}, budget={budget})",
      long_errors.len(),
    );
    assert!(
      peak_delta <= budget,
      "lengthening one repeated owner by {LONG_PAD} bytes across {} errors added {peak_delta} \
       peak live bytes (short={short_usage:?}, long={long_usage:?}, budget={budget})",
      long_errors.len(),
    );
  }
}

#[test]
fn repeated_long_subject_across_ceiling_shares_one_allocation() {
  let (short_field, short_sdl) = missing_interface_field_sdl(0);
  let (long_field, long_sdl) = missing_interface_field_sdl(LONG_PAD);

  let (short_errors, short_usage) = build_refused(&short_sdl);
  let (long_errors, long_usage) = build_refused(&long_sdl);

  assert_eq!(short_errors.len(), MAX_INTERFACE_IMPLEMENTATION_MISMATCHES);
  assert_eq!(long_errors.len(), MAX_INTERFACE_IMPLEMENTATION_MISMATCHES);
  assert!(!short_errors.is_exhaustive());
  assert!(!long_errors.is_exhaustive());
  assert!(short_errors.iter().all(|error| {
    error.kind() == SchemaErrorKind::MissingInterfaceField
      && error.subject() == short_field.as_str()
  }));
  assert!(long_errors.iter().all(|error| {
    error.kind() == SchemaErrorKind::MissingInterfaceField && error.subject() == long_field.as_str()
  }));

  let _ = (short_usage, long_usage);
  #[cfg(all(target_has_atomic = "ptr", not(morandi_seam_fallback)))]
  {
    let first_ptr = long_errors[0].subject().as_ptr();
    assert!(
      long_errors
        .iter()
        .all(|error| error.subject().as_ptr() == first_ptr),
      "expected every diagnostic to share the same subject allocation"
    );

    let budget = (LONG_PAD as u64) * 16 + 128 * 1024;
    let total_delta = long_usage
      .total_bytes
      .saturating_sub(short_usage.total_bytes);
    let peak_delta = long_usage
      .peak_live_bytes
      .saturating_sub(short_usage.peak_live_bytes);
    assert!(
      total_delta <= budget,
      "lengthening one repeated subject by {LONG_PAD} bytes across {} errors added {total_delta} \
       total bytes (short={short_usage:?}, long={long_usage:?}, budget={budget})",
      long_errors.len(),
    );
    assert!(
      peak_delta <= budget,
      "lengthening one repeated subject by {LONG_PAD} bytes across {} errors added {peak_delta} \
       peak live bytes (short={short_usage:?}, long={long_usage:?}, budget={budget})",
      long_errors.len(),
    );
  }
}

#[test]
fn consecutive_undefined_type_errors_on_one_long_owner_reuse_last_coordinate() {
  const REPEATS: usize = 2_000;
  let build_sdl = |pad: usize| -> (String, String) {
    let type_name = format!("T{}", "a".repeat(pad));
    let mut sdl = format!("type {type_name} {{\n");
    for _ in 0..REPEATS {
      sdl.push_str("  x: Missing\n");
    }
    sdl.push_str("  a: Missing\n  b: Missing\n}\n");
    (type_name, sdl)
  };

  let (short_name, short_sdl) = build_sdl(0);
  let (long_name, long_sdl) = build_sdl(LONG_PAD);

  let (short_errors, short_usage) = build_refused(&short_sdl);
  let (long_errors, long_usage) = build_refused(&long_sdl);

  let short_undef: Vec<_> = short_errors
    .iter()
    .filter(|error| error.kind() == SchemaErrorKind::UndefinedType)
    .collect();
  let long_undef: Vec<_> = long_errors
    .iter()
    .filter(|error| error.kind() == SchemaErrorKind::UndefinedType)
    .collect();

  assert_eq!(short_undef.len(), REPEATS + 2);
  assert_eq!(long_undef.len(), REPEATS + 2);

  let short_x = format!("{short_name}.x");
  let long_x = format!("{long_name}.x");
  assert!(
    short_undef[..REPEATS]
      .iter()
      .all(|error| error.owner() == Some(short_x.as_str()))
  );
  assert!(
    long_undef[..REPEATS]
      .iter()
      .all(|error| error.owner() == Some(long_x.as_str()))
  );
  assert_eq!(
    long_undef[REPEATS].owner(),
    Some(format!("{long_name}.a").as_str())
  );
  assert_eq!(
    long_undef[REPEATS + 1].owner(),
    Some(format!("{long_name}.b").as_str())
  );

  let _ = (short_usage, long_usage);
  #[cfg(all(target_has_atomic = "ptr", not(morandi_seam_fallback)))]
  {
    let first_ptr = long_undef[0].owner().expect("owner present").as_ptr();
    assert!(
      long_undef[..REPEATS]
        .iter()
        .all(|error| error.owner().expect("owner present").as_ptr() == first_ptr),
      "expected consecutive repeated-owner errors to share one owner allocation"
    );

    let budget = (LONG_PAD as u64) * 24 + 256 * 1024;
    let total_delta = long_usage
      .total_bytes
      .saturating_sub(short_usage.total_bytes);
    assert!(
      total_delta <= budget,
      "lengthening one repeated owner by {LONG_PAD} bytes across {REPEATS} errors added \
       {total_delta} total bytes (short={short_usage:?}, long={long_usage:?}, budget={budget})",
    );
  }
}
