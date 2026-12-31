//! What a selection means for the objects of one type, as rows that each of them is made from.
//!
//! Within one execution, what draft §6.3 collects for an object hangs on two things: the document's
//! fields whose selection sets it collects, and the object's type. For a list of a thousand products
//! both are the same, so the selection is collected for the first of them and written down, and the
//! others are made from what is written.
//!
//! - A [`Site`] is one field of a collected selection: a response key, the schema's field behind it,
//!   and the document's fields that merged into it. Every position names the site it was made from,
//!   and an element of a list names its list's.
//! - A [`Collected`] is one collected selection: the site whose objects it is for, their type, and
//!   its fields, which are sites that stand side by side.
//!
//! # The rows are of one execution
//!
//! There is a third thing that a collected selection hangs on: what the variables are that a `@skip`
//! or an `@include` in it reads. Draft §6.1 coerces those once for an operation, and
//! [`Values::variable`](crate::Values::variable) holds a driver to one answer throughout an
//! execution. Each source event is an execution of its own and pays for its own rows, so
//! [`reset`](super::ExecState::reset) clears them.
//!
//! # They save work and no charge
//!
//! A row is stored once and charged each time an object is made from it: the positions, the metadata
//! entries, and the visits that collecting it again would take, which are its
//! [`price`](Collected::price). So a response that would fit its ceilings with a selection collected
//! for every object fits them with one row for all. Where one does not fit the visits, another field
//! can be the one that is refused, since the price is the least that collecting again can take.

use std::vec::Vec;

use morandi_compiler::schema::{FieldRow, PackedType, TypeId};
use morandi_parser::graphql::ast::Field;

use crate::{
  hold::Store,
  response::{FlatRun, NONE},
};

#[cfg(test)]
pub(super) mod tests;

/// The row of the root's site, which no field has:
/// [`Schema::field_at`](morandi_compiler::schema::Schema::field_at) answers `None` for it.
const NO_ROW: FieldRow = FieldRow::new(NONE);

/// Which field a [`FieldRequest`](crate::FieldRequest) asks for, as a number.
///
/// Two requests of one execution that have the same number ask for one field: they have the same
/// [`row`](crate::FieldRequest::row), and the same fields of the document merged into it. So a
/// driver that reads a field's arguments once, or gathers the parents of one call, can keep what it
/// knows of the field in a list by the number. An execution numbers from zero and leaves none out,
/// and it has no more numbers than positions, which
/// [`Limits::max_response_slots`](crate::Limits::max_response_slots) bounds.
///
/// **Two numbers can stand for one field as well.** The executor numbers what it collects, and a
/// fragment that two selections spread is collected for each of them. A driver to which that
/// matters compares the fields themselves, once for each number.
///
/// A number says nothing in another execution, and a source event of a subscription is one of its
/// own: [`ReqId::epoch`](crate::ReqId::epoch) tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FieldSite(u32);

impl FieldSite {
  /// The root's, which is the first site of every execution.
  pub(super) const ROOT: Self = Self(0);

  #[inline]
  pub(super) const fn new(number: u32) -> Self {
    Self(number)
  }

  /// Returns the number.
  #[inline]
  pub const fn get(self) -> u32 {
    self.0
  }

  #[inline]
  const fn index(self) -> usize {
    self.0 as usize
  }
}

/// How a field is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Class {
  /// The driver is asked for it.
  Offered,
  /// The driver reads it off its parent, and it is a leaf.
  Leaf,
  /// The driver reads it off its parent, and it is an object or a list.
  Read,
  /// It is `__typename`, and this interned name is its answer.
  TypeName(u32),
  /// Draft §4's introspection answers it from the schema.
  Meta,
}

/// One field that a selection has for the objects of one type.
#[derive(Debug, Clone, Copy)]
pub(super) struct Site {
  /// The field's row in the schema.
  pub(super) row: FieldRow,
  /// The object type the field was selected on, for a `Type.field` message.
  pub(super) parent: TypeId,
  /// The field's declared type.
  pub(super) ty: PackedType,
  /// Its response key, an id of the interner.
  pub(super) key: u32,
  pub(super) class: Class,
  /// The fields of the document that merged into it, in document order: a run of
  /// [`Plan::merged`]. Draft §6.4 takes the name and the arguments from the first of them. Empty
  /// for the root alone, which has no field.
  pub(super) merged: FlatRun,
  /// Where their spans begin in the executor's `locations`, one for each of them and in the same
  /// order: draft §7.1.2's `locations` for an error raised at any position of this site.
  ///
  /// A second place rather than a reading of `merged`, because an [`Error`](crate::Error) is
  /// deliberately not generic over the source type `S` and so cannot reach a `Field<S>`.
  pub(super) located: u32,
  /// What was collected first for its objects, or [`NONE`]. See [`Plan::find`].
  collected: u32,
}

impl Site {
  /// A field that nothing was collected for yet.
  #[inline]
  pub(super) const fn new(
    row: FieldRow,
    parent: TypeId,
    ty: PackedType,
    key: u32,
    class: Class,
    merged: FlatRun,
    located: u32,
  ) -> Self {
    Self {
      row,
      parent,
      ty,
      key,
      class,
      merged,
      located,
      collected: NONE,
    }
  }

  /// The root's site: no field, and so no response key, no merged fields and no spans.
  #[inline]
  pub(super) const fn root(ty: PackedType) -> Self {
    Self::new(
      NO_ROW,
      ty.base_id(),
      ty,
      NONE,
      Class::Offered,
      FlatRun { start: 0, len: 0 },
      0,
    )
  }

  /// Returns the spans of its merged fields, as a run of the executor's `locations`.
  #[inline]
  pub(super) const fn locations(&self) -> FlatRun {
    FlatRun {
      start: self.located,
      len: self.merged.len,
    }
  }
}

/// What draft §6.3 collected at one site for the objects of one type.
#[derive(Debug, Clone, Copy)]
pub(super) struct Collected {
  site: FieldSite,
  ty: TypeId,
  /// Its fields in the order of the response: the first site, and how many follow one another.
  pub(super) fields: FlatRun,
  /// The visits that each later use is charged: what collecting it again would take if every
  /// response key stood first in its bucket. See
  /// [`Visits::repeatable`](crate::collect::Visits::repeatable).
  pub(super) price: u32,
  /// The metadata entries that each use is charged.
  pub(super) metadata: u32,
  /// How many of its fields the driver reads off the object.
  pub(super) read: u32,
  /// What was collected for other types and is found by way of this one. See [`Plan::find`].
  next: [u32; 2],
}

impl Collected {
  /// A collected selection that no other is linked to yet.
  #[inline]
  pub(super) const fn new(
    site: FieldSite,
    ty: TypeId,
    fields: FlatRun,
    price: u32,
    metadata: u32,
    read: u32,
  ) -> Self {
    Self {
      site,
      ty,
      fields,
      price,
      metadata,
      read,
      next: [NONE; 2],
    }
  }
}

/// How far each table of a [`Plan`] reached. See [`Plan::restore`].
#[derive(Debug, Clone, Copy)]
pub(super) struct PlanMark {
  sites: usize,
  collected: usize,
  merged: usize,
}

/// What each buffer of a [`Plan`] is holding.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PlanCapacity {
  pub(super) sites: usize,
  pub(super) collected: usize,
  pub(super) merged: usize,
}

/// The rows of one execution. See the module.
pub(super) struct Plan<'h, S: 'h, St: Store<'h>> {
  sites: Vec<Site>,
  collected: Vec<Collected>,
  /// The fields of the document that merged into each site, one run behind the other.
  pub(super) merged: Vec<St::Stored<Field<S>>>,
  /// Whether [`find`](Self::find) answers nothing, so that every object has its selection collected
  /// for itself: what a test holds the shared rows against.
  #[cfg(test)]
  anew: bool,
}

impl<'h, S: 'h, St: Store<'h>> Plan<'h, S, St> {
  /// A plan without rows.
  pub(super) const fn new() -> Self {
    Self {
      sites: Vec::new(),
      collected: Vec::new(),
      merged: Vec::new(),
      #[cfg(test)]
      anew: false,
    }
  }

  /// Makes room for `fields` sites, into which `merged` fields of the document merge.
  pub(super) fn reserve(&mut self, fields: usize, merged: usize) {
    self.sites.reserve(fields);
    self.collected.reserve(fields);
    self.merged.reserve(merged);
  }

  /// Empties every table and keeps its room.
  pub(super) fn clear(&mut self) {
    self.sites.clear();
    self.collected.clear();
    self.merged.clear();
  }

  /// Returns the row of `site`.
  #[inline]
  pub(super) fn site(&self, site: FieldSite) -> &Site {
    &self.sites[site.index()]
  }

  /// Returns how many sites there are, which is where the next one will stand.
  #[inline]
  pub(super) fn site_count(&self) -> u32 {
    self.sites.len() as u32
  }

  /// Adds a site.
  #[inline]
  pub(super) fn push_site(&mut self, site: Site) {
    self.sites.push(site);
  }

  /// Iterates the sites of `fields` with their rows.
  #[inline]
  pub(super) fn sites(&self, fields: FlatRun) -> impl Iterator<Item = (FieldSite, &Site)> {
    let sites = self.sites[fields.range()].iter().enumerate();
    sites.map(move |(at, site)| (FieldSite::new(fields.start + at as u32), site))
  }

  /// Returns the number of what was collected at `site` for the objects of `ty`.
  ///
  /// The collected selections of one site are a tree by the bits of a type's number, the lowest
  /// first: at each one that is for another type, the next bit says which of its two links to
  /// follow. So a search takes no more steps than the schema's largest number of a type has bits, and
  /// one, in whatever order the types came. A request moves that number no more than a driver does,
  /// so the steps are not charged.
  #[inline]
  pub(super) fn find(&self, site: FieldSite, ty: TypeId) -> Option<u32> {
    #[cfg(test)]
    if self.anew {
      return None;
    }
    let mut at = self.site(site).collected;
    let mut bits = ty.get();
    // `NONE` is past the end of every table.
    while let Some(row) = self.collected.get(at as usize) {
      if row.ty == ty {
        return Some(at);
      }
      at = row.next[(bits & 1) as usize];
      bits >>= 1;
    }
    None
  }

  /// Adds a collected selection, for [`find`](Self::find) to find, and returns its number. One that
  /// is there already for its site and type stays the one that is found.
  pub(super) fn push_collected(&mut self, row: Collected) -> u32 {
    let id = self.collected.len() as u32;
    if let Some(link) = self.link(row.site, row.ty, NONE) {
      *link = id;
    }
    self.collected.push(row);
    id
  }

  /// Returns the collected selection that has the number `id`.
  #[inline]
  pub(super) fn collected(&self, id: u32) -> &Collected {
    &self.collected[id as usize]
  }

  /// Where the tables stand, for [`restore`](Self::restore).
  #[inline]
  pub(super) fn mark(&self) -> PlanMark {
    PlanMark {
      sites: self.sites.len(),
      collected: self.collected.len(),
      merged: self.merged.len(),
    }
  }

  /// Returns how many sites were added after `mark`.
  #[inline]
  pub(super) fn sites_since(&self, mark: &PlanMark) -> usize {
    self.sites.len() - mark.sites
  }

  /// Takes back every row that was added after `mark`.
  ///
  /// The rows before it stay as good as they were: a row points at none that is newer, but for the
  /// links that [`find`](Self::find) follows, and those are taken out here. Newest first, since one
  /// is only ever linked below an older one.
  pub(super) fn restore(&mut self, mark: PlanMark) {
    for id in (mark.collected..self.collected.len()).rev() {
      let Collected { site, ty, .. } = self.collected[id];
      // A site after the mark goes with its links.
      if site.index() < mark.sites
        && let Some(link) = self.link(site, ty, id as u32)
      {
        *link = NONE;
      }
    }
    self.collected.truncate(mark.collected);
    self.sites.truncate(mark.sites);
    self.merged.truncate(mark.merged);
  }

  /// The link that holds `target` on the way that [`find`](Self::find) goes for `ty`, which for
  /// [`NONE`] is the place of a new one. `None` where the way ends before it.
  fn link(&mut self, site: FieldSite, ty: TypeId, target: u32) -> Option<&mut u32> {
    let mut at = self.site(site).collected;
    if at == target {
      return Some(&mut self.sites[site.index()].collected);
    }
    let mut bits = ty.get();
    loop {
      let row = self.collected.get(at as usize)?;
      if row.ty == ty {
        return None;
      }
      let side = (bits & 1) as usize;
      if row.next[side] == target {
        return Some(&mut self.collected[at as usize].next[side]);
      }
      at = row.next[side];
      bits >>= 1;
    }
  }

  #[cfg(test)]
  pub(super) fn capacity(&self) -> PlanCapacity {
    PlanCapacity {
      sites: self.sites.capacity(),
      collected: self.collected.capacity(),
      merged: self.merged.capacity(),
    }
  }
}
