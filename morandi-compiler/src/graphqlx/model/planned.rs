//! The tables of the documents' plan, and what writes them.
//!
//! The views of [`plan`](super::plan) read them.

use std::vec::Vec;

#[cfg(feature = "test-support")]
use crate::graphqlx::id::dense;
use crate::graphqlx::id::{
  CaseId, DefId, IdRange, MemberId, PlaceId, SiteId, SpreadId, Sym, TyId, TypeExprId,
};

use super::{
  plan::{Below, VariableIs},
  table::Run,
};

/// Where a value stands that something is chosen from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PlaceRow {
  pub(super) of: DefId,
  pub(super) ty: TyId,
  pub(super) under: Option<SiteId>,
  pub(super) cases: IdRange<CaseId>,
  pub(super) item: Option<SpreadId>,
}

/// What the values of some types get at a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CaseRow {
  pub(super) place: PlaceId,
  pub(super) object: Option<TyId>,
  /// In [`Plan::conditions`].
  pub(super) conditions: Run,
  /// In [`Plan::types`].
  pub(super) types: Run,
  pub(super) sites: IdRange<SiteId>,
  pub(super) spreads: IdRange<SpreadId>,
}

/// One field of an answer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SiteRow {
  pub(super) case: CaseId,
  pub(super) key: Sym,
  pub(super) field: Option<MemberId>,
  pub(super) ty: TyId,
  /// In [`Plan::ways`]: none where it is always there.
  pub(super) when: Run,
  pub(super) below: Below,
}

/// A fragment that a case holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SpreadRow {
  pub(super) case: CaseId,
  pub(super) fragment: DefId,
  pub(super) through: Option<SpreadId>,
  /// In [`Plan::ways`]: none where it is always there.
  pub(super) when: Run,
}

/// The plan of every document, and what writes it: the rows, and the pools that their lists lie in.
///
/// A row is appended after the one that holds it: a place, then all of its cases, then all the sites
/// and all the spreads of each case, and only then what lies below one of the sites.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Plan {
  /// Where each definition's braces begin, by definition.
  pub(super) roots: Vec<(DefId, PlaceId)>,
  pub(super) places: Vec<PlaceRow>,
  pub(super) cases: Vec<CaseRow>,
  pub(super) sites: Vec<SiteRow>,
  pub(super) spreads: Vec<SpreadRow>,
  /// Every case's conditions.
  pub(super) conditions: Vec<TypeExprId>,
  /// Every case's object types.
  pub(super) types: Vec<TyId>,
  /// Every way in which a site or a spread is there: a run of [`asked`](Self::asked).
  pub(super) ways: Vec<Run>,
  /// What each way asks of the variables.
  pub(super) asked: Vec<VariableIs>,
}

#[cfg(feature = "test-support")]
impl Plan {
  /// Appends the place where the braces of the definition `of` begin, or, below the site `under`, the
  /// place of its value: the values there are of `ty`, an object, an interface or a union.
  pub fn push_place(&mut self, of: DefId, ty: TyId, under: Option<SiteId>) -> PlaceId {
    let place = PlaceId::new(dense(self.places.len()));
    let from = dense(self.cases.len());
    self.places.push(PlaceRow {
      of,
      ty,
      under,
      cases: IdRange::new(from, from),
      item: None,
    });
    match under {
      Some(site) => self.sites[site.get() as usize].below = Below::Place(place),
      None => {
        debug_assert!(
          self.roots.last().is_none_or(|&(last, _)| last < of),
          "the definitions are planned in id order, and each once"
        );
        self.roots.push((of, place));
      }
    }
    place
  }

  /// Appends a case of `place`, the rest first: the one of the object types `types`, which meet
  /// `conditions` on their way, read by the fields of `object`, where it is one object's.
  pub fn push_case(
    &mut self,
    place: PlaceId,
    object: Option<TyId>,
    conditions: &[TypeExprId],
    types: &[TyId],
  ) -> CaseId {
    let case = CaseId::new(dense(self.cases.len()));
    let (sites, spreads) = (dense(self.sites.len()), dense(self.spreads.len()));
    let row = &mut self.places[place.get() as usize];
    row.cases = grown(row.cases, case.get());
    self.cases.push(CaseRow {
      place,
      object,
      conditions: pooled(&mut self.conditions, conditions),
      types: pooled(&mut self.types, types),
      sites: IdRange::new(sites, sites),
      spreads: IdRange::new(spreads, spreads),
    });
    case
  }

  /// Appends a site of `case`: the field `field`, or, with none, `__typename`, under `key`, of the type
  /// `ty`, and there in each of the ways `when`, or always with none.
  pub fn push_site(
    &mut self,
    case: CaseId,
    key: Sym,
    field: Option<MemberId>,
    ty: TyId,
    when: &[&[VariableIs]],
  ) -> SiteId {
    let site = SiteId::new(dense(self.sites.len()));
    let when = self.ways(when);
    let row = &mut self.cases[case.get() as usize];
    row.sites = grown(row.sites, site.get());
    self.sites.push(SiteRow {
      case,
      key,
      field,
      ty,
      when,
      below: Below::Nothing,
    });
    site
  }

  /// Appends a spread of `case`: the fragment `fragment`, which comes by the spread `through` where
  /// another fragment brings it, and is there in each of the ways `when`, or always with none.
  pub fn push_spread(
    &mut self,
    case: CaseId,
    fragment: DefId,
    through: Option<SpreadId>,
    when: &[&[VariableIs]],
  ) -> SpreadId {
    let spread = SpreadId::new(dense(self.spreads.len()));
    let when = self.ways(when);
    let row = &mut self.cases[case.get() as usize];
    row.spreads = grown(row.spreads, spread.get());
    self.spreads.push(SpreadRow {
      case,
      fragment,
      through,
      when,
    });
    spread
  }

  /// Says that `place` is all of the fragment of `spread`, and is read as that is.
  pub fn set_item(&mut self, place: PlaceId, spread: SpreadId) {
    self.places[place.get() as usize].item = Some(spread);
  }

  /// `when`, in the pools.
  fn ways(&mut self, when: &[&[VariableIs]]) -> Run {
    let ways: Vec<Run> = when
      .iter()
      .map(|way: &&[VariableIs]| pooled(&mut self.asked, way))
      .collect();
    pooled(&mut self.ways, &ways)
  }
}

/// `range`, one row longer: that of the row at `index`, which is the last of its table.
#[cfg(feature = "test-support")]
fn grown<Id>(range: IdRange<Id>, index: u32) -> IdRange<Id> {
  if range.is_empty() {
    return IdRange::new(index, index.saturating_add(1));
  }
  debug_assert_eq!(range.end(), index, "the rows of one owner stand together");
  IdRange::new(range.start(), index.saturating_add(1))
}

/// Appends `items` to `pool`: where they lie.
#[cfg(feature = "test-support")]
fn pooled<T: Copy>(pool: &mut Vec<T>, items: &[T]) -> Run {
  let start = dense(pool.len());
  pool.extend_from_slice(items);
  Run {
    start,
    len: dense(items.len()),
  }
}
