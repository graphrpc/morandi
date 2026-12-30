//! The families of accessors that are written where they are asked for.

/// A family of the methods of a struct's fields, or of the variants of an enum of values, which a run
/// writes where [`CodegenOptions::with_accessors`](crate::CodegenOptions::with_accessors) or the
/// schema's `@rust(accessors:)` asks for it.
///
/// What a type always has is not among them: `new`, the getter `x()` and `into_x()` of each field,
/// and `with_x` of each field that `new` does not take, with `maybe_with_x` where only that can write
/// its null; and `is_x` of each variant. So every value can be made and read, whatever is asked for.
///
/// A family is written on each field whose type has a use for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Accessor {
  /// `x_mut()`, the view of the field, to be changed.
  Mut,
  /// `x_ref()`, the field as it is stored.
  Ref,
  /// `x_ref_mut()`, the field as it is stored, to be changed.
  RefMut,
  /// `set_x(value)`.
  Set,
  /// `with_x(value)`, on the fields that `new` takes too.
  With,
  /// `update_x(f)`.
  Update,
  /// `clear_x()`.
  Clear,
  /// `without_x()`.
  Without,
  /// `take_x()`.
  Take,
  /// `maybe_set_x(value)`, on a field that can be null.
  MaybeSet,
  /// `maybe_with_x(value)`, on each field that can be null.
  MaybeWith,
  /// `toggle_x()`, on a `bool`.
  Toggle,
  /// `set_x_if(condition)`, on a `bool`.
  SetIf,
  /// `with_x_if(condition)`, on a `bool`.
  WithIf,
  /// The methods of a list's elements: `push_x`, `x_iter`, `x_len` and the others.
  Vec,
  /// The methods of a map's entries: `insert_x`, `x_get` and the others.
  Map,
  /// The methods of a set's members: `insert_x`, `x_contains` and the others.
  Members,
  /// `unwrap_x()`, `unwrap_x_ref()` and `unwrap_x_mut()` of a variant.
  Unwrap,
  /// `try_unwrap_x()`, `try_unwrap_x_ref()` and `try_unwrap_x_mut()` of a variant.
  TryUnwrap,
}

impl Accessor {
  /// Every family, in the order in which a method's name is given away.
  pub const ALL: [Self; 19] = [
    Self::Mut,
    Self::Ref,
    Self::RefMut,
    Self::Set,
    Self::With,
    Self::Update,
    Self::Clear,
    Self::Without,
    Self::Take,
    Self::MaybeSet,
    Self::MaybeWith,
    Self::Toggle,
    Self::SetIf,
    Self::WithIf,
    Self::Vec,
    Self::Map,
    Self::Members,
    Self::Unwrap,
    Self::TryUnwrap,
  ];

  /// The word that names the family in a schema's `@rust(accessors:)` and in a manifest: vitrina's.
  pub const fn word(self) -> &'static str {
    match self {
      Self::Mut => "mut",
      Self::Ref => "ref",
      Self::RefMut => "ref_mut",
      Self::Set => "set",
      Self::With => "with",
      Self::Update => "update",
      Self::Clear => "clear",
      Self::Without => "without",
      Self::Take => "take",
      Self::MaybeSet => "maybe_set",
      Self::MaybeWith => "maybe_with",
      Self::Toggle => "toggle",
      Self::SetIf => "set_if",
      Self::WithIf => "with_if",
      Self::Vec => "vec",
      Self::Map => "map",
      Self::Members => "members",
      Self::Unwrap => "unwrap",
      Self::TryUnwrap => "try_unwrap",
    }
  }

  /// The family that `word` names, or `None` when it names none.
  pub fn from_word(word: &str) -> Option<Self> {
    Self::ALL.into_iter().find(|one| one.word() == word)
  }
}

/// A set of [`Accessor`]s.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Accessors(u32);

impl Accessors {
  /// Whether `family` is among them.
  pub(crate) const fn has(self, family: Accessor) -> bool {
    self.0 & Self::bit(family) != 0
  }

  /// Each of them, in [`Accessor::ALL`]'s order.
  pub(crate) fn iter(self) -> impl Iterator<Item = Accessor> {
    Accessor::ALL.into_iter().filter(move |&one| self.has(one))
  }

  const fn bit(family: Accessor) -> u32 {
    1 << family as u32
  }
}

impl FromIterator<Accessor> for Accessors {
  fn from_iter<I: IntoIterator<Item = Accessor>>(families: I) -> Self {
    let bits = families.into_iter().map(Self::bit);
    Self(bits.fold(0, |all, one| all | one))
  }
}

#[cfg(test)]
mod tests;
