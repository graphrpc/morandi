//! Selections: what an operation and a fragment write in their braces, one after another as
//! written.

use core::fmt;

use derive_more::{IsVariant, TryUnwrap, Unwrap};
use tokora::diagnostic::Location;

use crate::graphqlx::id::{
  ApplicationId, DefId, IdRange, MemberId, SelectionId, Sym, TyId, TypeExprId, ValueId, dense,
};

use super::{
  Model,
  table::{PathRow, SelectionArgumentRow, SelectionRow},
  ty::Path,
};

/// What a selection is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, IsVariant, Unwrap, TryUnwrap)]
#[unwrap(ref, ref_mut)]
#[try_unwrap(ref, ref_mut)]
#[non_exhaustive]
pub enum SelectionKind {
  /// A field.
  Field(SelectedField),
  /// The spread of a fragment, `...Card`: the fragment. `None` for a path that names none, which
  /// was reported.
  Spread(Option<DefId>),
  /// An inline fragment, `... on Product { .. }`: the type behind its `on`, where it writes one.
  Inline(Option<TypeExprId>),
}

/// A field as it is selected: [`SelectionKind::Field`]'s payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SelectedField {
  pub(super) key: Sym,
  pub(super) name: Sym,
  pub(super) field: Option<MemberId>,
  pub(super) ty: TyId,
}

impl SelectedField {
  /// Its key in the answer: its alias, or its name.
  #[inline]
  pub const fn key(&self) -> Sym {
    self.key
  }

  /// Its name, as it is written.
  #[inline]
  pub const fn name(&self) -> Sym {
    self.name
  }

  /// The field of the type it stands in the braces of. `None` for `__typename`; for a name that is
  /// no field there; and where that type is not known, or was refused.
  #[inline]
  pub const fn field(&self) -> Option<MemberId> {
    self.field
  }

  /// The type of its value, under the type arguments of the type it stands in the braces of: the
  /// unresolved type where nothing is known of it.
  #[inline]
  pub const fn ty(&self) -> TyId {
    self.ty
  }
}

impl Model {
  /// The selection `id` names.
  ///
  /// # Panics
  ///
  /// If `id` is not one of this model's selections: an id belongs to the analysis that issued it.
  #[inline]
  pub fn selection(&self, id: SelectionId) -> Selection<'_> {
    assert!(
      (id.get() as usize) < self.selections.len(),
      "selection id {} is past the {} selections of this model",
      id.get(),
      self.selections.len()
    );
    Selection { model: self, id }
  }

  /// Every selection id: definition by definition in id order, and within one as it is written,
  /// each selection before those in its braces.
  #[inline]
  pub fn selections(&self) -> IdRange<SelectionId> {
    IdRange::new(0, dense(self.selections.len()))
  }
}

/// One selection of an operation or of a fragment, as it is written: a field, a spread or an inline
/// fragment.
///
/// `Copy`: it holds the model and an id, and everything it answers is borrowed from the model.
#[derive(Clone, Copy)]
pub struct Selection<'a> {
  model: &'a Model,
  id: SelectionId,
}

impl<'a> Selection<'a> {
  /// Its id.
  #[inline]
  pub const fn id(&self) -> SelectionId {
    self.id
  }

  /// What it is.
  #[inline]
  pub fn kind(&self) -> SelectionKind {
    self.row().kind
  }

  /// The operation or the fragment that writes it.
  #[inline]
  pub fn owner(&self) -> DefId {
    self.row().owner
  }

  /// Where a field's name is written, a spread's path, or an inline fragment's type condition; for
  /// one without a condition, its `...`.
  #[inline]
  pub fn location(&self) -> Location {
    self.row().location
  }

  /// The whole of it, from its alias to its last brace.
  #[inline]
  pub fn extent(&self) -> Location {
    self.row().extent
  }

  /// Where its braces are written: `None` for a field without any, and for a spread.
  #[inline]
  pub fn braces(&self) -> Option<Location> {
    self.row().braces
  }

  /// The path of a spread as it is written, `cards::Card` or what an `as` calls it, whatever it
  /// names: `None` for a field and for an inline fragment.
  #[inline]
  pub fn path(&self) -> Option<Path<'a>> {
    let row = self.row().path?;
    Some(Path::of(self.model, row))
  }

  /// Where a spread's path is written: `None` for a field and for an inline fragment.
  #[inline]
  pub fn path_location(&self) -> Option<Location> {
    self.row().path.map(|row: PathRow| row.location)
  }

  /// The arguments that a field writes, in written order; none for any other kind.
  #[inline]
  pub fn arguments(&self) -> impl ExactSizeIterator<Item = SelectionArgument<'a>> + use<'a> {
    let model: &'a Model = self.model;
    self
      .row()
      .arguments
      .of(&model.selection_arguments)
      .iter()
      .map(move |row: &SelectionArgumentRow| SelectionArgument { model, row })
  }

  /// The directive applications on it, in order.
  #[inline]
  pub fn applications(&self) -> &'a [ApplicationId] {
    let model: &'a Model = self.model;
    self.row().applications.of(&model.selection_applications)
  }

  /// The selections in its braces, each with what lies in it skipped.
  #[inline]
  pub fn selections(&self) -> Selections<'a> {
    Selections {
      model: self.model,
      next: self.id.get().saturating_add(1),
      end: self.row().after,
    }
  }

  fn row(&self) -> &'a SelectionRow {
    let model: &'a Model = self.model;
    &model.selections[self.id.get() as usize]
  }
}

impl fmt::Debug for Selection<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Selection")
      .field("id", &self.id)
      .field("kind", &self.kind())
      .field("location", &self.location())
      .finish()
  }
}

/// The selections of one pair of braces, in written order.
#[derive(Clone)]
pub struct Selections<'a> {
  model: &'a Model,
  next: u32,
  end: u32,
}

impl<'a> Selections<'a> {
  /// The selections of `model` in the ids `within`, which one pair of braces writes.
  pub(super) fn of(model: &'a Model, within: IdRange<SelectionId>) -> Self {
    Self {
      model,
      next: within.start(),
      end: within.end(),
    }
  }
}

impl<'a> Iterator for Selections<'a> {
  type Item = Selection<'a>;

  fn next(&mut self) -> Option<Selection<'a>> {
    if self.next >= self.end {
      return None;
    }
    let id = SelectionId::new(self.next);
    let selection = self.model.selection(id);
    self.next = selection.row().after;
    Some(selection)
  }
}

impl core::iter::FusedIterator for Selections<'_> {}

impl fmt::Debug for Selections<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_list().entries(self.clone()).finish()
  }
}

/// One argument that a selected field writes.
#[derive(Clone, Copy)]
pub struct SelectionArgument<'a> {
  model: &'a Model,
  row: &'a SelectionArgumentRow,
}

impl<'a> SelectionArgument<'a> {
  /// Its name's symbol.
  #[inline]
  pub(crate) const fn sym(&self) -> Sym {
    self.row.name
  }

  /// Its name, as it is written.
  #[inline]
  pub fn name(&self) -> &'a str {
    let model: &'a Model = self.model;
    model.name(self.row.name)
  }

  /// Where its name is written.
  #[inline]
  pub const fn location(&self) -> Location {
    self.row.location
  }

  /// The argument of the field that it gives. `None` for a name that the field takes none of, and
  /// where the field itself is none.
  #[inline]
  pub const fn argument(&self) -> Option<MemberId> {
    self.row.argument
  }

  /// The type of that argument, under the type arguments of the type that the field is selected
  /// from: `None` where nothing is known of it, which was reported.
  #[inline]
  pub const fn ty(&self) -> Option<TyId> {
    self.row.ty
  }

  /// Its value, coerced against that type, or `None` where there is no such argument.
  #[inline]
  pub const fn value(&self) -> Option<ValueId> {
    self.row.value
  }
}

impl fmt::Debug for SelectionArgument<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("SelectionArgument")
      .field("name", &self.name())
      .field("argument", &self.argument())
      .finish()
  }
}
