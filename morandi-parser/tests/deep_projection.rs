//! Projecting a nested document does not spend a native frame per level of nesting.
//!
//! # The defect this exists to catch coming back
//!
//! The grammar is bounded above a value, and four cycles below one are not: `value` ↔
//! `object_field`, `const_value` ↔ `const_object_field`, `selection_set` ↔
//! `field`/`inline_fragment`, and `ty` ↔ `list_element`/`non_null_type`. Each spent one native
//! frame per level of nesting, with no counter of its own, and no ceiling reachable from
//! `lossless::project` closed it: cutting `MAX_GREEN_DEPTH` under what the doors produce refuses a
//! parse this crate just made.
//!
//! So at the top of the lexer's `HARD_MAX` the doors produced exactly the tree the dispatch could
//! not descend. Measured on `aarch64-apple-darwin`, unoptimised, on the 2 MiB thread
//! `std::thread::spawn` and the libtest harness each give: `scalar Foo @x(a: {a: … 1 … })` at 253
//! brackets and 514 green levels projected, and at 254 brackets and 516 levels aborted the process
//! with `SIGABRT` — 4 080 bytes of frame per green level. 254 and 255 parse clean and 256 is
//! refused, so the window was two bracket counts wide. issue 201.
//!
//! # The witness is survival on a small stack
//!
//! Subtracting two stack addresses can read zero under layout or optimisation changes
//! (issue 191). Each fixture is therefore parsed on a roomy thread and projected on a
//! 256 KiB thread at [`DEEP`] = 240 brackets (under the lexer's `HARD_MAX` of 256, producing over
//! 240 green levels). Surviving proves the projection spent fewer than 1 092 bytes of native stack
//! per bracket, well below any recursive descent (measured at 4 080 bytes per green level
//! unoptimised, ~979 KiB–1.96 MiB at this depth). An allocation counter confirms the projection
//! actually walked and built the tree.
//!
//! # One fixture per cycle, and one per carrier a cycle passes through
//!
//! One shape would leave three of the cycles unmeasured, and they are genuinely separate walks over
//! separate frame types. A constant object value reaches `const_value`, an executable argument's
//! object value reaches `value`, a selection chain reaches `selection_set`, and a nested list type
//! reaches `ty`. Since issue 217 and #218 transcribed those walks onto the substrate's cursor —
//! a frame now suspends a whole cursor rather than a raw child iterator — the other carriers each
//! cycle passes through get a fixture too, as `deep_projection_x.rs` gives GraphQLx's: a list
//! value in both value grammars, a nested list type without the `NonNullType` wrapper that folds
//! into the frame, and an inline fragment's set.

#![cfg(all(feature = "graphql", feature = "rowan_0_17", feature = "std"))]

use std::{
  alloc::{GlobalAlloc, Layout, System},
  cell::Cell,
};

use morandi_parser::{
  graphql::lossless::{
    Parse, parse_executable_document_with_limits, parse_type_system_document_with_limits,
    project_executable_document, project_type_system_document,
  },
  lexer::limits::LosslessLimits,
};

thread_local! {
  /// Whether the probe is armed on this thread. Off for every other harness thread, so a
  /// concurrent test cannot move these readings.
  static PROBING: Cell<bool> = const { Cell::new(false) };
  /// How many allocations the projection made, so a fixture that allocates nothing is caught
  /// rather than measured as flat.
  static ALLOCS: Cell<usize> = const { Cell::new(0) };
}

/// A pass-through allocator that counts allocations while the projection is running.
struct Probe;

#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Probe {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    count_alloc();
    unsafe { System.alloc(layout) }
  }

  unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
    count_alloc();
    unsafe { System.alloc_zeroed(layout) }
  }

  unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
    count_alloc();
    unsafe { System.realloc(ptr, layout, new_size) }
  }

  unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
    unsafe { System.dealloc(ptr, layout) }
  }
}

#[global_allocator]
static ALLOCATOR: Probe = Probe;

#[inline]
fn count_alloc() {
  let _ = PROBING.try_with(|probing| {
    if probing.get() {
      let _ = ALLOCS.try_with(|allocs| allocs.set(allocs.get().wrapping_add(1)));
    }
  });
}

/// Runs `f` on a thread with generous stack room so the lossless parser can build and drop deep
/// green trees without hitting libtest's default thread stack limit.
fn with_room<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
  std::thread::Builder::new()
    .stack_size(64 * 1024 * 1024)
    .spawn(f)
    .expect("a parser thread")
    .join()
    .expect("the parser thread panicked")
}

/// Runs `f` on a thread whose stack is `stack` bytes, so spending more than that is fatal.
fn on_a_small_stack<T: Send>(stack: usize, f: impl FnOnce() -> T + Send) -> T {
  std::thread::scope(|scope| {
    std::thread::Builder::new()
      .stack_size(stack)
      .spawn_scoped(scope, f)
      .expect("a small-stack thread")
      .join()
      .expect("the projection panicked on the small stack")
  })
}

/// Nesting depth projected on [`PROJECTION_STACK`].
///
/// Stays below `morandi_lexer::limits::HARD_MAX` (256) including every fixture's outer brackets,
/// while surviving 240 brackets on 256 KiB proves the walk spent fewer than 1 092 bytes per
/// bracket (and fewer than 546 bytes per green level for object fixtures), where recursive
/// projection spent 4 080 bytes per green level unoptimised (~979 KiB–1.96 MiB).
const DEEP: usize = 240;

/// The small stack every projection fixture runs on: 256 KiB.
const PROJECTION_STACK: usize = 256 * 1024;

/// Projects `parse` against `source` on [`PROJECTION_STACK`] and returns how many allocations it
/// made.
fn project_on_small_stack(parse: &Parse, source: &str, executable: bool) -> usize {
  on_a_small_stack(PROJECTION_STACK, || {
    ALLOCS.with(|allocs| allocs.set(0));
    PROBING.with(|probing| probing.set(true));

    let projected = if executable {
      project_executable_document(parse, source).map(|ast| ast.definitions().len())
    } else {
      project_type_system_document(parse, source).map(|ast| ast.definitions().len())
    };

    PROBING.with(|probing| probing.set(false));

    assert_eq!(
      projected.as_ref().map_err(ToString::to_string),
      Ok(&1),
      "the fixture did not project to one definition, so the survival is not of a whole walk"
    );

    ALLOCS.with(Cell::get)
  })
}

/// Asserts that a fixture's projection survives [`DEEP`] brackets on [`PROJECTION_STACK`].
///
/// `build` takes a bracket count and returns the source to project; `executable` picks the root.
fn assert_projection_is_flat(
  what: &'static str,
  executable: bool,
  build: impl FnOnce(usize) -> String + Send + 'static,
) {
  let (levels, allocs) = with_room(move || {
    let source = build(DEEP);
    let parse = if executable {
      parse_executable_document_with_limits(&source, LosslessLimits::unlimited())
    } else {
      parse_type_system_document_with_limits(&source, LosslessLimits::unlimited())
    };
    assert!(
      !parse.has_errors(),
      "{what}: the lossless parser rejects the {DEEP}-bracket fixture, so it is not the shape \
       this witness is about"
    );
    let levels = green_depth(parse.green());
    let allocs = project_on_small_stack(&parse, &source, executable);
    (levels, allocs)
  });

  // The fixture really nested with its bracket count, and the walk really allocated.
  assert!(
    levels >= DEEP,
    "{what}: only {levels} green levels for {DEEP} brackets, so the fixture does not nest with \
     its bracket count"
  );
  assert!(
    allocs > 0,
    "{what}: the projection allocated {allocs} times, so the probe saw no walk at all"
  );
}

/// The fixture's green depth, read off the parse rather than derived from the bracket count.
///
/// Iterative, so the instrument cannot be what overflows, and read from the real tree so a fixture
/// whose spelling stops nesting is caught by the assertion above rather than assumed.
fn green_depth(root: &rowan_0_17::GreenNode) -> usize {
  let mut deepest = 1usize;
  let mut stack: Vec<(usize, rowan_0_17::Children<'_>)> = std::vec![(1, root.children())];
  while let Some((level, children)) = stack.last_mut() {
    let level = *level;
    match children.next() {
      Some(rowan_0_17::NodeOrToken::Node(child)) => {
        deepest = deepest.max(level + 1);
        stack.push((level + 1, child.children()));
      }
      Some(rowan_0_17::NodeOrToken::Token(_)) => {}
      None => {
        stack.pop();
      }
    }
  }
  deepest
}

/// `scalar S @d(a: {a: {a: … 1 … }})` — the constant value cycle, and the shape #201 measures.
#[test]
fn a_constant_object_value_projects_flat() {
  assert_projection_is_flat("const_value", false, |brackets| {
    let mut source = String::from("scalar S @d(a: ");
    for _ in 0..brackets {
      source.push_str("{a: ");
    }
    source.push('1');
    for _ in 0..brackets {
      source.push('}');
    }
    source.push(')');
    source
  });
}

/// `query { f(a: {a: … 1 … }) }` — the executable value cycle, which is the constant one's twin
/// and a separate walk over separate types.
#[test]
fn an_executable_object_value_projects_flat() {
  assert_projection_is_flat("value", true, |brackets| {
    let mut source = String::from("query { f(a: ");
    for _ in 0..brackets {
      source.push_str("{a: ");
    }
    source.push('1');
    for _ in 0..brackets {
      source.push('}');
    }
    source.push_str(") }");
    source
  });
}

/// `query { a { a { … } } }` — the selection cycle.
#[test]
fn a_selection_chain_projects_flat() {
  assert_projection_is_flat("selection_set", true, |brackets| {
    let mut source = String::from("query ");
    for _ in 0..brackets {
      source.push_str("{ a ");
    }
    source.push_str("{ __typename }");
    for _ in 0..brackets {
      source.push_str(" }");
    }
    source
  });
}

/// `type T { f: [[[ … Int … ]]] }` — the type-reference cycle, whose frames carry the `!` fold as
/// well as the element.
#[test]
fn a_nested_list_type_projects_flat() {
  assert_projection_is_flat("ty", false, |brackets| {
    let mut source = String::from("type T { f: ");
    for _ in 0..brackets {
      source.push('[');
    }
    source.push_str("Int");
    for _ in 0..brackets {
      source.push_str("]!");
    }
    source.push_str(" }");
    source
  });
}

/// `scalar S @d(a: [[[ … 1 … ]]])` — the constant value cycle through a list, the frame kind the
/// object fixture does not reach.
#[test]
fn a_constant_list_value_projects_flat() {
  assert_projection_is_flat("const_value / list", false, |brackets| {
    let mut source = String::from("scalar S @d(a: ");
    for _ in 0..brackets {
      source.push('[');
    }
    source.push('1');
    for _ in 0..brackets {
      source.push(']');
    }
    source.push(')');
    source
  });
}

/// `query { f(a: [[[ … 1 … ]]]) }` — the executable value cycle through a list.
#[test]
fn an_executable_list_value_projects_flat() {
  assert_projection_is_flat("value / list", true, |brackets| {
    let mut source = String::from("query { f(a: ");
    for _ in 0..brackets {
      source.push('[');
    }
    source.push('1');
    for _ in 0..brackets {
      source.push(']');
    }
    source.push_str(") }");
    source
  });
}

/// `type T { f: [[[ … Int … ]]] }` — the type cycle with no `!`, so every frame is a bare list and
/// none carries the `NonNullType` fold.
#[test]
fn a_nested_list_type_without_bangs_projects_flat() {
  assert_projection_is_flat("ty / list", false, |brackets| {
    let mut source = String::from("type T { f: ");
    for _ in 0..brackets {
      source.push('[');
    }
    source.push_str("Int");
    for _ in 0..brackets {
      source.push(']');
    }
    source.push_str(" }");
    source
  });
}

/// `query { ... on T { ... on T { … } } }` — the selection cycle through inline fragments, the
/// other selection that waits on a set of its own.
#[test]
fn an_inline_fragment_chain_projects_flat() {
  assert_projection_is_flat("selection_set / inline fragment", true, |brackets| {
    let mut source = String::from("query ");
    for _ in 0..brackets {
      source.push_str("{ ... on T ");
    }
    source.push_str("{ __typename }");
    for _ in 0..brackets {
      source.push_str(" }");
    }
    source
  });
}
