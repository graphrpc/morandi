//! `SafeIdent`: each Rust identifier morandi-codegen makes of a schema's name, spelled for Rust 2024,
//! the output's edition.
//!
//! A name is spelled as it is, but where Rust 2024 does not take it as written:
//!
//! - a strict or reserved keyword a raw identifier may spell, `type` or `gen`, is written raw:
//!   `r#type`;
//! - `self`, `Self`, `super`, `crate` and `_`, which no raw identifier spells, take a `_` after
//!   them: `self_`, `Self_`, `super_`, `crate_` and `__`.
//!
//! The rule is fixed, so the same name is always the same spelling. Two names one scope holds that
//! reach one spelling, a renamed `self` and a sibling `self_` among them, are a collision, which
//! the tree refuses.

use heck::{ToShoutySnakeCase, ToSnakeCase, ToUpperCamelCase};
use proc_macro2::{Ident, TokenStream};
use quote::ToTokens;
use syn::ext::IdentExt;

use crate::keyword;

/// The names no raw identifier spells, which take a `_` after them.
const UNRAW: [&str; 5] = ["self", "Self", "super", "crate", "_"];

/// Why [`SafeIdent`] refused to make a Rust identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BadIdent {
  /// The name becomes no Rust identifier, raw or not.
  Unspellable,
  /// The resulting identifier starts with the reserved `__Morandi` or `__morandi` prefix.
  Reserved(Ident),
}

/// A Rust identifier made of a schema's name: the name as the schema writes it, and its spelling.
/// Two are equal when their spellings are.
#[derive(Clone, Debug)]
pub(crate) struct SafeIdent {
  /// The name as the schema writes it.
  original: String,
  /// Its spelling in Rust 2024.
  ident: Ident,
}

impl SafeIdent {
  /// `name` as it is written, but for the module's rules: what a type is named.
  pub(crate) fn as_written(name: &str) -> Result<Self, BadIdent> {
    Self::spell(name, name)
  }

  /// `name` in snake_case, but for the module's rules: what a module, field or input field is
  /// named. Where snake_case leaves no identifier, as it leaves nothing of `_`, the name as it is
  /// written.
  pub(crate) fn snake_case(name: &str) -> Result<Self, BadIdent> {
    match Self::spell(name, &name.to_snake_case()) {
      Err(BadIdent::Unspellable) => Self::spell(name, name),
      other => other,
    }
  }

  /// `name` in UpperCamelCase, but for the module's rules: what an enum value or a `@oneOf`
  /// field's variant is named. Where UpperCamelCase leaves no identifier, as it leaves nothing of
  /// `_`, the name as it is written.
  pub(crate) fn upper_camel_case(name: &str) -> Result<Self, BadIdent> {
    match Self::spell(name, &name.to_upper_camel_case()) {
      Err(BadIdent::Unspellable) => Self::spell(name, name),
      other => other,
    }
  }

  /// `name` in SCREAMING_SNAKE_CASE, but for the module's rules: what a constant's item is named.
  /// Where that leaves no identifier, the name as it is written.
  pub(crate) fn shouty_snake_case(name: &str) -> Result<Self, BadIdent> {
    match Self::spell(name, &name.to_shouty_snake_case()) {
      Err(BadIdent::Unspellable) => Self::spell(name, name),
      other => other,
    }
  }

  /// `original`, spelled explicitly as `ident` (from an `@rust(name:)` escape or external record).
  pub(crate) fn from_override(original: &str, ident: Ident) -> Result<Self, BadIdent> {
    Self::finish(original, ident)
  }

  /// `original`, spelled from `text` by the module's rules; `Err(BadIdent::Unspellable)` when
  /// `text` is no identifier, raw or not, and `Err(BadIdent::Reserved(_))` when the resulting
  /// identifier starts with the reserved `__Morandi` or `__morandi` prefix.
  fn spell(original: &str, text: &str) -> Result<Self, BadIdent> {
    let parse = |text: &str| syn::parse_str::<Ident>(text).ok();
    let raw = || parse(&format!("r#{text}"));
    let ident = if UNRAW.contains(&text) {
      parse(&format!("{text}_"))
    } else if keyword::unread(text) {
      raw()
    } else {
      parse(text).or_else(raw)
    }
    .ok_or(BadIdent::Unspellable)?;
    Self::finish(original, ident)
  }

  /// Checks `ident` against the reserved prefix before constructing a [`SafeIdent`].
  fn finish(original: &str, ident: Ident) -> Result<Self, BadIdent> {
    if keyword::is_reserved_name(&ident.unraw().to_string()) {
      return Err(BadIdent::Reserved(ident));
    }
    Ok(Self {
      original: original.to_owned(),
      ident,
    })
  }

  /// The spelling.
  #[inline]
  pub(crate) fn ident(&self) -> &Ident {
    &self.ident
  }

  /// The spelling, owned.
  #[inline]
  pub(crate) fn into_ident(self) -> Ident {
    self.ident
  }

  /// The name as the schema writes it.
  #[inline]
  pub(crate) fn original(&self) -> &str {
    &self.original
  }
}

impl PartialEq for SafeIdent {
  fn eq(&self, other: &Self) -> bool {
    self.ident == other.ident
  }
}

impl Eq for SafeIdent {}

impl ToTokens for SafeIdent {
  fn to_tokens(&self, tokens: &mut TokenStream) {
    self.ident.to_tokens(tokens);
  }
}

#[cfg(test)]
mod tests;
