//! What the doors of this dialect make of a parse that was stopped, and what a recovery may cost.

use std::{format, vec::Vec};

use morandi_lexer::limits::LosslessLimits;
use tokora::SimpleSpan;

use super::{
  GraphqlLosslessErrorValue, Lexer, Parse, SyntaxNode,
  document::{document, type_system_document},
  executable::executable_document,
  runner::{
    DoorInput, LosslessEmitter, LosslessEmitterIn, parse_lossless_document,
    parse_lossless_document_with, profile,
  },
};
use crate::graphql::{error::ErrorData, kinds::SyntaxKind as K};
use tokora::{Failure, Halt, Limits, Tokens, Verbose, alloc::NoHeap, cst::Sink};

/// What an error that ends a parse says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
  /// A limit of the lexer's own.
  Lexer,
  /// The levels that a parse may open.
  Levels,
  /// The items that it may read.
  Items,
  /// The memory that it may take.
  Memory,
  /// Any other, which no text here may lead to.
  Other,
}

fn stop_of(error: &GraphqlLosslessErrorValue<&str>) -> Option<Stop> {
  match error.data() {
    ErrorData::Lexer(errors) if errors.iter().any(|error| error.data().is_state()) => {
      Some(Stop::Lexer)
    }
    ErrorData::NestingLimitExceeded => Some(Stop::Levels),
    ErrorData::TokenBudgetExhausted => Some(Stop::Items),
    ErrorData::OutOfMemory => Some(Stop::Memory),
    ErrorData::TerminalEndOfInput => Some(Stop::Other),
    _ => None,
  }
}

/// The three roots.
#[derive(Debug, Clone, Copy)]
enum Root {
  Mixed,
  Schema,
  Request,
}

/// Runs a root, and gives what each error of it says of a stop, in the order in which they were told.
fn run(root: Root, src: &str, limits: LosslessLimits) -> (Parse, Vec<Option<Stop>>) {
  let mut told = Vec::new();
  let lend = |error: &GraphqlLosslessErrorValue<&str>| told.push(stop_of(error));
  let parse = match root {
    Root::Mixed => parse_lossless_document(src, limits, document, lend),
    Root::Schema => parse_lossless_document(src, limits, type_system_document, lend),
    Root::Request => parse_lossless_document(src, limits, executable_document, lend),
  };
  (parse, told)
}

/// The spans of the errors that a parse kept, in the order in which they were told.
fn errors_of(parse: &Parse) -> Vec<core::ops::Range<usize>> {
  let errors = parse
    .diagnostics()
    .iter()
    .filter(|told| told.skipped_tokens().is_none());
  errors.map(super::runner::Diagnostic::span).collect()
}

/// The last token of the tree.
fn last_token(node: &SyntaxNode) -> super::SyntaxToken {
  node.last_token().expect("the tree has a token")
}

/// Where each item of a text begins and ends, as the lexer gives them.
fn items(src: &str) -> Vec<SimpleSpan> {
  Tokens::<Lexer<'_, str>>::new(src)
    .map(|item| item.span)
    .collect()
}

/// Each way to stop a parse, at each root: the stop is told once, behind all else, and nothing of the
/// text behind it is read. That text is one token of the gap kind.
#[test]
fn a_stop_is_told_once_and_nothing_behind_it() {
  let nested = |head: &str| format!("{head}{}", "[".repeat(400));
  let flat = |head: &str| format!("{head}[{}]", "1 ".repeat(400));
  let limits = LosslessLimits::new();

  for (root, head) in [
    (Root::Mixed, "type T @d(a: "),
    (Root::Mixed, "{ f(a: "),
    (Root::Schema, "type T @d(a: "),
    (Root::Request, "{ f(a: "),
  ] {
    for (src, limits, stop) in [
      (nested(head), LosslessLimits::unlimited(), Stop::Levels),
      (
        nested(head),
        LosslessLimits::with_max_nesting_depth(8),
        Stop::Lexer,
      ),
      (flat(head), limits.with_max_tokens(40), Stop::Lexer),
      (flat(head), limits.with_max_produce_events(40), Stop::Items),
    ] {
      let (parse, told) = run(root, &src, limits);
      assert_eq!(told, [Some(stop)], "{root:?} over {head:?}…");
      let errors = errors_of(&parse);
      assert_eq!(errors.len(), 1, "{root:?} over {head:?}…: {errors:?}");

      let tree = parse.syntax();
      assert_eq!(tree.text(), src.as_str());
      let gap = last_token(&tree);
      assert_eq!(gap.kind(), K::Gap);
      // A limit of the lexer's is at the token that it would not give. The others are where the last
      // token ends.
      let end = usize::from(gap.text_range().start());
      assert_eq!(errors[0].start, end, "{root:?}: {stop:?}");
      assert_eq!(errors[0].is_empty(), stop != Stop::Lexer, "{stop:?}");
    }
  }
}

/// The items that a parse may read are told of whatever the ceiling on diagnostics is, since a parse
/// that ends for them is cut. Every other stop is an error like any other, kept or counted.
#[test]
fn a_spent_budget_is_told_past_the_ceiling() {
  let src = "type T @d(a: [[[[[[[[[[[[";
  let limits = LosslessLimits::with_max_nesting_depth(4).with_max_diagnostics(0);

  let (parse, told) = run(Root::Schema, src, limits);
  assert!(told.is_empty());
  assert!(parse.diagnostics().is_empty());
  assert_eq!(parse.refused_errors(), 1);
  assert!(parse.has_errors());

  let limits = LosslessLimits::new().with_max_diagnostics(0);
  let (parse, told) = run(Root::Schema, src, limits.with_max_produce_events(5));
  assert_eq!(told, [Some(Stop::Items)]);
  assert_eq!(parse.diagnostics().len(), 1);
  assert_eq!(parse.refused_errors(), 0);
  assert!(parse.has_errors());
}

/// Broken texts whose recoveries search, look ahead and go back: what stops them may lie inside of any
/// of it.
const BROKEN: &[&str] = &[
  "type T @d(x: 1 { f: Int } type U { f: Int }",
  "type T { a(b: ! } c: Int } type U { d: Int }",
  "type T { a scalar S } extend type U @d(a: 1 = 2 [ } ] }",
  "directive @d(a: Int on FIELD type U { f: Int }",
  "directive @d on type type U implements V & W { f: [Int! } }",
  "directive @d on | query { f } union U @d(\"s\" type: 1 = | A | B",
  "schema @d(a: { b: 1 ) } { query: Q mutation } enum E { A true ! ! ! B }",
  "type T { f: 1. - + 00 \"a } ] ) type U { g: Int }",
];

/// Each limit of tokens that a text can meet. It is told once, with the token it falls on, and behind
/// all that was told before: wherever a search or a look has met it first.
#[test]
fn a_limit_of_the_lexer_is_met_at_its_own_place() {
  for src in BROKEN {
    let items = items(src);
    for root in [Root::Mixed, Root::Schema] {
      for (limit, refused) in items.iter().enumerate() {
        let (parse, told) = run(root, src, LosslessLimits::new().with_max_tokens(limit));
        let at = format!("{root:?} over {src:?}, {limit} tokens: {told:?}");
        let (last, before) = told.split_last().expect("a stop is told");
        assert_eq!(*last, Some(Stop::Lexer), "{at}");
        assert!(before.iter().all(Option::is_none), "{at}");
        let errors = errors_of(&parse);
        let last = errors.last().expect("a stop is told");
        assert_eq!(last.start, refused.start(), "{at}");
        assert_eq!(parse.syntax().text(), *src, "{at}");
      }
    }
  }
}

/// Each budget of items. One that is too small is told once, behind all else.
///
/// What a search or a look has read is there for the parse when it comes to it, and is paid for once. So
/// a broken text needs as many items as it has, whatever its recoveries do.
#[test]
fn a_broken_text_needs_no_more_items_than_it_has() {
  for src in BROKEN {
    let items = items(src).len();
    for root in [Root::Mixed, Root::Schema] {
      let limits = LosslessLimits::new();
      let (whole, told) = run(root, src, limits);
      assert!(told.iter().all(Option::is_none), "{root:?} over {src:?}");
      assert!(
        !told.is_empty(),
        "{root:?} over {src:?}: nothing is wrong with it"
      );

      let mut enough = 0;
      loop {
        let (parse, told) = run(root, src, limits.with_max_produce_events(enough));
        assert_eq!(parse.syntax().text(), *src);
        let (last, before) = told.split_last().expect("something is told");
        assert!(before.iter().all(Option::is_none), "{src:?}: {told:?}");
        if last.is_none() {
          assert_eq!(parse.diagnostics(), whole.diagnostics(), "{src:?}");
          assert_eq!(parse.green(), whole.green(), "{src:?}");
          break;
        }
        assert_eq!(*last, Some(Stop::Items), "{src:?}, {enough} items");
        enough += 1;
      }
      assert_eq!(enough, items, "{root:?} over {src:?}");
    }
  }
}

/// Whatever stops a parse is its own to the end. The root gives it, each read behind it gives the same
/// one, and nothing is told any more. A look or a search may have met it first, and gone back.
#[test]
fn a_stop_stays_the_one_that_the_root_gives() {
  let (state, bounds) = (LosslessLimits::new(), Limits::DEFAULT);
  let mut met = [0_usize; 4];
  for src in BROKEN {
    let items = 0..items(src).len();
    let mut ways = Vec::new();
    ways.extend(items.clone().map(|n| (state.with_max_tokens(n), bounds)));
    ways.extend(items.map(|n| (state, bounds.with_items(n))));
    ways.extend((0..4).map(|n| (state, bounds.with_levels(n))));
    ways.push((state, bounds.with_is_final(false)));
    for (state, bounds) in ways {
      for root in [Root::Mixed, Root::Schema, Root::Request] {
        let sink = Sink::new(LosslessEmitter::default(), profile());
        let mut inp = DoorInput::with(src, state, sink, bounds);
        let mut out = match root {
          Root::Mixed => document(&mut inp),
          Root::Schema => type_system_document(&mut inp),
          Root::Request => executable_document(&mut inp),
        };
        // As the door does: an executable document ends at the first definition that is broken.
        if !matches!(out, Err(Failure::Halt(_))) {
          out = inp.skip_while(|_| true).map(|_| ());
        }
        let Err(Failure::Halt(stop)) = out else {
          // The text is not nested as deeply as that.
          assert!(bounds.levels < 4, "{root:?} over {src:?}: {bounds:?}");
          continue;
        };
        met[match stop {
          Halt::Lexer { .. } => 0,
          Halt::Budget { .. } => 1,
          Halt::Depth { .. } => 2,
          Halt::Incomplete { .. } => 3,
          _ => panic!("{src:?}: {stop:?}"),
        }] += 1;
        let told = |inp: &DoorInput<'_>| inp.emitter().inner_ref().inner_ref().diagnostics().len();
        let before = (told(&inp), inp.offset());
        for _ in 0..2 {
          let again = inp.next().expect_err("a stop stays");
          assert_eq!(again.halt(), Some(&stop), "{root:?} over {src:?}");
        }
        assert_eq!((told(&inp), inp.offset()), before, "{root:?} over {src:?}");
      }
    }
  }
  assert!(met.iter().all(|&met| met != 0), "{met:?}");
}

/// The two allowances where the count of all items has come to its end and stands still: nothing is
/// allowed any more, whatever the counts compare as.
///
/// The counts are such that both comparisons would leave their allowance open: half of all items were a
/// look's, so the difference is about half as well, and the items that were kept allow a little over
/// half. One item below the end, both stay open.
#[test]
fn a_saturated_spend_closes_the_scan_allowance_and_the_look_ahead_meter() {
  use crate::lossless::recover::{SCAN_ALLOWANCE_FACTOR, SCAN_ALLOWANCE_FLOOR, allowances_from};

  let committed = usize::MAX / 16;
  let look_ahead_spent = usize::MAX / 2;
  let allowance = SCAN_ALLOWANCE_FACTOR
    .saturating_mul(committed)
    .saturating_add(SCAN_ALLOWANCE_FLOOR);
  assert!(
    allowance < usize::MAX,
    "the allowance itself saturated, which is the other limit and not this one: {allowance}"
  );
  assert!(
    look_ahead_spent <= allowance && usize::MAX - look_ahead_spent <= allowance,
    "both readings must fit within the allowance at the sentinel, or the comparisons close on \
     their own and the cell measures nothing"
  );

  assert_eq!(
    allowances_from(usize::MAX - 1, look_ahead_spent, committed),
    (false, true),
    "one item below the sentinel `spent` still counts, and both readings fit"
  );
  assert_eq!(
    allowances_from(usize::MAX, look_ahead_spent, committed),
    (true, false),
    "at the sentinel `spent` has stopped counting, so no reading may hold either allowance open"
  );
  // `look_ahead_spent` reaches the sentinel only with `spent` there, and the sentinel answers
  // before the allowance does, saturated or not.
  assert_eq!(
    allowances_from(usize::MAX, usize::MAX, committed),
    (true, false)
  );
  assert_eq!(allowances_from(usize::MAX, 0, usize::MAX), (true, false));
}

/// A header argument list that has lost its `)` does not end before a definition keyword when
/// refused text stands between that keyword and the token behind it: the refusal is reported
/// before what is wrong behind it, matching GraphQLx.
#[test]
fn header_argument_lookahead_stops_at_refused_text() {
  let src = "scalar A @d(type? B";
  let (parse, _) = run(Root::Mixed, src, LosslessLimits::default());
  let root = parse.syntax();
  assert_eq!(root.text(), src);

  // Neither `ScalarTypeDefinition` nor `ObjectTypeDefinition` is formed: `type` is read as an
  // argument name, the missing `:` fails at `B`, the scalar definition unwinds, and `B` is
  // wrapped in a root `Error` node.
  assert!(
    !root
      .descendants()
      .any(|node| node.kind() == K::ScalarTypeDefinition),
    "refused text between `type` and `B` must keep `type` inside the header argument list"
  );
  assert!(
    !root
      .descendants()
      .any(|node| node.kind() == K::ObjectTypeDefinition),
    "consumed `type` must not start an ObjectTypeDefinition"
  );

  let children: Vec<(K, std::string::String)> = root
    .first_child()
    .expect("document node")
    .children_with_tokens()
    .map(|child| (child.kind(), child.to_string()))
    .collect();
  assert_eq!(
    children,
    std::vec![
      (K::Name, "scalar".into()),
      (K::Space, " ".into()),
      (K::Name, "A".into()),
      (K::Space, " ".into()),
      (K::At, "@".into()),
      (K::Name, "d".into()),
      (K::LParen, "(".into()),
      (K::Name, "type".into()),
      (K::Gap, "?".into()),
      (K::Space, " ".into()),
      (K::Error, "B".into()),
    ]
  );

  // The lexical refusal at `?` (16..17) is reported before the missing `:` at `B` (18..19).
  assert_eq!(errors_of(&parse), std::vec![16..17, 18..19]);
}

/// A parse stopped by `Halt::Memory` reports its error past the emitter — even when the emitter's
/// own store cannot grow or its diagnostic ceiling is zero — and reports memory exhaustion once,
/// not twice, when tree materialization also fails with `FinishError::OutOfMemory`.
#[test]
fn out_of_memory_stop_is_reported_once_past_the_emitter() {
  let src = "type T { f: ! }";
  let limits = LosslessLimits::default();

  // 1. Emitter store cannot grow (`Verbose::new_in(NoHeap)`), sink builds the partial tree.
  let mut told = Vec::new();
  let sink = Sink::new(LosslessEmitterIn::new(Verbose::new_in(NoHeap)), profile());
  let parse = parse_lossless_document_with(src, limits, sink, document, |err| {
    told.push(stop_of(err));
  });
  assert!(parse.has_errors());
  assert_eq!(parse.refused_errors(), 0);
  assert_eq!(told, [Some(Stop::Memory)]);
  assert_eq!(errors_of(&parse), std::vec![12..12]);
  let tree = parse.syntax();
  assert_eq!(tree.text(), src);
  let gap = last_token(&tree);
  assert_eq!(gap.kind(), K::Gap);
  assert_eq!(usize::from(gap.text_range().start()), 12);

  // 2. Both emitter and sink cannot grow: `Halt::Memory` and `FinishError::OutOfMemory` collapse
  //    into a single `OutOfMemory` diagnostic over the undivided source.
  let mut told = Vec::new();
  let sink = Sink::new_in(
    LosslessEmitterIn::new(Verbose::new_in(NoHeap)),
    profile(),
    NoHeap,
  );
  let parse = parse_lossless_document_with(src, limits, sink, document, |err| {
    told.push(stop_of(err));
  });
  assert!(parse.has_errors());
  assert_eq!(parse.refused_errors(), 0);
  assert_eq!(told, [Some(Stop::Memory)]);
  assert_eq!(errors_of(&parse), std::vec![0..src.len()]);
  assert_eq!(parse.syntax().text(), src);

  // 3. Sink cannot grow while emitter keeps the syntax error at `!`: `Halt::Memory` and
  //    `FinishError::OutOfMemory` still report memory exhaustion once, not twice.
  let mut told = Vec::new();
  let sink = Sink::new_in(LosslessEmitter::default(), profile(), NoHeap);
  let parse = parse_lossless_document_with(src, limits, sink, document, |err| {
    told.push(stop_of(err));
  });
  assert!(parse.has_errors());
  assert_eq!(parse.refused_errors(), 0);
  assert_eq!(told, [None, Some(Stop::Memory)]);
  assert_eq!(errors_of(&parse), std::vec![12..13, 0..src.len()]);
  assert_eq!(parse.syntax().text(), src);

  // 4. Zero diagnostic ceiling: `Halt::Memory` still bypasses the emitter, as `Halt::Budget` does.
  let valid = "type T { f: Int }";
  let zero_limits = LosslessLimits::new().with_max_diagnostics(0);
  let mut told = Vec::new();
  let parse = parse_lossless_document(
    valid,
    zero_limits,
    |inp| {
      let _ = inp.next();
      Err(inp.out_of_memory())
    },
    |err| told.push(stop_of(err)),
  );
  assert!(parse.has_errors());
  assert_eq!(parse.refused_errors(), 0);
  assert_eq!(told, [Some(Stop::Memory)]);
  assert_eq!(errors_of(&parse), std::vec![4..4]);
  assert_eq!(parse.syntax().text(), valid);
}

/// Nested [`look`](crate::lossless::recover::look) calls count each rewound item once: a look
/// inside a look over three tokens reports the same `looked()` count as a single look of the same
/// reach.
#[test]
fn nested_look_counts_each_rewound_item_once() {
  use crate::lossless::{meter::Meters as _, recover::look};

  let src = "{}[]";
  let measure = |f: fn(&mut DoorInput<'_>)| {
    let mut inp = DoorInput::new(src, Sink::new(LosslessEmitter::default(), profile()));
    f(&mut inp);
    let meter = inp.emitter().meter();
    (meter.looked(), meter.given_back(), meter.spent())
  };

  let single = measure(|inp| {
    look(inp, |inp| {
      for _ in 0..3 {
        let _ = inp.next();
      }
    });
  });
  assert_eq!(single, (3, 3, 3));

  // Inner look reads all three tokens; outer look rewinds over the same span without doubling it.
  let nested_all_inner = measure(|inp| {
    look(inp, |inp| {
      look(inp, |inp| {
        for _ in 0..3 {
          let _ = inp.next();
        }
      });
    });
  });
  assert_eq!(nested_all_inner, single);

  // Outer look reads one token, inner look reads two more (same three-token reach).
  let nested_split = measure(|inp| {
    look(inp, |inp| {
      let _ = inp.next();
      look(inp, |inp| {
        let _ = inp.next();
        let _ = inp.next();
      });
    });
  });
  assert_eq!(nested_split, single);

  // Prior looked counts before the outer look are preserved while the nested look adds three.
  let after_prior = measure(|inp| {
    look(inp, |inp| {
      let _ = inp.next();
      let _ = inp.next();
    });
    look(inp, |inp| {
      let _ = inp.next();
      look(inp, |inp| {
        let _ = inp.next();
        let _ = inp.next();
      });
    });
  });
  assert_eq!(after_prior, (5, 5, 5));
}

#[test]
fn metered_deduplicates_consecutive_same_span_errors_and_restores_on_rewind() {
  use morandi_lexer::graphql::lossless::{LosslessLexerErrors, LosslessTokenKind};
  use tokora::emitter::{DiagnosticKind, Severity};

  use super::GraphqlLosslessErrors;
  use crate::lossless::meter::{Metered, Meters};

  type E<'a> = GraphqlLosslessErrors<&'a str>;
  type L<'a> = Lexer<'a, str>;

  let inp = DoorInput::new("abc", Sink::new(LosslessEmitter::default(), profile()));
  let mk_prob = || inp.unexpected_end(LosslessTokenKind::Identifier);
  let mk_err = || E::from(mk_prob());

  let mut emitter: Metered<Verbose<E<'_>, SimpleSpan>> = Metered::new(Verbose::new());
  let s1 = SimpleSpan::new(1, 2);
  let s2 = SimpleSpan::new(2, 3);
  let s3 = SimpleSpan::new(3, 4);

  // Consecutive `error` and `problem` reports at the same span keep only the first report.
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::error(&mut emitter, s1, mk_err()).is_ok()
  );
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::error(&mut emitter, s1, mk_err()).is_ok()
  );
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::problem(&mut emitter, s1, mk_prob()).is_ok()
  );
  assert_eq!(emitter.inner_ref().diagnostics().len(), 1);

  // `lexer_error`, `warning`, and `skipped` at the same span are not suppressed and do not
  // disturb `last_error`.
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::lexer_error(
      &mut emitter,
      s1,
      LosslessLexerErrors::default(),
    )
    .is_ok()
  );
  assert_eq!(emitter.meter().refused(), 1);
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::warning(&mut emitter, s1, mk_err()).is_ok()
  );
  assert!(<Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::skipped(&mut emitter, s1, 1).is_ok());
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::error(&mut emitter, s1, mk_err()).is_ok()
  );
  let kinds: Vec<(Severity, bool)> = emitter
    .inner_ref()
    .diagnostics()
    .map(|d| {
      (
        d.severity(),
        matches!(d.kind(), DiagnosticKind::SkippedRegion(_)),
      )
    })
    .collect();
  assert_eq!(
    kinds,
    [
      (Severity::Error, false),
      (Severity::Error, false),
      (Severity::Warning, false),
      (Severity::Warning, true),
    ]
  );

  // A new span is handed on, and `rewind` restores the prior `last_error` so speculative errors
  // rolled back by a look do not suppress the real parse's report at that span.
  let mark = <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::mark(&mut emitter);
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::problem(&mut emitter, s2, mk_prob()).is_ok()
  );
  assert_eq!(emitter.inner_ref().diagnostics().len(), 5);
  <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::rewind(&mut emitter, &1usize, mark);
  assert_eq!(emitter.inner_ref().diagnostics().len(), 4);

  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::problem(&mut emitter, s2, mk_prob()).is_ok()
  );
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::error(&mut emitter, s2, mk_err()).is_ok()
  );
  assert!(
    <Metered<_> as tokora::Emitter<'_, L<'_>, E<'_>>>::error(&mut emitter, s3, mk_err()).is_ok()
  );
  assert_eq!(emitter.inner_ref().diagnostics().len(), 6);
}
