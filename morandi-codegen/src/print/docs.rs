//! Token-level documentation normalizer at the printing boundary.
//!
//! Edits emitted [`TokenStream`]s directly without parsing or re-serializing items, so non-doc
//! tokens keep their exact spacing and spans:
//! - A doc block is a run of neighbouring literal `#[doc = "…"]` (or `#![doc = "…"]`) attributes;
//!   any other attribute (`cfg_attr`, `include_str!`, etc.) ends the run and stays untouched.
//! - Plain runs stay untouched; non-plain runs are replaced in place by one
//!   `#[cfg_attr(not(doctest), doc = "…")]` (or inner `#![...]`).
//! - `#[allow(rustdoc::all)]` stands once behind all outer attributes of each outermost item that
//!   contains a rewritten block (walking through module bodies so their items are outermost).
//! - Macro arguments are never entered.

use proc_macro2::{Delimiter, Group, Ident, Punct, Spacing, Span, TokenStream, TokenTree};
use syn::{Attribute, LitStr, Meta};

use crate::docs::{is_plain, lines};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
  Outer,
  Inner,
}

/// Prints a module's description before `pub mod` at `indent`: plain descriptions as `///` lines,
/// non-plain descriptions as `#[cfg_attr(not(doctest), doc = "…")]` followed by
/// `#[allow(rustdoc::all)]`.
pub(crate) fn write_module_docs(indent: &str, text: &str) -> String {
  if is_plain(text) {
    let mut out = String::new();
    for line in lines(text) {
      out.push_str(indent);
      out.push_str("///");
      if !line.is_empty() {
        out.push(' ');
        out.push_str(&line);
      }
      out.push('\n');
    }
    return out;
  }
  let lit = escaped_literal(text);
  format!("{indent}#[cfg_attr(not(doctest), doc = {lit})]\n{indent}#[allow(rustdoc::all)]\n")
}

/// Rewrites non-plain literal doc runs in `tokens` and places `#[allow(rustdoc::all)]` behind the
/// outer attributes of each affected outermost item. Returns `None` when nothing changed.
pub(crate) fn rewrite(tokens: &TokenStream) -> Option<TokenStream> {
  let trees: Vec<TokenTree> = tokens.clone().into_iter().collect();
  let (out, changed) = rewrite_item(&trees);
  changed.then(|| out.into_iter().collect())
}

/// Whether `attr` is strictly `#[cfg_attr(not(doctest), doc = "<str>")]` (or inner `#![...]`),
/// which prettyplease may print safely.
pub(crate) fn is_cfg_attr_not_doctest_doc(attr: &Attribute) -> bool {
  let Meta::List(list) = &attr.meta else {
    return false;
  };
  if !list.path.is_ident("cfg_attr") {
    return false;
  }
  let trees: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
  let [
    TokenTree::Ident(not_kw),
    TokenTree::Group(pred),
    TokenTree::Punct(comma),
    TokenTree::Ident(doc_kw),
    TokenTree::Punct(eq),
    TokenTree::Literal(lit),
  ] = trees.as_slice()
  else {
    return false;
  };
  not_kw == "not"
    && pred.delimiter() == Delimiter::Parenthesis
    && comma.as_char() == ','
    && doc_kw == "doc"
    && eq.as_char() == '='
    && matches!(
      pred.stream().into_iter().collect::<Vec<_>>().as_slice(),
      [TokenTree::Ident(id)] if id == "doctest"
    )
    && decode_str_lit(lit).is_some()
}

/// Rewrites one outermost item, walking through module bodies so their items are outermost.
fn rewrite_item(trees: &[TokenTree]) -> (Vec<TokenTree>, bool) {
  let head = attrs_end(trees, Style::Outer);
  let (mut outer, outer_changed, _, outer_ends_allow) =
    rewrite_attr_run(&trees[..head], Style::Outer);

  if let Some(rel_body) = module_body_index(&trees[head..]) {
    let body_idx = head + rel_body;
    let TokenTree::Group(body) = &trees[body_idx] else {
      unreachable!("module_body_index points to a braced group");
    };
    let inner: Vec<TokenTree> = body.stream().into_iter().collect();
    let inner_end = attrs_end(&inner, Style::Inner);
    let (mut inner_attrs, inner_changed, inner_has_lint, inner_ends_allow) =
      rewrite_attr_run(&inner[..inner_end], Style::Inner);

    let mut body_items = Vec::new();
    let mut items_changed = false;
    let mut pos = inner_end;
    while pos < inner.len() {
      let end = item_end(&inner, pos);
      let (rewritten, changed) = rewrite_item(&inner[pos..end]);
      items_changed |= changed;
      body_items.extend(rewritten);
      pos = end;
    }

    let mod_changed = outer_changed || inner_changed;
    let mut inner_added_allow = false;
    if mod_changed {
      if inner_has_lint {
        if !inner_ends_allow {
          inner_attrs.extend(allow_rustdoc_all(Style::Inner));
          inner_added_allow = true;
        }
      } else if !outer_ends_allow {
        outer.extend(allow_rustdoc_all(Style::Outer));
      }
    }

    let mut out = outer;
    out.extend_from_slice(&trees[head..body_idx]);
    if inner_changed || items_changed || inner_added_allow {
      inner_attrs.extend(body_items);
      out.push(rebuilt_group(body, inner_attrs));
    } else {
      out.push(trees[body_idx].clone());
    }
    out.extend_from_slice(&trees[body_idx + 1..]);
    return (out, mod_changed || items_changed);
  }

  let (rest, rest_changed) = rewrite_tokens(&trees[head..]);
  let any_changed = outer_changed || rest_changed;
  if any_changed && !outer_ends_allow {
    outer.extend(allow_rustdoc_all(Style::Outer));
  }
  outer.extend(rest);
  (outer, any_changed)
}

/// Number of leading tokens belonging to a macro definition or invocation (`macro_rules! name <g>`
/// or `<ident>! <g>`), so macro arguments are never entered.
fn macro_skip_len(trees: &[TokenTree]) -> Option<usize> {
  match trees {
    [
      TokenTree::Ident(kw),
      TokenTree::Punct(b),
      TokenTree::Ident(_),
      TokenTree::Group(_),
      ..,
    ] if kw == "macro_rules" && b.as_char() == '!' => Some(4),
    [
      TokenTree::Ident(name),
      TokenTree::Punct(b),
      TokenTree::Group(_),
      ..,
    ] if b.as_char() == '!' && !is_keyword(name) => Some(3),
    _ => None,
  }
}

/// Rewrites non-plain literal doc runs inside an arbitrary token slice without entering macro
/// arguments or non-doc attribute payloads.
fn rewrite_tokens(trees: &[TokenTree]) -> (Vec<TokenTree>, bool) {
  let mut out = Vec::with_capacity(trees.len());
  let mut changed = false;
  let mut i = 0;
  while i < trees.len() {
    if let Some(skip) = macro_skip_len(&trees[i..]) {
      out.extend_from_slice(&trees[i..i + skip]);
      i += skip;
      continue;
    }
    if let Some(style) = attr_style(&trees[i..]) {
      let end = i + attrs_end(&trees[i..], style);
      let (mut rewritten, attr_changed, has_lint, ends_allow) =
        rewrite_attr_run(&trees[i..end], style);
      if attr_changed && has_lint && !ends_allow {
        rewritten.extend(allow_rustdoc_all(style));
      }
      changed |= attr_changed;
      out.extend(rewritten);
      i = end;
      continue;
    }
    if let TokenTree::Group(group) = &trees[i] {
      let inner: Vec<TokenTree> = group.stream().into_iter().collect();
      let (rewritten, inner_changed) = rewrite_group_inner(group.delimiter(), &inner);
      if inner_changed {
        changed = true;
        out.push(rebuilt_group(group, rewritten));
      } else {
        out.push(trees[i].clone());
      }
      i += 1;
      continue;
    }
    out.push(trees[i].clone());
    i += 1;
  }
  (out, changed)
}

/// Rewrites a group's inner tokens, placing `#![allow(rustdoc::all)]` behind leading inner lint
/// attributes when docs inside changed.
fn rewrite_group_inner(delimiter: Delimiter, inner: &[TokenTree]) -> (Vec<TokenTree>, bool) {
  let inner_end = if delimiter == Delimiter::Brace {
    attrs_end(inner, Style::Inner)
  } else {
    0
  };
  if inner_end == 0 {
    return rewrite_tokens(inner);
  }
  let (mut attrs, attrs_changed, has_lint, ends_allow) =
    rewrite_attr_run(&inner[..inner_end], Style::Inner);
  let (rest, rest_changed) = rewrite_tokens(&inner[inner_end..]);
  let any_changed = attrs_changed || rest_changed;
  if any_changed && has_lint && !ends_allow {
    attrs.extend(allow_rustdoc_all(Style::Inner));
  }
  attrs.extend(rest);
  (attrs, any_changed)
}

/// Rewrites a contiguous slice of attributes of `style`, returning
/// `(tokens, any_doc_changed, saw_lint_override, ends_with_allow_rustdoc_all)`.
fn rewrite_attr_run(trees: &[TokenTree], style: Style) -> (Vec<TokenTree>, bool, bool, bool) {
  let step = attr_len(style);
  let mut out = Vec::with_capacity(trees.len());
  let (mut changed, mut has_lint, mut ends_allow, mut i) = (false, false, false, 0);

  while i < trees.len() {
    let group = attr_group(&trees[i..], style);
    if let Some(first) = doc_literal(group) {
      let mut run_start = i;
      let mut frags = vec![first];
      let mut has_non_empty = !frags[0].is_empty();
      let mut all_spaced = frags[0].is_empty() || is_spaced_line(&frags[0]);
      i += step;

      while i < trees.len() {
        let Some(lit) = doc_literal(attr_group(&trees[i..], style)) else {
          break;
        };
        let spaced = is_spaced_line(&lit);
        if !lit.is_empty() && has_non_empty && spaced != all_spaced {
          changed |= flush_doc_run(&trees[run_start..i], &frags, all_spaced, style, &mut out);
          run_start = i;
          frags.clear();
          has_non_empty = false;
          all_spaced = true;
        }
        if !lit.is_empty() {
          has_non_empty = true;
          all_spaced &= spaced;
        }
        frags.push(lit);
        i += step;
      }

      changed |= flush_doc_run(&trees[run_start..i], &frags, all_spaced, style, &mut out);
      ends_allow = false;
      continue;
    }

    has_lint |= is_lint_override(group);
    ends_allow = is_allow_rustdoc_all(group);
    out.extend_from_slice(&trees[i..i + step]);
    i += step;
  }

  (out, changed, has_lint, ends_allow)
}

fn flush_doc_run(
  orig: &[TokenTree],
  frags: &[String],
  strip_space: bool,
  style: Style,
  out: &mut Vec<TokenTree>,
) -> bool {
  let text = frags
    .iter()
    .map(|f| {
      if strip_space {
        f.strip_prefix(' ').unwrap_or(f)
      } else {
        f.as_str()
      }
    })
    .collect::<Vec<_>>()
    .join("\n");
  if is_plain(&text) {
    out.extend_from_slice(orig);
    false
  } else {
    out.extend(guarded_doc(style, &text));
    true
  }
}

fn is_spaced_line(line: &str) -> bool {
  !line.contains('\n') && line.starts_with(' ') && line != " "
}

/// End index (exclusive) of the item starting at `start` in a module body.
fn item_end(trees: &[TokenTree], start: usize) -> usize {
  let mut i = skip_vis(trees, start + attrs_end(&trees[start..], Style::Outer));
  let semi_only = match trees.get(i) {
    Some(TokenTree::Ident(kw)) if kw == "use" || kw == "type" || kw == "static" => true,
    Some(TokenTree::Ident(kw)) if kw == "const" => !matches!(
      trees.get(i + 1),
      Some(TokenTree::Ident(n)) if n == "fn" || n == "unsafe" || n == "extern" || n == "trait"
    ),
    Some(TokenTree::Ident(kw)) if kw == "extern" => {
      matches!(trees.get(i + 1), Some(TokenTree::Ident(n)) if n == "crate")
    }
    _ => false,
  };
  let (mut angle, mut prev_arrow) = (0usize, false);
  while i < trees.len() {
    if angle == 0
      && !semi_only
      && let Some(skip) = macro_skip_len(&trees[i..])
    {
      let end = i + skip;
      if matches!(trees.get(end - 1), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Brace)
      {
        return end;
      }
      i = end;
      prev_arrow = false;
      continue;
    }
    match &trees[i] {
      TokenTree::Punct(p) if p.as_char() == ';' && angle == 0 => return i + 1,
      TokenTree::Group(g) if g.delimiter() == Delimiter::Brace && angle == 0 && !semi_only => {
        return i + 1;
      }
      TokenTree::Punct(p) if p.as_char() == '<' => {
        angle += 1;
        prev_arrow = false;
      }
      TokenTree::Punct(p) if p.as_char() == '>' => {
        if !prev_arrow {
          angle = angle.saturating_sub(1);
        }
        prev_arrow = false;
      }
      TokenTree::Punct(p) => {
        prev_arrow = (p.as_char() == '-' || p.as_char() == '=') && p.spacing() == Spacing::Joint;
      }
      _ => prev_arrow = false,
    }
    i += 1;
  }
  trees.len()
}

fn module_body_index(rest: &[TokenTree]) -> Option<usize> {
  let mut i = skip_vis(rest, 0);
  if matches!(rest.get(i), Some(TokenTree::Ident(id)) if id == "unsafe") {
    i += 1;
  }
  matches!(
    rest.get(i..i + 3),
    Some([TokenTree::Ident(kw), TokenTree::Ident(_), TokenTree::Group(g)])
      if kw == "mod" && g.delimiter() == Delimiter::Brace
  )
  .then_some(i + 2)
}

fn skip_vis(trees: &[TokenTree], mut i: usize) -> usize {
  if matches!(trees.get(i), Some(TokenTree::Ident(id)) if id == "pub") {
    i += 1;
    if matches!(trees.get(i), Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis)
    {
      i += 1;
    }
  }
  i
}

fn rebuilt_group(orig: &Group, inner: Vec<TokenTree>) -> TokenTree {
  let mut rebuilt = Group::new(orig.delimiter(), inner.into_iter().collect());
  rebuilt.set_span(orig.span());
  TokenTree::Group(rebuilt)
}

const fn attr_len(style: Style) -> usize {
  match style {
    Style::Outer => 2,
    Style::Inner => 3,
  }
}

fn attr_style(trees: &[TokenTree]) -> Option<Style> {
  match trees {
    [TokenTree::Punct(h), TokenTree::Group(g), ..]
      if h.as_char() == '#' && g.delimiter() == Delimiter::Bracket =>
    {
      Some(Style::Outer)
    }
    [
      TokenTree::Punct(h),
      TokenTree::Punct(b),
      TokenTree::Group(g),
      ..,
    ] if h.as_char() == '#' && b.as_char() == '!' && g.delimiter() == Delimiter::Bracket => {
      Some(Style::Inner)
    }
    _ => None,
  }
}

fn attrs_end(trees: &[TokenTree], style: Style) -> usize {
  let step = attr_len(style);
  let mut i = 0;
  while attr_style(&trees[i..]) == Some(style) {
    i += step;
  }
  i
}

fn attr_group(trees: &[TokenTree], style: Style) -> &Group {
  match &trees[attr_len(style) - 1] {
    TokenTree::Group(group) => group,
    _ => unreachable!("verified by attr_style"),
  }
}

fn doc_literal(group: &Group) -> Option<String> {
  let trees: Vec<TokenTree> = group.stream().into_iter().collect();
  let [
    TokenTree::Ident(name),
    TokenTree::Punct(eq),
    TokenTree::Literal(lit),
  ] = trees.as_slice()
  else {
    return None;
  };
  let ident = name.to_string();
  ((ident == "doc" || ident == "r#doc") && eq.as_char() == '=')
    .then(|| decode_str_lit(lit))
    .flatten()
}

fn decode_str_lit(lit: &proc_macro2::Literal) -> Option<String> {
  syn::parse2::<LitStr>(TokenStream::from(TokenTree::Literal(lit.clone())))
    .ok()
    .map(|s| s.value())
}

fn is_allow_rustdoc_all(group: &Group) -> bool {
  let trees: Vec<TokenTree> = group.stream().into_iter().collect();
  let [TokenTree::Ident(allow), TokenTree::Group(args)] = trees.as_slice() else {
    return false;
  };
  allow == "allow"
    && args.delimiter() == Delimiter::Parenthesis
    && matches!(
      args.stream().into_iter().collect::<Vec<_>>().as_slice(),
      [TokenTree::Ident(a), TokenTree::Punct(c1), TokenTree::Punct(c2), TokenTree::Ident(b)]
        if a == "rustdoc" && c1.as_char() == ':' && c2.as_char() == ':' && b == "all"
    )
}

fn is_lint_override(group: &Group) -> bool {
  const LINT_HEADS: &[&str] = &[
    "warn",
    "deny",
    "forbid",
    "expect",
    "cfg_attr",
    "r#warn",
    "r#deny",
    "r#forbid",
    "r#expect",
    "r#cfg_attr",
  ];
  matches!(
    group.stream().into_iter().next(),
    Some(TokenTree::Ident(head)) if LINT_HEADS.contains(&head.to_string().as_str())
  )
}

fn guarded_doc(style: Style, text: &str) -> Vec<TokenTree> {
  let lit: TokenStream = escaped_literal(text)
    .parse()
    .expect("escaped string literal always lexes");
  let mut args = TokenStream::from_iter([
    TokenTree::Ident(Ident::new("not", Span::call_site())),
    TokenTree::Group(Group::new(
      Delimiter::Parenthesis,
      TokenStream::from(TokenTree::Ident(Ident::new("doctest", Span::call_site()))),
    )),
    TokenTree::Punct(Punct::new(',', Spacing::Alone)),
    TokenTree::Ident(Ident::new("doc", Span::call_site())),
    TokenTree::Punct(Punct::new('=', Spacing::Alone)),
  ]);
  args.extend(lit);
  wrap_attr(
    style,
    TokenStream::from_iter([
      TokenTree::Ident(Ident::new("cfg_attr", Span::call_site())),
      TokenTree::Group(Group::new(Delimiter::Parenthesis, args)),
    ]),
  )
}

fn allow_rustdoc_all(style: Style) -> Vec<TokenTree> {
  let path = TokenStream::from_iter([
    TokenTree::Ident(Ident::new("rustdoc", Span::call_site())),
    TokenTree::Punct(Punct::new(':', Spacing::Joint)),
    TokenTree::Punct(Punct::new(':', Spacing::Alone)),
    TokenTree::Ident(Ident::new("all", Span::call_site())),
  ]);
  wrap_attr(
    style,
    TokenStream::from_iter([
      TokenTree::Ident(Ident::new("allow", Span::call_site())),
      TokenTree::Group(Group::new(Delimiter::Parenthesis, path)),
    ]),
  )
}

fn wrap_attr(style: Style, bracket_inner: TokenStream) -> Vec<TokenTree> {
  let mut out = Vec::with_capacity(attr_len(style));
  match style {
    Style::Outer => out.push(TokenTree::Punct(Punct::new('#', Spacing::Alone))),
    Style::Inner => {
      out.push(TokenTree::Punct(Punct::new('#', Spacing::Joint)));
      out.push(TokenTree::Punct(Punct::new('!', Spacing::Alone)));
    }
  }
  out.push(TokenTree::Group(Group::new(
    Delimiter::Bracket,
    bracket_inner,
  )));
  out
}

/// Formats `text` as a double-quoted Rust string literal whose source holds no unescaped control
/// characters, bidi controls, or non-ASCII-space whitespace, and unescapes back to `text`.
fn escaped_literal(text: &str) -> String {
  let mut out = String::with_capacity(text.len() + 2);
  out.push('"');
  for c in text.chars() {
    match c {
      '\\' => out.push_str("\\\\"),
      '"' => out.push_str("\\\""),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      '\0' => out.push_str("\\0"),
      '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => out.extend(c.escape_unicode()),
      c if c.is_control() || (c.is_whitespace() && c != ' ') => out.extend(c.escape_unicode()),
      c => out.push(c),
    }
  }
  out.push('"');
  out
}

fn is_keyword(ident: &Ident) -> bool {
  const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "yield", "try", "abstract", "become", "box", "do", "final",
    "macro", "override", "priv", "typeof", "unsized", "virtual",
  ];
  KEYWORDS.contains(&ident.to_string().as_str())
}
