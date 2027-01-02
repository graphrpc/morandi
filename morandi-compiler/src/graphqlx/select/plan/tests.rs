//! What it costs to hold the ways to a field against one another.
//!
//! # Under Miri
//!
//! `two_long_sets_are_joined_in_one_pass` carries `#[cfg_attr(miri, ignore)]` for its kind: it is a
//! linear-time complexity gate merging two 1,000,000-element sets in a crate that forbids `unsafe`,
//! not a question of undefined behaviour. `Ways::keep` and `Ways::with` are covered under Miri by
//! `the_variables_of_a_way_are_paid_for`.

use std::vec::Vec;

use super::{Asks, Budget, Stop, Ways};
use crate::graphqlx::id::Sym;

/// What is asked of the ways, of which those at hand stand at the places given.
type Look = fn(&mut Ways, &Budget, &[u32]) -> Result<(), Stop>;

/// What is looked at, the ways at hand as [`asks`] takes them, the look, and the steps that it costs.
type Row = (&'static str, &'static [(u32, u32)], Look, u32);

/// The first `count` variables, each to be true but for the last `otherwise` of them.
fn asks(count: u32, otherwise: u32) -> Vec<Asks> {
  let truths = count.saturating_sub(otherwise);
  let ask = |name: u32| Asks {
    name: Sym::new(name),
    value: name < truths,
  };
  (0..count).map(ask).collect()
}

/// The fewest steps with which `look` comes to its end, over ways of `sets`, as [`asks`] takes them.
fn cost(sets: &[(u32, u32)], look: Look) -> u32 {
  let enough = |max: &u32| {
    let (mut ways, free) = (Ways::new(), Budget::new(u32::MAX));
    let kept = sets
      .iter()
      .map(|&(count, otherwise): &(u32, u32)| ways.keep(&free, asks(count, otherwise)).ok());
    let places: Vec<u32> = kept.collect::<Option<_>>().expect("the budget is large");
    look(&mut ways, &Budget::new(*max), &places).is_ok()
  };
  (0..100).find(enough).expect("a hundred steps are enough")
}

/// Each variable of a way is a step where it is read, and one more where it is kept.
#[test]
fn the_variables_of_a_way_are_paid_for() {
  let rows: &[Row] = &[
    (
      "a way is kept",
      &[],
      |ways, budget, _| ways.keep(budget, asks(7, 0)).map(drop),
      7,
    ),
    (
      "one that is there already is kept",
      &[(7, 0)],
      |ways, budget, _| ways.keep(budget, asks(7, 0)).map(drop),
      7,
    ),
    (
      "a way asks two variables more",
      &[(7, 0)],
      |ways, budget, at| ways.with(budget, at[0], &asks(9, 0)[7..]).map(drop),
      (7 + 2) + 9,
    ),
    (
      "a way asks two that it has",
      &[(7, 0)],
      |ways, budget, at| ways.with(budget, at[0], &asks(2, 0)).map(drop),
      (7 + 2) + 7,
    ),
    (
      "a way asks one that it wants otherwise",
      &[(7, 0)],
      |ways, budget, at| ways.with(budget, at[0], &asks(1, 1)).map(drop),
      7 + 1,
    ),
    (
      "a way asks nothing more",
      &[(7, 0)],
      |ways, budget, at| ways.with(budget, at[0], &[]).map(drop),
      0,
    ),
    (
      "the shorter in the longer",
      &[(3, 0), (7, 0)],
      |ways, budget, at| ways.within(budget, at[0], at[1]).map(drop),
      1 + 3,
    ),
    (
      "the longer in the shorter",
      &[(3, 0), (7, 0)],
      |ways, budget, at| ways.within(budget, at[1], at[0]).map(drop),
      1,
    ),
    (
      "a way without the one that a shorter wants otherwise",
      &[(3, 1), (7, 0)],
      |ways, budget, at| ways.reduced(budget, at[0], at[1]).map(drop),
      1 + 3 + 7 + 6,
    ),
    (
      "a way that a shorter takes nothing of",
      &[(3, 0), (7, 0)],
      |ways, budget, at| ways.reduced(budget, at[0], at[1]).map(drop),
      1 + 3,
    ),
    (
      "a way that a longer cannot take anything of",
      &[(3, 0), (7, 0)],
      |ways, budget, at| ways.reduced(budget, at[1], at[0]).map(drop),
      1,
    ),
    (
      "what three have in common",
      &[(7, 0), (3, 0), (5, 0)],
      |ways, budget, at| ways.common(budget, at).map(drop),
      7 + (7 + 1) + (3 + 1),
    ),
    // The first of the two has it, so the other is not looked at.
    (
      "one of two ways is met wherever each of two others is",
      &[(3, 0), (7, 1), (7, 0), (5, 0)],
      |ways, budget, at| ways.cover(budget, &at[..2], &at[2..]).map(drop),
      (1 + 3) + (1 + 3),
    ),
    (
      "neither of two ways is met where the first of two others is",
      &[(7, 1), (6, 1), (7, 0), (5, 0)],
      |ways, budget, at| ways.cover(budget, &at[..2], &at[2..]).map(drop),
      (1 + 7) + (1 + 6),
    ),
    // Held against the one that is there twice: whether it is less by it, and whether it is in it.
    (
      "a way that another has already",
      &[(3, 0), (7, 0)],
      |ways, budget, at| ways.join(budget, &mut Vec::from([at[0]]), at[1]),
      (1 + 3) + (1 + 3),
    ),
  ];
  for &(what, sets, look, expected) in rows {
    assert_eq!(cost(sets, look), expected, "{what}");
  }
}

/// Two long sets are joined in one pass, however their variables lie to one another: to put each of
/// the first ones of these in its place among the others would take minutes.
#[cfg_attr(
  miri,
  ignore = "linear-time complexity gate over two 1,000,000-element sets in a crate that forbids \
            `unsafe`; `Ways::keep` and `Ways::with` are covered under Miri by \
            `the_variables_of_a_way_are_paid_for`"
)]
#[test]
fn two_long_sets_are_joined_in_one_pass() {
  const MANY: u32 = 1_000_000;
  let all = asks(2 * MANY, 0);
  let (before, behind) = all.split_at(MANY as usize);
  let (mut ways, budget) = (Ways::new(), Budget::new(u32::MAX));
  let at = ways.keep(&budget, behind.to_vec()).ok();
  let at = at.expect("the budget is large");
  let both = ways.with(&budget, at, before).ok().flatten();
  let both = both.expect("none has to be both");
  assert!(ways.of(both) == all, "each is there, in its place");
}
