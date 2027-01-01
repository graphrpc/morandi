//! Descriptions as rustdoc.
//!
//! Schema descriptions are passed to rustdoc verbatim without rewriting Markdown. [`is_plain`]
//! classifies whether a doc block can be printed as ordinary `///` (or `//!` for a module) without
//! triggering rustdoc lints or doctests; any other block is emitted at the printing boundary
//! ([`crate::print`]) as one `#[cfg_attr(not(doctest), doc = "…")]` under an outermost
//! `#[allow(rustdoc::all)]`.

use std::collections::BTreeMap;

use morandi_compiler::graphqlx::{Analysis, Bound, Def, DefKind, Member, PackageKind, SourceId};
use proc_macro2::Span;
use syn::{AttrStyle, Attribute, Expr, ExprLit, Ident, Lit, Meta, MetaNameValue, Path};
use tokora::diagnostic::Location;

use crate::{GenCx, locate, outline::Whose, print, walk::Kind};

/// The docs of an item the base makes for `def`: its description lines; `note`, a line on this
/// item; and last where the schema defines it, when the run records that. A blank line stands
/// between each two.
pub(crate) fn of_definition(cx: &GenCx<'_, '_>, def: Def<'_>, note: Option<&str>) -> Vec<String> {
  let tables = cx.tables();
  let mut docs = def
    .description()
    .map(|description| lines(description.text()))
    .unwrap_or_default();
  for line in note
    .into_iter()
    .chain(tables.defined_at(Whose::Def(def.id())))
  {
    if !docs.is_empty() {
      docs.push(String::new());
    }
    docs.push(line.to_owned());
  }
  docs
}

/// The docs of the struct of the arguments of `field`: whose they are, and where the schema defines
/// the field, when the run records that. The field's own description is of its value.
pub(crate) fn of_arguments(cx: &GenCx<'_, '_>, field: Member<'_>) -> Vec<String> {
  let mut docs = vec![format!(
    "The arguments of `{}`.",
    Whose::Arguments(field.id()).shown(cx.model())
  )];
  if let Some(line) = cx.tables().defined_at(Whose::Arguments(field.id())) {
    docs.extend([String::new(), line.to_owned()]);
  }
  docs
}

/// `#[doc = " line"]`, which prints as `/// line`, its literal escaped as rustc hands that doc
/// comment to a procedural macro ([`print::lexer::doc_literal`]); an empty line prints as `///`.
pub(crate) fn attribute(line: &str) -> Attribute {
  let text = if line.is_empty() {
    String::new()
  } else {
    format!(" {line}")
  };
  Attribute {
    pound_token: Default::default(),
    style: AttrStyle::Outer,
    bracket_token: Default::default(),
    meta: Meta::NameValue(MetaNameValue {
      path: Path::from(Ident::new("doc", Span::call_site())),
      eq_token: Default::default(),
      value: Expr::Lit(ExprLit {
        attrs: Vec::new(),
        lit: Lit::new(print::lexer::doc_literal(&text)),
      }),
    }),
  }
}

/// The line that says where each definition of a supplied package is defined, for each whose text
/// `texts` binds; and with `fields`, where each field with arguments of an object and an interface
/// is, for the struct of those.
pub(crate) fn defined_at(
  analysis: &Analysis,
  texts: &Bound<'_>,
  fields: bool,
) -> BTreeMap<Whose, String> {
  let model = analysis.model();
  let mut places: Vec<(Whose, Location)> = Vec::new();
  for id in model.defs() {
    let def = model.def(id);
    places.push((Whose::Def(id), def.location()));
    let kind = match def.kind() {
      DefKind::Object if fields => Kind::Object,
      DefKind::Interface if fields => Kind::Interface,
      _ => continue,
    };
    for field in kind.members(def) {
      #[cfg(test)]
      crate::steps::tick();
      let member = model.member(field);
      if !member.arguments().is_empty() {
        places.push((Whose::Arguments(field), member.location()));
      }
    }
  }
  let mut items = Vec::new();
  let mut locations: Vec<Location> = Vec::new();
  for (whose, at) in places {
    let Some(package) = analysis.sources().written_by(at) else {
      continue;
    };
    if matches!(
      model.package(package).kind(),
      PackageKind::Root | PackageKind::Dependency
    ) {
      items.push((whose, package));
      locations.push(at);
    }
  }

  let positions = locate::locate_all(&locations, texts);
  let mut lines = BTreeMap::new();
  for (((whose, package), at), position) in items.into_iter().zip(locations).zip(positions) {
    let (Some(position), Some(path)) = (position, texts.path(SourceId::new(at.source()))) else {
      continue;
    };
    let other = (package != model.root_package()).then(|| model.package(package).name());
    let written = locate::written(path, Some(position), other, inline_code_span);
    lines.insert(whose, format!("Defined at {written}."));
  }
  lines
}

/// Splits a schema description into verbatim lines without rewriting or unindenting.
pub(crate) fn lines(text: &str) -> Vec<String> {
  if text.is_empty() {
    Vec::new()
  } else {
    text.split('\n').map(str::to_owned).collect()
  }
}

/// Whether `text` is a plain doc block that can print as `///` (or `//!` for a module) without
/// suppressing rustdoc lints or doctests.
///
/// A block is plain iff a single linear scan finds none of:
/// - three backticks (`` ``` ``) or three tildes (`~~~`) in a row,
/// - a tab (`\t`) or any whitespace other than ASCII space (`' '`) and line feed (`'\n'`),
/// - three ASCII spaces (`   `) in a row,
/// - an ASCII space at the end of a line (before `'\n'` or at the end of `text`),
/// - `[`, `<`, `|`, or `://`,
/// - a bidi control character refused in comments ([`print::holds_controls`]).
pub(crate) fn is_plain(text: &str) -> bool {
  let mut backticks = 0u8;
  let mut tildes = 0u8;
  let mut spaces = 0u8;
  // Automaton for `://`: 0 = idle, 1 = `:`, 2 = `:/`.
  let mut scheme = 0u8;
  let mut prev_space = false;

  for ch in text.chars() {
    match ch {
      '`' => {
        backticks += 1;
        if backticks == 3 {
          return false;
        }
        tildes = 0;
        spaces = 0;
        scheme = 0;
        prev_space = false;
      }
      '~' => {
        tildes += 1;
        if tildes == 3 {
          return false;
        }
        backticks = 0;
        spaces = 0;
        scheme = 0;
        prev_space = false;
      }
      ' ' => {
        spaces += 1;
        if spaces == 3 {
          return false;
        }
        backticks = 0;
        tildes = 0;
        scheme = 0;
        prev_space = true;
      }
      '\n' => {
        if prev_space {
          return false;
        }
        backticks = 0;
        tildes = 0;
        spaces = 0;
        scheme = 0;
        prev_space = false;
      }
      '[' | '<' | '|' => return false,
      ':' => {
        backticks = 0;
        tildes = 0;
        spaces = 0;
        scheme = 1;
        prev_space = false;
      }
      '/' => {
        backticks = 0;
        tildes = 0;
        spaces = 0;
        scheme = match scheme {
          1 => 2,
          2 => return false,
          _ => 0,
        };
        prev_space = false;
      }
      c if c.is_whitespace() => return false,
      '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => return false,
      _ => {
        backticks = 0;
        tildes = 0;
        spaces = 0;
        scheme = 0;
        prev_space = false;
      }
    }
  }
  !prev_space
}

/// Encodes `text` as a single-line CommonMark inline code span whose backtick delimiter cannot be
/// closed by `text` and whose contents contain no line breaks.
pub(crate) fn inline_code_span(text: &str) -> String {
  let mut single_line = String::with_capacity(text.len());
  for ch in text.chars() {
    match ch {
      '\n' => single_line.push_str("\\n"),
      '\r' => single_line.push_str("\\r"),
      '\t' => single_line.push_str("\\t"),
      other => single_line.push(other),
    }
  }
  if single_line.is_empty() {
    return String::from("` `");
  }
  let mut max_ticks = 0usize;
  let mut cur_ticks = 0usize;
  for byte in single_line.bytes() {
    if byte == b'`' {
      cur_ticks += 1;
      if cur_ticks > max_ticks {
        max_ticks = cur_ticks;
      }
    } else {
      cur_ticks = 0;
    }
  }
  let delim: String = core::iter::repeat_n('`', max_ticks + 1).collect();
  let needs_pad = single_line.starts_with('`')
    || single_line.ends_with('`')
    || (single_line.starts_with(' ')
      && single_line.ends_with(' ')
      && single_line.bytes().any(|b| b != b' '));
  if needs_pad {
    format!("{delim} {single_line} {delim}")
  } else {
    format!("{delim}{single_line}{delim}")
  }
}

#[cfg(test)]
mod tests;
