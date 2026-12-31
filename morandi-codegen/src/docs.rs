//! Descriptions as rustdoc.
//!
//! A schema description is CommonMark, which rustdoc compiles and lints under `-D warnings`.
//! [`rustdoc`] parses the description with `pulldown-cmark` (matching rustdoc's own CommonMark
//! structure and entity decoding) and rewrites only the spans rustdoc would execute or lint on:
//!
//! - untagged fences, fences whose decoded info string is not a single allowed language token (at
//!   top level or inside blockquotes and list items), and indented code blocks become `text` fences;
//! - brackets outside code that do not open an external inline link are escaped (including inline
//!   links whose destination is a bare path with no `/` and no `.`, and reference links), and
//!   brackets nested inside an external inline link label are escaped on both sides;
//! - `<` outside code that would open an HTML tag is escaped, while safe URI/email autolinks stay
//!   intact;
//! - bare `http://` and `https://` URLs outside code and link labels are wrapped in `<…>`;
//! - after rewriting, the result is checked with rustdoc's CommonMark options; if any HTML, unsafe
//!   code block, or non-address link remains, the whole schema description is wrapped verbatim in a
//!   `text` tilde fence longer than any run of tildes in it.

use std::{borrow::Cow, cell::Cell, collections::BTreeMap, ops::Range};

use proc_macro2::Span;
use pulldown_cmark::{
  BrokenLink, CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd,
};
use morandi_compiler::graphqlx::{Analysis, Bound, Def, DefKind, Member, PackageKind, SourceId};
use syn::{AttrStyle, Attribute, Expr, ExprLit, Ident, Lit, Meta, MetaNameValue, Path};
use tokora::diagnostic::Location;

use crate::{GenCx, locate, outline::Whose, print, walk::Kind};

/// The docs of an item the base makes for `def`: its description as rustdoc lines; `note`, a line on
/// this item; and last where the schema defines it, when the run records
/// that. A blank line stands between each two.
pub(crate) fn of_definition(cx: &GenCx<'_, '_>, def: Def<'_>, note: Option<&str>) -> Vec<String> {
  let tables = cx.tables();
  let mut docs = def
    .description()
    .map(|description| rustdoc(description.text()))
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

/// The docs of the struct of the arguments of `field`: whose they are, and where
/// the schema defines the field, when the run records that. The field's own description is of its value.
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
/// `texts` binds; and with `fields`, where each field with arguments of an object and an interface is, for
/// the struct of those.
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

/// Rewrites a GraphQL/GraphQLx description into rustdoc lines.
pub(crate) fn rustdoc(text: &str) -> Vec<String> {
  if text.is_empty() {
    return Vec::new();
  }
  let normalized = normalize_line_endings(text);
  let (mut rewritten, saw_html_block) = rewrite_pass(normalized.as_ref(), true);
  // Escaping an HTML block's opening `<` turns the block back into ordinary CommonMark, which can
  // expose fenced or indented code blocks inside it. Run one second pass when an HTML block was
  // seen, then verify the result under rustdoc's CommonMark options; if anything unsafe remains,
  // wrap the original description verbatim in a `text` tilde fence.
  if saw_html_block {
    let (next, _) = rewrite_pass(&rewritten, false);
    rewritten = next;
  }
  if !is_safe_rustdoc(&rewritten) {
    rewritten = wrap_in_tilde_fence(normalized.as_ref());
  }
  rewritten.lines().map(str::to_owned).collect()
}

/// The `pulldown-cmark` options rustdoc uses for block, link, and inline structure.
fn rustdoc_options() -> Options {
  Options::ENABLE_TABLES
    | Options::ENABLE_FOOTNOTES
    | Options::ENABLE_STRIKETHROUGH
    | Options::ENABLE_TASKLISTS
}

/// Whether `src` parses under rustdoc's CommonMark options with no HTML, no code block other than
/// a fenced block with an allowed info string, and no link whose target is not an address (including
/// broken shortcut, collapsed, or full reference links without definitions).
fn is_safe_rustdoc(src: &str) -> bool {
  let saw_broken_link = Cell::new(false);
  let mut on_broken = |_: BrokenLink<'_>| {
    saw_broken_link.set(true);
    None::<(CowStr<'_>, CowStr<'_>)>
  };
  let parser = Parser::new_with_broken_link_callback(src, rustdoc_options(), Some(&mut on_broken));
  for event in parser {
    if saw_broken_link.get() {
      return false;
    }
    match event {
      Event::Start(Tag::HtmlBlock) | Event::Html(_) | Event::InlineHtml(_) => return false,
      Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => return false,
      Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
        if !is_allowed_fence_info(&info) {
          return false;
        }
      }
      Event::Start(Tag::Link {
        link_type,
        dest_url,
        ..
      })
      | Event::Start(Tag::Image {
        link_type,
        dest_url,
        ..
      }) => {
        if !is_safe_link(link_type, &dest_url) {
          return false;
        }
      }
      _ => {}
    }
  }
  !saw_broken_link.get()
}

/// Wraps `text` verbatim inside a single `text` tilde fence longer than any run of tildes in `text`.
fn wrap_in_tilde_fence(text: &str) -> String {
  let mut max_run = 2usize;
  let mut cur_run = 0usize;
  for byte in text.bytes() {
    if byte == b'~' {
      cur_run += 1;
      if cur_run > max_run {
        max_run = cur_run;
      }
    } else {
      cur_run = 0;
    }
  }
  let fence: String = core::iter::repeat_n('~', max_run + 1).collect();
  let mut out = String::with_capacity(text.len() + fence.len() * 2 + 8);
  out.push_str(&fence);
  out.push_str("text\n");
  out.push_str(text);
  if !text.ends_with('\n') {
    out.push('\n');
  }
  out.push_str(&fence);
  out
}

/// Runs one `pulldown-cmark` sanitization pass over `src`, returning the rewritten text and
/// whether any CommonMark HTML block was encountered. When `defer_html_blocks` is true, an HTML
/// block only has its opening `<` escaped so its interior is parsed fresh on the second pass
/// without altering code inside it.
fn rewrite_pass(src: &str, defer_html_blocks: bool) -> (String, bool) {
  let options = rustdoc_options();

  let mut actions: Vec<Action> = Vec::new();
  let mut external_label_ranges: Vec<Range<usize>> = Vec::new();
  let mut blockquote_depth = 0usize;
  let mut code_block: Option<CodeBlockState> = None;
  let mut link_stack: Vec<Option<ExternalLinkState>> = Vec::new();
  let mut autolink_depth = 0usize;
  let mut saw_html_block = false;

  for (event, range) in Parser::new_ext(src, options).into_offset_iter() {
    if let Some(state) = code_block.as_mut() {
      match event {
        Event::Text(chunk) => {
          if let CodeBlockState::Indented {
            text: buf,
            saw_first_text,
            remaining_space,
            ..
          } = state
          {
            if !*saw_first_text {
              *saw_first_text = true;
              if range.is_empty() && chunk.bytes().all(|b| b == b' ') {
                *remaining_space = chunk.len();
              }
            }
            buf.push_str(&chunk);
          }
        }
        Event::End(TagEnd::CodeBlock) => {
          if let Some(CodeBlockState::Indented {
            range: block_range,
            blockquote_depth: bq_depth,
            text: buf,
            remaining_space,
            ..
          }) = code_block.take()
          {
            let line_start = line_start_of(src, block_range.start);
            let replacement = render_indented_as_fenced(
              &src[line_start..block_range.start],
              &buf,
              remaining_space,
              bq_depth,
              src[line_start..block_range.end].ends_with('\n'),
            );
            actions.push(Action::Replace(line_start..block_range.end, replacement));
          }
        }
        _ => {}
      }
      continue;
    }

    if autolink_depth > 0 {
      if matches!(event, Event::End(TagEnd::Link)) {
        autolink_depth -= 1;
      }
      continue;
    }

    // Track the furthest inner byte offset for any active external inline link/image so its
    // closing `](dest)` delimiter can be located directly after the label.
    if !matches!(event, Event::End(TagEnd::Link | TagEnd::Image))
      && let Some(Some(top)) = link_stack.last_mut()
    {
      top.max_inner_end = top.max_inner_end.max(range.end.min(top.full_range.end));
    }

    match event {
      Event::Start(Tag::HtmlBlock) => {
        saw_html_block = true;
        if defer_html_blocks {
          push_html_block_opener_escape(src, &range, &mut actions);
        }
      }
      Event::Html(_) => {
        saw_html_block = true;
      }
      Event::Start(Tag::BlockQuote(_)) => {
        blockquote_depth += 1;
      }
      Event::End(TagEnd::BlockQuote(_)) => {
        blockquote_depth = blockquote_depth.saturating_sub(1);
      }
      Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
        push_fenced_actions(src, &range, &info, &mut actions);
        code_block = Some(CodeBlockState::Fenced);
      }
      Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => {
        code_block = Some(CodeBlockState::Indented {
          range,
          blockquote_depth,
          text: String::new(),
          saw_first_text: false,
          remaining_space: 0,
        });
      }
      Event::Code(_) | Event::TaskListMarker(_) => {
        actions.push(Action::Verbatim(range));
      }
      Event::Start(Tag::Link {
        link_type,
        dest_url,
        ..
      }) => {
        if matches!(link_type, LinkType::Autolink | LinkType::Email)
          && is_safe_link(link_type, &dest_url)
        {
          actions.push(Action::Verbatim(range));
          autolink_depth += 1;
        } else if link_type == LinkType::Inline && is_external_dest(&dest_url) {
          let label_start = (range.start + 1).min(range.end);
          link_stack.push(Some(ExternalLinkState {
            open_range: range.start..label_start,
            full_range: range,
            max_inner_end: label_start,
          }));
        } else {
          link_stack.push(None);
        }
      }
      Event::Start(Tag::Image {
        link_type,
        dest_url,
        ..
      }) => {
        if link_type == LinkType::Inline && is_external_dest(&dest_url) {
          let label_start = (range.start + 2).min(range.end);
          link_stack.push(Some(ExternalLinkState {
            open_range: range.start..label_start,
            full_range: range,
            max_inner_end: label_start,
          }));
        } else {
          link_stack.push(None);
        }
      }
      Event::End(TagEnd::Link | TagEnd::Image) => {
        if let Some(Some(ext)) = link_stack.pop()
          && let Some(close_bracket) =
            find_inline_link_close(src, ext.max_inner_end, ext.full_range.end)
        {
          actions.push(Action::Verbatim(ext.open_range.clone()));
          actions.push(Action::Verbatim(close_bracket..ext.full_range.end));
          if ext.open_range.end < close_bracket {
            external_label_ranges.push(ext.open_range.end..close_bracket);
          }
        }
      }
      _ => {}
    }
  }

  (
    apply_actions(src, actions, external_label_ranges),
    saw_html_block,
  )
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

enum Action {
  Verbatim(Range<usize>),
  Replace(Range<usize>, String),
}

impl Action {
  fn range(&self) -> &Range<usize> {
    match self {
      Self::Verbatim(range) | Self::Replace(range, _) => range,
    }
  }
}

enum CodeBlockState {
  Fenced,
  Indented {
    range: Range<usize>,
    blockquote_depth: usize,
    text: String,
    saw_first_text: bool,
    remaining_space: usize,
  },
}

struct ExternalLinkState {
  open_range: Range<usize>,
  full_range: Range<usize>,
  max_inner_end: usize,
}

/// Normalizes `\r\n` and bare `\r` to `\n` without allocating when `text` has no `\r`.
fn normalize_line_endings(text: &str) -> Cow<'_, str> {
  if !text.as_bytes().contains(&b'\r') {
    return Cow::Borrowed(text);
  }
  let mut out = String::with_capacity(text.len());
  let bytes = text.as_bytes();
  let mut i = 0usize;
  while i < bytes.len() {
    if bytes[i] == b'\r' {
      out.push('\n');
      i += if bytes.get(i + 1) == Some(&b'\n') {
        2
      } else {
        1
      };
    } else {
      let ch = text[i..].chars().next().expect("valid UTF-8 boundary");
      out.push(ch);
      i += ch.len_utf8();
    }
  }
  Cow::Owned(out)
}

/// Returns the byte offset of the start of the line containing `pos`.
fn line_start_of(src: &str, pos: usize) -> usize {
  src[..pos].rfind('\n').map_or(0, |nl| nl + 1)
}

/// Escapes only the opening `<` of an HTML block on its first line and keeps the rest verbatim
/// for the second pass to parse as ordinary CommonMark.
fn push_html_block_opener_escape(src: &str, range: &Range<usize>, actions: &mut Vec<Action>) {
  let line_end = src[range.start..range.end]
    .find('\n')
    .map_or(range.end, |off| range.start + off);
  let Some(lt_off) = src[range.start..line_end].find('<') else {
    return;
  };
  let lt = range.start + lt_off;
  if range.start < lt {
    actions.push(Action::Verbatim(range.start..lt));
  }
  actions.push(Action::Replace(lt..lt + 1, String::from("\\<")));
  if lt + 1 < range.end {
    actions.push(Action::Verbatim(lt + 1..range.end));
  }
}

/// Emits verbatim/replace actions for a fenced code block, retagging its opening info string to
/// `text` when `info` (already CommonMark-decoded by `pulldown-cmark`) is not an allowed single
/// language token.
fn push_fenced_actions(src: &str, range: &Range<usize>, info: &str, actions: &mut Vec<Action>) {
  if is_allowed_fence_info(info) {
    actions.push(Action::Verbatim(range.clone()));
    return;
  }
  let bytes = src.as_bytes();
  let line_end = src[range.start..range.end]
    .find('\n')
    .map_or(range.end, |off| range.start + off);
  let mut fence_start = range.start;
  while fence_start < line_end && !matches!(bytes[fence_start], b'`' | b'~') {
    fence_start += 1;
  }
  let Some(&fence_ch) = bytes
    .get(fence_start)
    .filter(|&&b| matches!(b, b'`' | b'~'))
  else {
    actions.push(Action::Verbatim(range.clone()));
    return;
  };
  let mut fence_end = fence_start;
  while fence_end < line_end && bytes[fence_end] == fence_ch {
    fence_end += 1;
  }
  actions.push(Action::Verbatim(range.start..fence_end));
  actions.push(Action::Replace(fence_end..line_end, String::from("text")));
  if line_end < range.end {
    actions.push(Action::Verbatim(line_end..range.end));
  }
}

/// Converts an indented code block into a fenced `text` code block preserving its container
/// prefixes without materializing continuation whitespace on empty lines inside lists.
fn render_indented_as_fenced(
  raw_prefix: &str,
  code_text: &str,
  remaining_space: usize,
  blockquote_depth: usize,
  trailing_newline: bool,
) -> String {
  let (first_prefix, cont_prefix) = split_indented_prefixes(raw_prefix, remaining_space);
  let body = code_text.strip_suffix('\n').unwrap_or(code_text);
  let code_lines: Vec<&str> = body.split('\n').collect();
  let fence_len = backtick_fence_len(&code_lines);
  let fence: String = core::iter::repeat_n('`', fence_len).collect();

  let mut out = String::with_capacity(
    first_prefix.len() + cont_prefix.len() * 2 + fence_len * 2 + code_text.len() + 16,
  );
  out.push_str(&first_prefix);
  out.push_str(&fence);
  out.push_str("text\n");
  for code_line in code_lines {
    if code_line.is_empty() && blockquote_depth == 0 {
      out.push('\n');
    } else {
      out.push_str(&cont_prefix);
      out.push_str(code_line);
      out.push('\n');
    }
  }
  out.push_str(&cont_prefix);
  out.push_str(&fence);
  if trailing_newline {
    out.push('\n');
  }
  out
}

/// Computes `(first_prefix, cont_prefix)` for an indented code block whose first line had
/// `raw_prefix` before its code content (with `remaining_space` extra spaces carried from a tab
/// crossing the 4-column code-indent boundary).
fn split_indented_prefixes(raw_prefix: &str, remaining_space: usize) -> (String, String) {
  let mut total_col = 0usize;
  for byte in raw_prefix.bytes() {
    match byte {
      b'\t' => total_col += 4 - (total_col % 4),
      _ => total_col += 1,
    }
  }
  let target_col = total_col.saturating_sub(4 + remaining_space);

  let mut first = String::with_capacity(target_col);
  let mut col = 0usize;
  for byte in raw_prefix.bytes() {
    if col >= target_col {
      break;
    }
    if byte == b'\t' {
      let step = 4 - (col % 4);
      if col + step <= target_col {
        first.push('\t');
        col += step;
      } else {
        for _ in 0..(target_col - col) {
          first.push(' ');
        }
        col = target_col;
      }
    } else {
      first.push(byte as char);
      col += 1;
    }
  }

  let mut cont = String::with_capacity(target_col);
  let mut cont_col = 0usize;
  for byte in first.bytes() {
    match byte {
      b'>' => {
        cont.push('>');
        cont_col += 1;
      }
      b' ' => {
        cont.push(' ');
        cont_col += 1;
      }
      b'\t' => {
        let step = 4 - (cont_col % 4);
        for _ in 0..step {
          cont.push(' ');
        }
        cont_col += step;
      }
      _ => {
        cont.push(' ');
        cont_col += 1;
      }
    }
  }

  (first, cont)
}

/// Minimum backtick fence length (at least 3) that cannot be closed by any line in `block`.
fn backtick_fence_len(block: &[&str]) -> usize {
  let mut max_run = 2;
  for line in block {
    let trimmed = line.trim_start_matches(' ');
    let run = trimmed.bytes().take_while(|&b| b == b'`').count();
    if run > max_run {
      max_run = run;
    }
  }
  max_run + 1
}

/// Whether `dest` is an external link destination (contains `/` or `.`).
fn is_external_dest(dest: &str) -> bool {
  dest.contains('/') || dest.contains('.')
}

/// Whether `dest` is a URI address accepted inside an autolink.
fn is_uri_dest(dest: &str) -> bool {
  dest.starts_with("http://")
    || dest.starts_with("https://")
    || dest.starts_with("ftp://")
    || dest.starts_with("mailto:")
}

/// Whether one side of an `@` email autolink contains only ASCII letters, digits, `.`, `-`, `_`,
/// and `+`.
fn is_email_part(part: &str) -> bool {
  !part.is_empty()
    && part
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'+'))
}

/// Whether `inner` is a safe email autolink address (`local@domain` with both sides in
/// [`is_email_part`] and a dot on the right side).
fn is_safe_email(inner: &str) -> bool {
  let Some((local, domain)) = inner.split_once('@') else {
    return false;
  };
  is_email_part(local) && is_email_part(domain) && domain.contains('.')
}

/// Whether a CommonMark link/image event has an address target that rustdoc will not treat as an
/// intra-doc link.
fn is_safe_link(link_type: LinkType, dest_url: &str) -> bool {
  match link_type {
    LinkType::Autolink => is_uri_dest(dest_url),
    LinkType::Email => is_safe_email(dest_url),
    LinkType::Inline => is_external_dest(dest_url),
    LinkType::Reference
    | LinkType::ReferenceUnknown
    | LinkType::Collapsed
    | LinkType::CollapsedUnknown
    | LinkType::Shortcut
    | LinkType::ShortcutUnknown
    | LinkType::WikiLink { .. } => false,
  }
}

/// Locates the closing `]` of an inline link `[label](dest)` between `from` and `limit`.
fn find_inline_link_close(src: &str, from: usize, limit: usize) -> Option<usize> {
  let bytes = src.as_bytes();
  let mut i = from;
  while i < limit {
    if bytes[i] == b'\\' && i + 1 < limit && bytes[i + 1].is_ascii_punctuation() {
      i += 2;
      continue;
    }
    if bytes[i] == b']' && bytes.get(i + 1) == Some(&b'(') {
      return Some(i);
    }
    i += 1;
  }
  None
}

/// Whether a decoded fence info string is one token starting with an ASCII letter or digit and
/// containing only ASCII letters, digits, `_`, `+`, `-`, `#` that rustdoc does not treat as a Rust
/// doctest or codeblock attribute.
fn is_allowed_fence_info(info: &str) -> bool {
  let token = info.trim();
  token
    .as_bytes()
    .first()
    .is_some_and(u8::is_ascii_alphanumeric)
    && token
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'+' | b'-' | b'#'))
    && !is_rustdoc_tag(token)
}

/// Whether `token` is a rustdoc doctest language, edition shorthand, error code, or attribute.
fn is_rustdoc_tag(token: &str) -> bool {
  let lower = token.to_ascii_lowercase();
  matches!(
    lower.as_str(),
    "rust"
      | "rustfuture"
      | "ignore"
      | "custom"
      | "no_run"
      | "norun"
      | "no-run"
      | "should_panic"
      | "shouldpanic"
      | "should-panic"
      | "compile_fail"
      | "compilefail"
      | "compile-fail"
      | "test_harness"
      | "testharness"
      | "test-harness"
      | "standalone_crate"
      | "standalonecrate"
      | "standalone-crate"
      | "allow_fail"
      | "allowfail"
      | "allow-fail"
  ) || lower.starts_with("ignore-")
    || lower.starts_with("edition")
    || (lower.starts_with("rust")
      && lower.len() > 4
      && lower[4..].bytes().all(|b| b.is_ascii_digit()))
    || (lower.starts_with('e')
      && lower.len() >= 2
      && lower[1..].bytes().all(|b| b.is_ascii_digit()))
}

/// Splices sorted `actions` over `src` in a single linear pass, sanitizing uncovered gaps and
/// escaping both brackets inside `external_label_ranges`.
fn apply_actions(
  src: &str,
  mut actions: Vec<Action>,
  mut external_label_ranges: Vec<Range<usize>>,
) -> String {
  actions.sort_by_key(|action| (action.range().start, action.range().end));
  external_label_ranges.sort_by_key(|range| (range.start, range.end));

  // Merge overlapping or nested external label ranges for O(1) amortized membership checks.
  let mut merged_labels: Vec<Range<usize>> = Vec::with_capacity(external_label_ranges.len());
  for range in external_label_ranges {
    if let Some(last) = merged_labels.last_mut()
      && range.start <= last.end
    {
      last.end = last.end.max(range.end);
    } else {
      merged_labels.push(range);
    }
  }

  let mut out = String::with_capacity(src.len());
  let mut cursor = 0usize;
  let mut label_idx = 0usize;

  for action in actions {
    let range = action.range();
    if range.start < cursor {
      // Action falls inside an already-emitted outer verbatim/replace span.
      continue;
    }
    if cursor < range.start {
      sanitize_gap(
        &src[cursor..range.start],
        cursor,
        &merged_labels,
        &mut label_idx,
        &mut out,
      );
    }
    match action {
      Action::Verbatim(r) => {
        out.push_str(&src[r.start..r.end]);
        cursor = r.end;
      }
      Action::Replace(r, replacement) => {
        out.push_str(&replacement);
        cursor = r.end;
      }
    }
  }

  if cursor < src.len() {
    sanitize_gap(
      &src[cursor..],
      cursor,
      &merged_labels,
      &mut label_idx,
      &mut out,
    );
  }

  out
}

/// Sanitizes an uncovered slice `&src[slice_start..slice_start + slice.len()]`, splitting across
/// external-link label boundaries in O(1) amortized time.
fn sanitize_gap(
  slice: &str,
  slice_start: usize,
  merged_labels: &[Range<usize>],
  label_idx: &mut usize,
  out: &mut String,
) {
  let slice_end = slice_start + slice.len();
  let mut pos = slice_start;
  while pos < slice_end {
    while *label_idx < merged_labels.len() && merged_labels[*label_idx].end <= pos {
      *label_idx += 1;
    }
    if let Some(label) = merged_labels.get(*label_idx) {
      if pos < label.start {
        let seg_end = slice_end.min(label.start);
        sanitize_plain_text(
          &slice[(pos - slice_start)..(seg_end - slice_start)],
          false,
          true,
          out,
        );
        pos = seg_end;
      } else {
        let seg_end = slice_end.min(label.end);
        sanitize_plain_text(
          &slice[(pos - slice_start)..(seg_end - slice_start)],
          true,
          false,
          out,
        );
        pos = seg_end;
      }
    } else {
      sanitize_plain_text(&slice[(pos - slice_start)..], false, true, out);
      break;
    }
  }
}

/// Rewrites one non-code plain text slice under the inline rules in linear time.
fn sanitize_plain_text(text: &str, escape_close_bracket: bool, wrap_urls: bool, out: &mut String) {
  let bytes = text.as_bytes();
  let mut i = 0usize;
  while i < bytes.len() {
    match bytes[i] {
      b'\\' => {
        if i + 1 < bytes.len() && bytes[i + 1].is_ascii_punctuation() {
          out.push('\\');
          out.push(bytes[i + 1] as char);
          i += 2;
        } else {
          out.push('\\');
          i += 1;
        }
      }
      b'[' => {
        out.push_str("\\[");
        i += 1;
      }
      b']' if escape_close_bracket => {
        out.push_str("\\]");
        i += 1;
      }
      b'<' => {
        if let Some(close_end) = match_autolink(text, i) {
          out.push_str(&text[i..close_end]);
          i = close_end;
        } else if opens_html_tag(bytes, i) {
          out.push_str("\\<");
          i += 1;
        } else {
          out.push('<');
          i += 1;
        }
      }
      b'h' if wrap_urls && is_url_boundary(bytes, i) => {
        if let Some(url_end) = match_bare_url(text, i) {
          out.push('<');
          out.push_str(&text[i..url_end]);
          out.push('>');
          i = url_end;
        } else {
          out.push('h');
          i += 1;
        }
      }
      _ => {
        let ch = text[i..].chars().next().expect("valid UTF-8 boundary");
        out.push(ch);
        i += ch.len_utf8();
      }
    }
  }
}

/// Matches a CommonMark URI or email autolink `<…>` starting at `start`, stopping at the first
/// `>`, `<`, whitespace, or control character so unmatched `<` never scans quadratically.
fn match_autolink(text: &str, start: usize) -> Option<usize> {
  let bytes = text.as_bytes();
  let mut j = start + 1;
  while j < bytes.len() {
    let byte = bytes[j];
    if byte == b'>' {
      let inner = &text[start + 1..j];
      if inner.is_empty() {
        return None;
      }
      let is_uri = is_uri_dest(inner);
      let is_email = is_safe_email(inner);
      return if is_uri || is_email {
        Some(j + 1)
      } else {
        None
      };
    }
    if byte == b'<' || byte.is_ascii_whitespace() || byte.is_ascii_control() {
      return None;
    }
    j += 1;
  }
  None
}

/// Whether `<` at `index` would open an HTML tag, comment, or processing instruction under rustdoc.
fn opens_html_tag(bytes: &[u8], index: usize) -> bool {
  bytes
    .get(index + 1)
    .is_some_and(|&b| b.is_ascii_alphabetic() || matches!(b, b'/' | b'!' | b'?'))
}

/// Whether `index` is not immediately preceded by an ASCII alphanumeric character.
fn is_url_boundary(bytes: &[u8], index: usize) -> bool {
  index == 0 || !bytes[index - 1].is_ascii_alphanumeric()
}

/// Matches a bare `http://` or `https://` URL starting at `start`. Returns its end byte index.
fn match_bare_url(text: &str, start: usize) -> Option<usize> {
  let rest = &text[start..];
  let prefix_len = if rest.starts_with("https://") {
    "https://".len()
  } else if rest.starts_with("http://") {
    "http://".len()
  } else {
    return None;
  };
  let mut end = prefix_len;
  let mut opens = 0usize;
  let mut closes = 0usize;
  for byte in rest[prefix_len..].bytes() {
    if byte.is_ascii_whitespace()
      || byte.is_ascii_control()
      || matches!(byte, b'<' | b'>' | b'"' | b'\'' | b'`' | b'[' | b']')
    {
      break;
    }
    if byte == b'(' {
      opens += 1;
    } else if byte == b')' {
      closes += 1;
    }
    end += 1;
  }
  loop {
    if end <= prefix_len {
      return None;
    }
    let last = rest.as_bytes()[end - 1];
    if matches!(last, b'.' | b',' | b';' | b':' | b'!' | b'?') {
      end -= 1;
      continue;
    }
    if last == b')' && closes > opens {
      closes -= 1;
      end -= 1;
      continue;
    }
    break;
  }
  if end <= prefix_len {
    return None;
  }
  Some(start + end)
}

#[cfg(test)]
mod tests;
