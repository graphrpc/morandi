//! The defaults of arguments and input fields, as GraphQL writes them.
//!
//! What GraphQL gives a resolver when a client leaves an argument out is the value that GraphQLx
//! gives it, on the wire. Where that is not certain the default is refused: none is written that
//! could be another value, and none is left out in silence.
//!
//! A default is read in one of two ways.
//!
//! - Its written type names no type parameter: the model holds the value itself, coerced, with its
//!   constants and expressions gone, and it is written by its kind and by its own type. An object's
//!   value holds the fields that defaults filled beside those that were written, and only the
//!   latter are written: GraphQL fills the others.
//! - Its written type names one: the model holds the text alone, which means something else in each
//!   instantiation. That it fits each of them was judged, so the one question is whether GraphQL
//!   reads the same text as the same value. It is read again, and written by the type that the
//!   instantiation has there. A name may be a constant, whose value is not known here, and which
//!   member of a union a value is of was not kept, so both are refused.
//!
//! Every walk has a stack of its own: neither a value nor a type is descended by recursion.

use core::{
  fmt::{self, Write as _},
  iter,
  ops::{ControlFlow, Range},
  slice,
};
use std::{
  borrow::Cow,
  collections::{BTreeMap, BTreeSet},
  format,
  string::String,
  vec,
  vec::Vec,
};

use morandi_lexer::{
  SyntaxErrorKind, decode_string_value_to_string,
  graphqlx::{LitFloat, LitInt},
  limits::SyntacticLimits,
};
use morandi_parser::graphqlx::{
  Rejected, Report, Syntactic,
  ast::{
    ConstInputValue, PackageItem, PathRoot, TypeDefinition, TypeSystemDefinition,
    TypeSystemDocument,
  },
  error::GraphqlxError,
};
use tokora::{SimpleSpan, diagnostic::Location, span::AsSpan as _, utils::IntoComponents as _};

use crate::{
  graphqlx::{
    code::DiagnosticKind,
    coerce::number,
    diagnostic::Excerpt,
    id::{DefId, MemberId, TyId, ValueId},
    model::{
      Collection, DefKind, IntPrimitive, Literal, Member, Model, NamedTy, ObjectEntry, Primitive,
      TyKind, Value, ValueKind, VariantValue,
    },
  },
  kernel::escape::escape,
};

use super::{
  closed::{Arg, ClosedType, Head, RowId},
  names::Around,
  text::{Full, Writer, Written, is_text_integer},
  walk::{Held, Use},
};

/// The help for a literal that GraphQL cannot spell.
const SPELLING: &str = "write it as GraphQL would, such as `10` for `10u8`, `0xA` or `1_0`";

/// The help for a name that may be a constant's.
const NAME: &str = "write the constant's value";

/// The help where no spelling would do.
const FORM: &str = "leave the member out of the schema, or give it no default";

/// The alphabet of Base64: RFC 4648, section 4.
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// What precedes a literal's text in the document that it is read in.
const BEFORE: &str = "input P { v: P = ";

/// Counts name comparisons while indexing and searching members in tests; empty outside them.
#[derive(Default)]
struct NameCounter {
  /// Number of comparisons performed so far.
  #[cfg(test)]
  comparisons: u64,
}

impl NameCounter {
  /// Compares `left` and `right`, recording the comparison in tests.
  fn cmp(&mut self, left: &str, right: &str) -> core::cmp::Ordering {
    #[cfg(test)]
    {
      self.comparisons = self.comparisons.saturating_add(1);
    }
    left.cmp(right)
  }
}

/// Counts numeric literal bytes scanned while normalizing or comparing open defaults in tests;
/// empty outside them.
#[derive(Default)]
struct ScanCounter {
  /// Number of bytes scanned so far.
  #[cfg(test)]
  bytes: u64,
}

impl ScanCounter {
  /// Records `len` scanned bytes in tests.
  fn record(&mut self, len: usize) {
    #[cfg(test)]
    {
      self.bytes = self.bytes.saturating_add(len as u64);
    }
    #[cfg(not(test))]
    let _ = len;
  }
}

/// An input field or an enum value with its name, kept sorted by name inside each definition.
#[derive(Clone, Copy)]
struct NamedMember<'a> {
  /// The member's name.
  name: &'a str,
  /// The member.
  id: MemberId,
}

/// What a custom-scalar literal kept as written renders to, cached once per shared literal table
/// row so copies across converted objects or repeated constants never re-parse the source text.
enum CachedLiteral {
  /// The rendered GraphQL literal text, bounded by the writer's `max_text_bytes`, and its own
  /// greatest bracket nesting depth.
  Text {
    /// Rendered GraphQL literal text.
    text: String,
    /// Greatest number of simultaneously open brackets inside `text`.
    depth: usize,
  },
  /// The literal's own rendered text exceeds the writer's `max_text_bytes`.
  Full,
  /// The literal nests deeper than `max_nesting_depth` admits.
  TooDeep,
  /// GraphQL cannot spell the literal as written.
  Spelling,
}

/// A closed default already emitted into `Writer::text`, together with its internal bracket depth.
#[derive(Clone)]
struct WrittenDefault {
  /// Byte range of the default value inside `Writer::text`.
  range: Range<usize>,
  /// Greatest number of simultaneously open brackets inside the default value itself.
  depth: usize,
}

/// What a writer remembers of the defaults it met.
#[derive(Default)]
pub(super) struct Defaults<'a> {
  /// Where the text of each default whose type names no type parameter stands, since the next
  /// instantiation has the same; and `None` for each default that was refused, whatever its type:
  /// it is refused once.
  written: BTreeMap<ValueId, Option<WrittenDefault>>,
  /// What each other default was read as (or why reading failed). Its text is each
  /// instantiation's own, and is not remembered.
  read: BTreeMap<ValueId, Result<Vec<Node<'a>>, UnreadLiteral>>,
  /// Rendered custom-scalar literals, keyed by their shared literal table row index.
  literals: BTreeMap<u32, CachedLiteral>,
  /// The input fields of each input object, and the values of each enum, sorted by name the first
  /// time a literal asks of that definition.
  members: BTreeMap<DefId, Vec<NamedMember<'a>>>,
  /// Name comparisons made while indexing and searching `members`.
  #[cfg(test)]
  pub(super) comparisons: u64,
  /// Custom-scalar literals parsed by `render_kept_literal`.
  #[cfg(test)]
  pub(super) literal_parses: u64,
  /// Open default literals parsed by `read`.
  #[cfg(test)]
  pub(super) open_parses: u64,
  /// Numeric literal bytes scanned while normalizing or comparing open numeric defaults.
  #[cfg(test)]
  pub(super) number_scan_bytes: u64,
}

/// Why a default was not written.
enum Stop {
  /// The limit was passed.
  Full,
  /// It was refused, and said.
  Refused,
  /// It nests deeper than `Lowering::with_max_nesting_depth` admits, which is to be said.
  TooDeep,
  /// GraphQL has not the same value in the same words, for this reason, which is to be said.
  Untold(Why),
}

impl From<Full> for Stop {
  fn from(_: Full) -> Self {
    Self::Full
  }
}

/// Whether a part of a default was written.
type Told = Result<(), Stop>;

/// Why GraphQL does not say what a default says.
#[derive(Clone, Copy)]
enum Why {
  /// It has no such spelling.
  Spelling,
  /// It is a name, which may be a constant's.
  Name,
  /// No spelling would tell it.
  Form,
}

impl Why {
  /// What to do about it.
  const fn help(self) -> &'static str {
    match self {
      Self::Spelling => SPELLING,
      Self::Name => NAME,
      Self::Form => FORM,
    }
  }
}

/// What a type is to a value of it.
#[derive(Clone, Copy)]
enum Takes {
  /// `true` and `false`.
  Bool,
  /// An integer.
  Int(IntPrimitive),
  /// A float, an `f32` when `single`.
  Float {
    /// Whether it is an `f32`.
    single: bool,
  },
  /// A `string` or a `char`.
  Text,
  /// An `id`: a string or an integer.
  Id,
  /// A `bytes`.
  Bytes,
  /// A value of the enum.
  Enum(DefId),
  /// The fields of an input object.
  Object(DefId),
  /// Any literal, as it is written: a custom scalar's.
  Literal,
  /// A set.
  Set,
  /// A map.
  Map,
  /// A union, or no input at all.
  Other,
}

/// What a value of `def` is written as.
fn takes(model: &Model, def: DefId) -> Takes {
  let of = model.def(def);
  let builtins = model.builtins();
  match of.kind() {
    DefKind::Enum => Takes::Enum(def),
    DefKind::InputObject => Takes::Object(def),
    DefKind::Scalar => match of.intrinsic() {
      Some(Primitive::Bool) => Takes::Bool,
      Some(Primitive::Char) => Takes::Text,
      Some(Primitive::F32) => Takes::Float { single: true },
      Some(Primitive::F64) => Takes::Float { single: false },
      Some(Primitive::Int(int)) => Takes::Int(int),
      None if of.collection() == Some(Collection::Set) => Takes::Set,
      None if of.collection() == Some(Collection::Map) => Takes::Map,
      None if def == builtins.non_zero() => Takes::Other,
      None if def == builtins.type_ref() => Takes::Other,
      None if def == builtins.string() => Takes::Text,
      None if def == builtins.id() => Takes::Id,
      None if def == builtins.bytes() => Takes::Bytes,
      None => Takes::Literal,
    },
    DefKind::Object
    | DefKind::Interface
    | DefKind::Union
    | DefKind::Directive
    | DefKind::Constant
    | DefKind::Alias
    | DefKind::Operation
    | DefKind::Fragment => Takes::Other,
  }
}

// ---- A literal's text, read again ---------------------------------------------------------------

/// A part of a literal that was read again. The parts stand in the order in which they are written,
/// each list and object before what it holds.
struct Node<'a> {
  /// The field that it is the value of; `None` in a list, and for the whole literal.
  field: Option<Field<'a>>,
  /// What it is.
  kind: NodeKind<'a>,
}

/// The name of a field of an object literal.
#[derive(Clone, Copy)]
struct Field<'a> {
  /// The name.
  name: &'a str,
  /// Where it starts in the literal's text.
  at: usize,
}

/// A decimal integer literal normalized once when its node tree is built.
struct CachedInt<'a> {
  /// The source spelling, kept for custom scalars where GraphQL's own spelling rules apply.
  raw: &'a str,
  /// Whether `raw` has GraphQL's own number spelling (no `_` and no leading zeros).
  graphql_spelling: bool,
  /// Whether `raw` carries a leading `-`.
  negative: bool,
  /// Normalized non-zero decimal digits (no `-`, `_`, or leading `0`), or empty for zero.
  digits: Cow<'a, str>,
  /// Value as a single byte (`0..=255`), when it fits.
  byte: Option<u8>,
  /// Value parsed as `f64` and `f32`, computed once for float positions.
  float: Option<number::Float>,
}

/// A decimal float literal normalized once when its node tree is built.
struct CachedFloat<'a> {
  /// The source spelling, kept for custom scalars where GraphQL's own spelling rules apply.
  raw: &'a str,
  /// Whether `raw` has GraphQL's own number spelling (no `_` and no leading zeros).
  graphql_spelling: bool,
  /// Value parsed as `f64` and `f32`, computed once.
  parsed: Option<number::Float>,
}

/// What a part of a literal is.
enum NodeKind<'a> {
  /// `null`.
  Null,
  /// `true` or `false`.
  Bool(bool),
  /// An integer in decimal with no suffix, normalized once on parse.
  Int(CachedInt<'a>),
  /// A float in decimal with no suffix, normalized once on parse.
  Float(CachedFloat<'a>),
  /// The value of a string.
  String(String),
  /// A name.
  Path {
    /// The last segment.
    last: &'a str,
    /// Whether it is the only one, with no root before it.
    bare: bool,
  },
  /// A list of so many values, which follow.
  List(usize),
  /// An empty `set!{}` literal.
  EmptySet,
  /// An empty `map!{}` literal.
  EmptyMap,
  /// An object of so many fields, whose values follow.
  Object(usize),
}

/// A value of the parser's tree that is still to be read.
struct Unread<'a, V> {
  /// The field that it is the value of.
  field: Option<Field<'a>>,
  /// The value.
  value: V,
}

/// What `span`, of the document that `text` is read in, covers of `text`.
fn spelled<'a>(text: &'a str, span: &SimpleSpan) -> Option<&'a str> {
  let start = span.start().checked_sub(BEFORE.len())?;
  text.get(start..span.end().checked_sub(BEFORE.len())?)
}

/// Why reading a literal's text again yielded no tree.
#[derive(Clone, Copy)]
enum UnreadLiteral {
  /// GraphQL has no such literal, or an object repeats a field.
  Spelling,
  /// The literal nests deeper than `Lowering::with_max_nesting_depth` admits.
  TooDeep,
}

/// Notes whether a syntactic parse stopped at the nesting-depth ceiling.
#[derive(Default)]
struct DepthSink {
  /// Whether any error lent by the parser was a nesting or resource limit stop.
  too_deep: bool,
}

impl<S> Report<GraphqlxError<S>> for DepthSink {
  fn error(&mut self, error: &GraphqlxError<S>) -> ControlFlow<()> {
    if matches!(
      error.kind(),
      SyntaxErrorKind::NestingLimit | SyntaxErrorKind::ResourceLimit
    ) {
      self.too_deep = true;
    }
    ControlFlow::Continue(())
  }
}

/// The parts of the literal `text`: `Err(UnreadLiteral::TooDeep)` when it nests deeper than
/// `max_nesting_depth` admits, and `Err(UnreadLiteral::Spelling)` when GraphQL has no such
/// literal, a number with a suffix or a set among others, or when an object in it has one field
/// twice, which GraphQL refuses.
///
/// The text is read inside a document of its own, under `max_nesting_depth` plus one level for the
/// synthetic enclosing input-object brace, by the parser that read it first. One definition of one
/// field with a default and no directive is what proves that the text is one value and nothing
/// else.
fn read<'a>(
  text: &'a str,
  max_nesting_depth: usize,
  scans: &mut ScanCounter,
) -> Result<Vec<Node<'a>>, UnreadLiteral> {
  let probe = format!("{BEFORE}{text} }}");
  let mut sink = DepthSink::default();
  let document: TypeSystemDocument<&str> = Syntactic::with_limits(
    SyntacticLimits::with_max_nesting_depth(max_nesting_depth.saturating_add(1)),
  )
  .type_system_document(probe.as_str(), &mut sink)
  .map_err(|_: Rejected| {
    if sink.too_deep {
      UnreadLiteral::TooDeep
    } else {
      UnreadLiteral::Spelling
    }
  })?
  .into_components()
  .document;
  nodes_of(text, &document, scans).ok_or(UnreadLiteral::Spelling)
}

/// Walks the single default value in `document`, slicing spellings back out of `text`.
fn nodes_of<'a>(
  text: &'a str,
  document: &TypeSystemDocument<&str>,
  scans: &mut ScanCounter,
) -> Option<Vec<Node<'a>>> {
  let [PackageItem::Definition(described)] = document.definitions() else {
    return None;
  };
  let TypeSystemDefinition::Type(TypeDefinition::InputObject(input)) = described.node() else {
    return None;
  };
  let [field] = input
    .fields_definition()?
    .target()
    .input_value_definitions()
  else {
    return None;
  };
  let field = field.node();
  if field.directives().is_some() {
    return None;
  }
  let mut nodes: Vec<Node<'_>> = Vec::new();
  let mut unread = vec![Unread {
    field: None,
    value: field.default_value()?.value(),
  }];
  while let Some(Unread { field, value }) = unread.pop() {
    // No arm for whatever is left: a new form of the language has to be told here.
    let kind = match value {
      ConstInputValue::Null(_) => NodeKind::Null,
      ConstInputValue::Boolean(boolean) => NodeKind::Bool(boolean.value()),
      ConstInputValue::Int(int) => match int.source() {
        LitInt::Decimal(_) if int.source().suffix().is_none() => {
          let raw = spelled(text, value.as_span())?;
          scans.record(raw.len());
          NodeKind::Int(parse_cached_int(raw)?)
        }
        LitInt::Decimal(_) | LitInt::Hex(_) | LitInt::Binary(_) | LitInt::Octal(_) => return None,
      },
      ConstInputValue::Float(float) => match float.source() {
        LitFloat::Decimal(_) if float.source().suffix().is_none() => {
          let raw = spelled(text, value.as_span())?;
          scans.record(raw.len());
          NodeKind::Float(parse_cached_float(raw))
        }
        LitFloat::Decimal(_) | LitFloat::Hex(_) => return None,
      },
      ConstInputValue::String(_) => {
        let mut cooked = String::new();
        decode_string_value_to_string(spelled(text, value.as_span())?.as_bytes(), &mut cooked)
          .ok()?;
        NodeKind::String(cooked)
      }
      ConstInputValue::Enum(path) => {
        let path = path.source();
        let last = path.segments().last()?;
        NodeKind::Path {
          last: spelled(text, last.as_span())?,
          bare: path.segments().len() == 1 && matches!(path.root(), PathRoot::Relative),
        }
      }
      ConstInputValue::List(list) => {
        let values = list.values();
        for value in values.iter().rev() {
          unread.push(Unread { field: None, value });
        }
        NodeKind::List(values.len())
      }
      ConstInputValue::Object(object) => {
        let fields = object.fields();
        let mut names: BTreeSet<&str> = BTreeSet::new();
        for field in fields.iter().rev() {
          let span = field.name().as_span();
          let name = spelled(text, span)?;
          if !names.insert(name) {
            return None;
          }
          let at = span.start().checked_sub(BEFORE.len())?;
          unread.push(Unread {
            field: Some(Field { name, at }),
            value: field.value(),
          });
        }
        NodeKind::Object(fields.len())
      }
      ConstInputValue::Set(set) if set.values().is_empty() => NodeKind::EmptySet,
      ConstInputValue::Map(map) if map.entries().is_empty() => NodeKind::EmptyMap,
      ConstInputValue::Set(_)
      | ConstInputValue::Map(_)
      | ConstInputValue::Char(_)
      | ConstInputValue::TypedObject(_)
      | ConstInputValue::Typed(_)
      | ConstInputValue::Block(_)
      | ConstInputValue::Paren(_)
      | ConstInputValue::Bytes(_)
      | ConstInputValue::Id(_)
      | ConstInputValue::Expression(_) => return None,
    };
    nodes.push(Node { field, kind });
  }
  Some(nodes)
}

/// Whether GraphQL spells the decimal number `text` so. GraphQLx admits a `_` among the digits and
/// zeros in front of them, and GraphQL neither.
fn is_graphql_number(text: &str) -> bool {
  let digits = text.strip_prefix('-').unwrap_or(text).as_bytes();
  !digits.contains(&b'_') && !matches!(digits, [b'0', b'0'..=b'9', ..])
}

/// Normalizes a decimal GraphQLx integer literal in a single pass so subsequent comparisons and
/// emissions never re-scan leading zeros or underscores.
fn parse_cached_int(raw: &str) -> Option<CachedInt<'_>> {
  let (negative, rest) = match raw.strip_prefix('-') {
    Some(rest) => (true, rest),
    None => (false, raw),
  };
  let bytes = rest.as_bytes();
  let mut any = false;
  let mut has_underscore = false;
  let mut first_sig: Option<usize> = None;
  let mut sig_has_underscore = false;
  for (index, &byte) in bytes.iter().enumerate() {
    if byte == b'_' {
      has_underscore = true;
      if first_sig.is_some() {
        sig_has_underscore = true;
      }
      continue;
    }
    if !byte.is_ascii_digit() {
      return None;
    }
    any = true;
    if first_sig.is_none() && byte != b'0' {
      first_sig = Some(index);
    }
  }
  if !any {
    return None;
  }
  let graphql_spelling = !has_underscore && !matches!(bytes, [b'0', b'0'..=b'9', ..]);
  let digits: Cow<'_, str> = match first_sig {
    None => Cow::Borrowed(""),
    Some(start) if !sig_has_underscore => Cow::Borrowed(&rest[start..]),
    Some(start) => {
      let mut out = String::with_capacity(rest.len() - start);
      for &byte in &bytes[start..] {
        if byte != b'_' {
          out.push(char::from(byte));
        }
      }
      Cow::Owned(out)
    }
  };
  let byte = if digits.is_empty() {
    Some(0)
  } else if !negative && digits.len() <= 3 {
    digits.parse::<u8>().ok()
  } else {
    None
  };
  let float = if digits.is_empty() {
    let zero = if negative { -0.0 } else { 0.0 };
    Some(number::Float {
      value: Some(zero),
      single: Some(zero as f32),
    })
  } else if digits.len() > 309 {
    // 10^309 exceeds f64::MAX (~1.8e308), so any longer decimal integer overflows both f64 and f32.
    Some(number::Float {
      value: None,
      single: None,
    })
  } else if negative {
    let mut signed = String::with_capacity(digits.len() + 1);
    signed.push('-');
    signed.push_str(&digits);
    number::decimal_float(signed.as_bytes())
  } else {
    number::decimal_float(digits.as_bytes())
  };
  Some(CachedInt {
    raw,
    graphql_spelling,
    negative,
    digits,
    byte,
    float,
  })
}

/// Normalizes a decimal GraphQLx float literal once on parse.
fn parse_cached_float(raw: &str) -> CachedFloat<'_> {
  CachedFloat {
    raw,
    graphql_spelling: is_graphql_number(raw),
    parsed: number::decimal_float(raw.as_bytes()),
  }
}

/// An open list or object while rendering a standalone custom-scalar literal.
struct KeptOpen {
  /// How many entries remain before closing.
  left: usize,
  /// Whether nothing has been written inside this container yet.
  first: bool,
  /// Closing delimiter (`"]"` or `"}"`).
  end: &'static str,
}

/// Parses and renders `text`, a custom-scalar literal kept as written, independently of any
/// surrounding default text, bounded by `max_nesting_depth` and `max_bytes`.
fn render_kept_literal(text: &str, max_nesting_depth: usize, max_bytes: usize) -> CachedLiteral {
  let mut scans = ScanCounter::default();
  let nodes = match read(text, max_nesting_depth, &mut scans) {
    Ok(nodes) => nodes,
    Err(UnreadLiteral::TooDeep) => return CachedLiteral::TooDeep,
    Err(UnreadLiteral::Spelling) => return CachedLiteral::Spelling,
  };
  let mut out = String::new();
  let push = |out: &mut String, piece: &str| -> Written {
    if piece.len() > max_bytes - out.len() {
      return Err(Full);
    }
    out.push_str(piece);
    Ok(())
  };
  let mut open: Vec<KeptOpen> = Vec::new();
  let mut max_depth: usize = 0;
  for Node { field, kind } in &nodes {
    if let Some(holder) = open.last_mut() {
      holder.left = holder.left.saturating_sub(1);
      if !core::mem::replace(&mut holder.first, false) && push(&mut out, ", ").is_err() {
        return CachedLiteral::Full;
      }
    }
    if let Some(field) = field
      && (push(&mut out, field.name).is_err() || push(&mut out, ": ").is_err())
    {
      return CachedLiteral::Full;
    }
    match kind {
      &NodeKind::List(left) => {
        if push(&mut out, "[").is_err() {
          return CachedLiteral::Full;
        }
        open.push(KeptOpen {
          left,
          first: true,
          end: "]",
        });
        max_depth = max_depth.max(open.len());
      }
      &NodeKind::Object(left) => {
        if push(&mut out, "{").is_err() {
          return CachedLiteral::Full;
        }
        open.push(KeptOpen {
          left,
          first: true,
          end: "}",
        });
        max_depth = max_depth.max(open.len());
      }
      NodeKind::Null => {
        if push(&mut out, "null").is_err() {
          return CachedLiteral::Full;
        }
      }
      NodeKind::Bool(is) => {
        if push(&mut out, if *is { "true" } else { "false" }).is_err() {
          return CachedLiteral::Full;
        }
      }
      NodeKind::Int(CachedInt {
        raw,
        graphql_spelling,
        ..
      })
      | NodeKind::Float(CachedFloat {
        raw,
        graphql_spelling,
        ..
      }) => {
        if !graphql_spelling {
          return CachedLiteral::Spelling;
        }
        if push(&mut out, raw).is_err() {
          return CachedLiteral::Full;
        }
      }
      NodeKind::String(text) => {
        if push(&mut out, "\"").is_err()
          || escape(text, |piece: &str| push(&mut out, piece)).is_err()
          || push(&mut out, "\"").is_err()
        {
          return CachedLiteral::Full;
        }
      }
      NodeKind::Path { last, bare: true } => {
        if push(&mut out, last).is_err() {
          return CachedLiteral::Full;
        }
      }
      NodeKind::Path { bare: false, .. } | NodeKind::EmptySet | NodeKind::EmptyMap => {
        return CachedLiteral::Spelling;
      }
    }
    while let Some(done) = open.pop_if(|holder: &mut KeptOpen| holder.left == 0) {
      if push(&mut out, done.end).is_err() {
        return CachedLiteral::Full;
      }
    }
  }
  CachedLiteral::Text {
    text: out,
    depth: max_depth,
  }
}

// ---- Writing ------------------------------------------------------------------------------------

/// The text as something that is formatted into, piece by piece and within its bound.
struct Formatted<'w, 'l, 'a>(&'w mut Writer<'l, 'a>);

impl fmt::Write for Formatted<'_, '_, '_> {
  fn write_str(&mut self, piece: &str) -> fmt::Result {
    self.0.push(piece).map_err(|_: Full| fmt::Error)
  }
}

/// A default being written.
#[derive(Clone, Copy)]
struct Stated<'a> {
  /// The member that has it.
  member: Member<'a>,
  /// Where it is written.
  at: Location,
}

/// What is still to write of a value of the model.
enum Step<'a> {
  /// A value.
  Value(ValueId),
  /// Literal syntax that neither opens nor closes a bracket.
  Text(&'static str),
  /// A closing bracket (`}` or `]`).
  Close(&'static str),
  /// The rest of a list or a set.
  Items(Rest<slice::Iter<'a, ValueId>>),
  /// The rest of a map.
  Entries(Rest<slice::Iter<'a, (ValueId, ValueId)>>),
  /// The rest of an object.
  Fields {
    /// The remaining entries.
    rest: Rest<slice::Iter<'a, ObjectEntry>>,
    /// Whether this object was coerced for another instantiation and must write out entries filled
    /// by field defaults too.
    write_filled: bool,
  },
}

/// What is left of a value that holds others.
struct Rest<I> {
  /// What is left.
  left: I,
  /// Whether nothing of it was written yet.
  first: bool,
}

impl<I> Rest<I> {
  /// All of `left`.
  const fn new(left: I) -> Self {
    Self { left, first: true }
  }

  /// What stands before the next, which is no longer the first then.
  fn comma(&mut self) -> &'static str {
    if core::mem::replace(&mut self.first, false) {
      ""
    } else {
      ", "
    }
  }
}

/// A list or an object of a literal that is open.
struct Open {
  /// How many of its parts are left.
  left: usize,
  /// Whether nothing of it was written yet.
  first: bool,
  /// What its parts are of.
  holds: Holds,
  /// What ends it.
  end: &'static str,
  /// How many lists stand around it, each for it alone.
  around: usize,
}

/// What the parts of an open list or object are of.
enum Holds {
  /// A list's elements are of this type.
  Elements(RowId),
  /// A `bytes` value written as a list of byte integers, collected until the list closes.
  Bytes(Vec<u8>),
  /// An object's are the fields of this input object.
  Fields(RowId),
  /// A custom scalar keeps them as they are written.
  Kept,
}

/// Text, mark, and bracket-depth state saved before writing a default, so a refusal restores
/// everything cleanly.
#[derive(Clone, Copy)]
struct Checkpoint {
  /// Text length before ` = `.
  text: usize,
  /// Mark count before ` = `.
  marks: usize,
  /// Open bracket depth before ` = `.
  open_depth: usize,
  /// Maximum bracket depth observed before ` = `.
  max_depth: usize,
  /// Base depth saved before starting this default.
  default_base_depth: usize,
}

impl<'a> Writer<'_, 'a> {
  /// Adds `piece`, which opens one nesting bracket inside a default value, refusing with
  /// `Stop::TooDeep` if the depth inside the default would exceed `self.max_nesting_depth`.
  fn open_default_bracket(&mut self, piece: &str) -> Told {
    let depth = self
      .open_depth
      .saturating_sub(self.default_base_depth)
      .saturating_add(1);
    if depth > self.max_nesting_depth {
      return Err(Stop::TooDeep);
    }
    self.push_open(piece)?;
    Ok(())
  }

  /// Records `extra` nested brackets opened and closed inside a default value, refusing with
  /// `Stop::TooDeep` if the resulting depth inside the default would exceed
  /// `self.max_nesting_depth`.
  fn check_default_depth(&mut self, extra: usize) -> Told {
    let depth = self
      .open_depth
      .saturating_sub(self.default_base_depth)
      .saturating_add(extra);
    if depth > self.max_nesting_depth {
      return Err(Stop::TooDeep);
    }
    self.note_depth(extra);
    Ok(())
  }

  /// Adds ` = ` and the default of the member `id`, when it has one. The type of the row `within`
  /// has the member, with the type `used` there. A default that is refused is reported, and
  /// nothing of it is written.
  pub(super) fn default(&mut self, id: MemberId, within: RowId, used: Use) -> Written {
    let model = self.lowered.model;
    let member = model.member(id);
    let (Some(value), Some(written)) = (member.default(), member.ty()) else {
      return Ok(());
    };
    if let Some(None) = self.defaults.written.get(&value) {
      return Ok(());
    }
    let saved = Checkpoint {
      text: self.text.len(),
      marks: self.marks.len(),
      open_depth: self.open_depth,
      max_depth: self.max_depth,
      default_base_depth: self.default_base_depth,
    };
    self.default_base_depth = saved.open_depth;
    self.push(" = ")?;
    let default = Stated {
      member,
      at: model.value(value).location(),
    };
    self.mark(default.at);
    let closed = model.ty(model.type_expr(written).ty()).is_closed();
    let (open_within, told) = if closed {
      (None, self.closed_default(default, value))
    } else {
      (
        Some(within),
        self.open_default(default, value, within, used),
      )
    };
    self.settle_default(default, value, open_within, saved, told)
  }

  /// Finishes writing `default`: leaves it as written on `Ok`, stops on `Full`, and truncates and
  /// records it as refused on any other stop, reporting a `TooDeep` or `Untold` if one reaches
  /// here (`within` is `None` for closed defaults and `Some(row)` for open defaults).
  fn settle_default(
    &mut self,
    default: Stated<'a>,
    value: ValueId,
    within: Option<RowId>,
    saved: Checkpoint,
    told: Told,
  ) -> Written {
    match told {
      Ok(()) => {
        self.default_base_depth = saved.default_base_depth;
        Ok(())
      }
      Err(Stop::Full) => Err(Full),
      Err(Stop::Refused) => {
        self.text.truncate(saved.text);
        self.marks.truncate(saved.marks);
        self.open_depth = saved.open_depth;
        self.max_depth = saved.max_depth;
        self.default_base_depth = saved.default_base_depth;
        self.defaults.written.insert(value, None);
        Ok(())
      }
      Err(Stop::TooDeep) => {
        let _ = self.too_deep(default, value);
        self.text.truncate(saved.text);
        self.marks.truncate(saved.marks);
        self.open_depth = saved.open_depth;
        self.max_depth = saved.max_depth;
        self.default_base_depth = saved.default_base_depth;
        self.defaults.written.insert(value, None);
        Ok(())
      }
      Err(Stop::Untold(why)) => {
        match within {
          None => {
            let _ = self.untold(default, value, why);
          }
          Some(within) => {
            let _ = self.untold_in(default, within, why);
          }
        }
        self.text.truncate(saved.text);
        self.marks.truncate(saved.marks);
        self.open_depth = saved.open_depth;
        self.max_depth = saved.max_depth;
        self.default_base_depth = saved.default_base_depth;
        self.defaults.written.insert(value, None);
        Ok(())
      }
    }
  }

  /// Adds `default`, the value `id`, whose type names no type parameter: put together once, and
  /// copied for each other instantiation.
  fn closed_default(&mut self, default: Stated<'a>, id: ValueId) -> Told {
    if let Some(Some(cached)) = self.defaults.written.get(&id) {
      let WrittenDefault { range, depth } = cached.clone();
      self.check_default_depth(depth)?;
      self.room(range.len())?;
      self.text.extend_from_within(range);
      return Ok(());
    }
    let start = self.text.len();
    let base_depth = self.open_depth;
    let outer_max = self.max_depth;
    self.max_depth = base_depth;
    self.value(default, id)?;
    let depth = self.max_depth.saturating_sub(base_depth);
    self.max_depth = outer_max.max(self.max_depth);
    let range = start..self.text.len();
    self
      .defaults
      .written
      .insert(id, Some(WrittenDefault { range, depth }));
    Ok(())
  }

  /// Adds the value `id` of the model, in `default`, each part by its kind and its own type.
  fn value(&mut self, default: Stated<'a>, id: ValueId) -> Told {
    let model = self.lowered.model;
    let mut steps: Vec<Step<'a>> = vec![Step::Value(id)];
    while let Some(step) = steps.pop() {
      match step {
        Step::Text(text) => self.push(text)?,
        Step::Close(text) => self.push_close(text)?,
        Step::Items(mut rest) => match rest.left.next() {
          Some(&item) => {
            self.push(rest.comma())?;
            steps.extend([Step::Items(rest), Step::Value(item)]);
          }
          None => self.push_close("]")?,
        },
        Step::Entries(mut rest) => match rest.left.next() {
          Some(&(key, value)) => {
            self.push(rest.comma())?;
            self.open_default_bracket("{key: ")?;
            steps.extend([
              Step::Entries(rest),
              Step::Close("}"),
              Step::Value(value),
              Step::Text(", value: "),
              Step::Value(key),
            ]);
          }
          None => self.push_close("]")?,
        },
        Step::Fields {
          mut rest,
          write_filled,
        } => {
          // An entry with no name is a default that GraphQL fills itself, unless the object was
          // coerced for another instantiation whose field defaults may differ from this one's.
          let mut next = None;
          for entry in rest.left.by_ref() {
            let field = entry.field();
            match entry.name() {
              Some(at) => {
                next = Some((field, Some(at), entry.value()));
                break;
              }
              None if write_filled => {
                if self.is_left_out(field) {
                  // A filled entry may be skipped when excluded only when its value matches the
                  // field's invariant default; otherwise omitting it would silently drop a value
                  // that differs from the destination instantiation's default.
                  let same = match field_default(model, field) {
                    Some(declared) => self.same_value(default, entry.value(), declared)?,
                    None => false,
                  };
                  if !same {
                    next = Some((field, None, entry.value()));
                    break;
                  }
                } else {
                  next = Some((field, None, entry.value()));
                  break;
                }
              }
              None => {}
            }
          }
          let Some((field, at, value)) = next else {
            self.push_close("}")?;
            continue;
          };
          if self.is_left_out(field) {
            let at = at.unwrap_or_else(|| model.value(value).location());
            return Err(self.sets_left_out(default, field, at));
          }
          self.push(rest.comma())?;
          self.push(model.member(field).name())?;
          self.push(": ")?;
          steps.extend([Step::Fields { rest, write_filled }, Step::Value(value)]);
        }
        Step::Value(id) => {
          match self.one(id, &mut steps) {
            Err(Stop::Untold(why)) => return Err(self.untold(default, id, why)),
            told => told?,
          };
        }
      }
    }
    Ok(())
  }

  /// Adds the value `id`, or its beginning, and puts what it holds on `steps`.
  fn one(&mut self, id: ValueId, steps: &mut Vec<Step<'a>>) -> Told {
    let model = self.lowered.model;
    let value = model.value(id);
    match value.kind() {
      ValueKind::Null => self.push("null")?,
      ValueKind::Bool(is) => self.push(if is { "true" } else { "false" })?,
      ValueKind::Char(ch) => self.quoted(ch.encode_utf8(&mut [0; 4]))?,
      ValueKind::String(text) => self.quoted(text)?,
      ValueKind::Bytes(bytes) => self.base64(bytes)?,
      ValueKind::Int(int) => {
        let as_text = match self.taken_by(value.ty()) {
          Takes::Int(int) => is_text_integer(int),
          Takes::Id => false,
          _ => return Err(Stop::Untold(Why::Form)),
        };
        let quote = if as_text { "\"" } else { "" };
        self.push(quote)?;
        self.integer(int.is_negative(), int.magnitude())?;
        self.push(quote)?;
      }
      ValueKind::Float(float) => {
        let Takes::Float { .. } = self.taken_by(value.ty()) else {
          return Err(Stop::Untold(Why::Form));
        };
        self.float(float.to_f64())?;
      }
      ValueKind::Enum(of) => self.push(model.member(of.value()).name())?,
      ValueKind::List(items) | ValueKind::Set(items) => {
        self.open_default_bracket("[")?;
        steps.push(Step::Items(Rest::new(items.iter())));
      }
      ValueKind::Map(entries) => {
        self.open_default_bracket("[")?;
        steps.push(Step::Entries(Rest::new(entries.iter())));
      }
      ValueKind::Object(entries) => {
        // GraphQL refuses a field that is written twice, and nothing says which of the two counts.
        let mut fields: BTreeSet<MemberId> = BTreeSet::new();
        for entry in entries {
          if entry.name().is_some() && !fields.insert(entry.field()) {
            return Err(Stop::Untold(Why::Spelling));
          }
        }
        self.open_default_bracket("{")?;
        steps.push(Step::Fields {
          rest: Rest::new(entries.iter()),
          write_filled: value.is_converted_object(),
        });
      }
      ValueKind::Variant(variant) => self.variant(value.ty(), variant, steps)?,
      ValueKind::Literal(literal) => {
        if !matches!(self.taken_by(value.ty()), Takes::Literal) {
          return Err(Stop::Untold(Why::Form));
        }
        self.kept_literal(value.literal_row(), literal.text())?;
      }
      // No input of an analysis that is ok holds either.
      ValueKind::Type(_) | ValueKind::Unresolved => return Err(Stop::Untold(Why::Form)),
    }
    Ok(())
  }

  /// Writes a custom-scalar literal kept as written, caching the rendered output per shared
  /// literal table row so copies never re-parse the source text.
  fn kept_literal(&mut self, row: Option<u32>, text: &str) -> Told {
    let emit = |out: &mut String,
                max: usize,
                open_depth: usize,
                default_base_depth: usize,
                max_nesting_depth: usize,
                max_depth: &mut usize,
                entry: &CachedLiteral|
     -> Told {
      match entry {
        CachedLiteral::Text {
          text: rendered,
          depth,
        } => {
          if open_depth
            .saturating_sub(default_base_depth)
            .saturating_add(*depth)
            > max_nesting_depth
          {
            return Err(Stop::TooDeep);
          }
          if rendered.len() > max - out.len() {
            return Err(Stop::Full);
          }
          out.push_str(rendered);
          *max_depth = (*max_depth).max(open_depth.saturating_add(*depth));
          Ok(())
        }
        CachedLiteral::Full => Err(Stop::Full),
        CachedLiteral::TooDeep => Err(Stop::TooDeep),
        CachedLiteral::Spelling => Err(Stop::Untold(Why::Spelling)),
      }
    };
    if let Some(row) = row {
      let entry = self.defaults.literals.entry(row).or_insert_with(|| {
        #[cfg(test)]
        {
          self.defaults.literal_parses = self.defaults.literal_parses.saturating_add(1);
        }
        render_kept_literal(text, self.max_nesting_depth, self.max)
      });
      return emit(
        &mut self.text,
        self.max,
        self.open_depth,
        self.default_base_depth,
        self.max_nesting_depth,
        &mut self.max_depth,
        entry,
      );
    }
    #[cfg(test)]
    {
      self.defaults.literal_parses = self.defaults.literal_parses.saturating_add(1);
    }
    let rendered = render_kept_literal(text, self.max_nesting_depth, self.max);
    emit(
      &mut self.text,
      self.max,
      self.open_depth,
      self.default_base_depth,
      self.max_nesting_depth,
      &mut self.max_depth,
      &rendered,
    )
  }

  /// Adds the beginning of `variant`, a value of the union `ty`: the field of its member. A member
  /// that is a union has no field, and the variant inside says which has.
  fn variant(&mut self, ty: TyId, variant: VariantValue, steps: &mut Vec<Step<'a>>) -> Told {
    let lowered = self.lowered;
    let model = lowered.model;
    let untold = Stop::Untold(Why::Form);
    let (Some(index), Some(value)) = (variant.index(), variant.value()) else {
      return Err(untold);
    };
    let Some(union) = lowered.named.closed.find(model, ty) else {
      return Err(untold);
    };
    let Some(def) = lowered.named.closed.rows.def(union) else {
      return Err(untold);
    };
    let Some(&member) = model.def(def).union_members().get(index as usize) else {
      return Err(untold);
    };
    if let Some(key) = lowered.named.keys.get(&Around { union, member }) {
      self.open_default_bracket("{")?;
      self.push(key)?;
      self.push(": ")?;
      steps.push(Step::Close("}"));
    } else if !matches!(model.value(value).kind(), ValueKind::Variant(_)) {
      return Err(untold);
    }
    steps.push(Step::Value(value));
    Ok(())
  }

  /// Adds `default`, the value `id`, whose type names a type parameter, as it is for the type
  /// `used` in the type of the row `within`.
  fn open_default(&mut self, default: Stated<'a>, id: ValueId, within: RowId, used: Use) -> Told {
    let literal: Literal<'a> = match self.lowered.model.value(id).kind() {
      ValueKind::Literal(literal) => literal,
      // `null`, and lists, sets and maps that are empty: the same for each instantiation.
      ValueKind::Null | ValueKind::List(_) | ValueKind::Set(_) | ValueKind::Map(_) => {
        return self.value(default, id);
      }
      _ => return Err(self.untold_in(default, within, Why::Form)),
    };
    let cached = match self.defaults.read.remove(&id) {
      Some(cached) => cached,
      None => {
        #[cfg(test)]
        {
          self.defaults.open_parses = self.defaults.open_parses.saturating_add(1);
        }
        let mut scans = ScanCounter::default();
        let parsed = read(literal.text(), self.max_nesting_depth, &mut scans);
        #[cfg(test)]
        {
          self.defaults.number_scan_bytes =
            self.defaults.number_scan_bytes.saturating_add(scans.bytes);
        }
        parsed
      }
    };
    let nodes = match cached {
      Ok(nodes) => nodes,
      Err(why) => {
        self.defaults.read.insert(id, Err(why));
        return match why {
          UnreadLiteral::TooDeep => Err(self.too_deep(default, id)),
          UnreadLiteral::Spelling => {
            let why = match self.taken_under(used.ty) {
              Takes::Other | Takes::Set | Takes::Map => Why::Form,
              _ => Why::Spelling,
            };
            Err(self.untold_in(default, within, why))
          }
        };
      }
    };
    let place = Place {
      ty: used.ty,
      default,
    };
    let outcome = self.literal(&nodes, Some(place));
    self.defaults.read.insert(id, Ok(nodes));
    match outcome {
      Ok(()) => Ok(()),
      Err(Stop::Untold(why)) => Err(self.untold_in(default, within, why)),
      Err(stop) => Err(stop),
    }
  }

  /// Adds the literal that was read as `nodes`: as a value of the type at `place`, or, with none,
  /// as a custom scalar keeps it, whose names are names, since a constant would have been its
  /// value.
  fn literal(&mut self, nodes: &[Node<'a>], place: Option<Place<'a>>) -> Told {
    let model = self.lowered.model;
    let rows = &self.lowered.named.closed.rows;
    let mut open: Vec<Open> = Vec::new();
    for Node { field, kind } in nodes {
      let mut ty: Option<RowId> = place.map(|place: Place<'a>| place.ty);
      if let Some(holder) = open.last_mut() {
        holder.left = holder.left.saturating_sub(1);
        if let Holds::Bytes(bytes) = &mut holder.holds {
          match kind {
            NodeKind::Int(int) => {
              let Some(byte) = int.byte else {
                return Err(Stop::Untold(Why::Spelling));
              };
              bytes.push(byte);
            }
            NodeKind::Path { .. } => return Err(Stop::Untold(Why::Name)),
            _ => return Err(Stop::Untold(Why::Form)),
          }
          self.close_open(&mut open)?;
          continue;
        }
        if !core::mem::replace(&mut holder.first, false) {
          self.push(", ")?;
        }
        ty = match (&holder.holds, field, place) {
          (&Holds::Elements(element), _, _) => Some(element),
          (&Holds::Fields(object), Some(field), Some(place)) => {
            Some(self.field_type(place.default, object, *field)?)
          }
          (Holds::Kept | Holds::Fields(_) | Holds::Bytes(_), _, _) => None,
        };
      }
      if let Some(field) = field {
        self.push(field.name)?;
        self.push(": ")?;
      }
      let mut expected = Takes::Literal;
      // A value that is no list, where one is expected, is the one element of it.
      let mut around: usize = 0;
      let mut element = None;
      if let Some(mut row) = ty
        && !matches!(kind, NodeKind::Null)
      {
        loop {
          let held = rows.args(row).first().map(|arg: &Arg| arg.ty);
          match (rows.head(row), held) {
            (Head::List, Some(held)) if matches!(kind, NodeKind::List(_)) => {
              element = Some(held);
              break;
            }
            (Head::List, Some(held)) => {
              self.open_default_bracket("[")?;
              around = around.saturating_add(1);
              row = held;
            }
            (Head::Def(def), Some(held)) if def == model.builtins().non_zero() => {
              row = held;
            }
            (Head::Def(def), _) => {
              expected = takes(model, def);
              ty = Some(row);
              break;
            }
            (Head::List, None) => return Err(Stop::Untold(Why::Form)),
          }
        }
      }
      let holds = match (kind, expected) {
        (NodeKind::List(_), _) if element.is_some() => element.map(Holds::Elements),
        (&NodeKind::List(left), Takes::Bytes) => Some(Holds::Bytes(Vec::with_capacity(left))),
        (NodeKind::List(_) | NodeKind::Object(_), Takes::Literal) => Some(Holds::Kept),
        (NodeKind::Object(_), Takes::Object(_)) => ty.map(Holds::Fields),
        (NodeKind::List(_) | NodeKind::Object(_), _) => return Err(Stop::Untold(Why::Form)),
        _ => None,
      };
      match (kind, holds) {
        (&NodeKind::List(left) | &NodeKind::Object(left), Some(holds)) => {
          let (start, end) = match (&holds, kind) {
            (Holds::Bytes(_), _) => ("", ""),
            (_, NodeKind::List(_)) => ("[", "]"),
            _ => ("{", "}"),
          };
          if !start.is_empty() {
            self.open_default_bracket(start)?;
          }
          open.push(Open {
            left,
            first: true,
            holds,
            end,
            around,
          });
        }
        _ => {
          self.leaf(kind, expected, place.is_none())?;
          self.close_lists(around)?;
        }
      }
      self.close_open(&mut open)?;
    }
    Ok(())
  }

  /// Closes every finished container at the top of `open`.
  fn close_open(&mut self, open: &mut Vec<Open>) -> Written {
    while let Some(done) = open.pop_if(|holder: &mut Open| holder.left == 0) {
      if let Holds::Bytes(bytes) = done.holds {
        self.base64(&bytes)?;
      } else {
        self.push_close(done.end)?;
      }
      self.close_lists(done.around)?;
    }
    Ok(())
  }

  /// Adds `kind`, a part of a literal that holds no other, where a type that takes `takes` stands.
  /// `names` says that a name is one, and no constant's.
  fn leaf(&mut self, kind: &NodeKind<'a>, takes: Takes, names: bool) -> Told {
    let spelling = Err(Stop::Untold(Why::Spelling));
    match (kind, takes) {
      (NodeKind::Null, _) => self.push("null")?,
      (NodeKind::EmptySet, Takes::Set) | (NodeKind::EmptyMap, Takes::Map) => {
        self.check_default_depth(1)?;
        self.push("[]")?;
      }
      (_, Takes::Other | Takes::Set | Takes::Map) => return Err(Stop::Untold(Why::Form)),
      (NodeKind::Bool(is), Takes::Bool | Takes::Literal) => {
        self.push(if *is { "true" } else { "false" })?;
      }
      (NodeKind::Int(int), Takes::Int(kind)) => {
        let quote = if is_text_integer(kind) { "\"" } else { "" };
        self.push(quote)?;
        self.cached_decimal(int)?;
        self.push(quote)?;
      }
      (NodeKind::Int(int), Takes::Id) => self.cached_decimal(int)?,
      (
        NodeKind::Int(CachedInt { float: parsed, .. })
        | NodeKind::Float(CachedFloat { parsed, .. }),
        Takes::Float { single },
      ) => {
        let Some(read) = *parsed else {
          return spelling;
        };
        let value = if single {
          read.single.map(f64::from)
        } else {
          read.value
        };
        let Some(value) = value else {
          return spelling;
        };
        self.float(value)?;
      }
      (
        NodeKind::Int(CachedInt {
          raw,
          graphql_spelling,
          ..
        })
        | NodeKind::Float(CachedFloat {
          raw,
          graphql_spelling,
          ..
        }),
        Takes::Literal,
      ) => {
        if !graphql_spelling {
          return spelling;
        }
        self.push(raw)?;
      }
      (NodeKind::String(text), Takes::Text | Takes::Id | Takes::Literal) => self.quoted(text)?,
      (NodeKind::String(text), Takes::Bytes) => self.base64(text.as_bytes())?,
      (NodeKind::Path { last, .. }, Takes::Enum(def)) => {
        // A constant that shares its name with a value of the enum is refused by the analysis, so
        // a name that is a value's is that value.
        if self.member_of(def, last).is_none() {
          return Err(Stop::Untold(Why::Name));
        }
        self.push(last)?;
      }
      (NodeKind::Path { last, bare: true }, Takes::Literal) if names => self.push(last)?,
      (NodeKind::Path { .. }, Takes::Literal) if names => return spelling,
      (NodeKind::Path { .. }, _) => return Err(Stop::Untold(Why::Name)),
      _ => return spelling,
    }
    Ok(())
  }

  /// Adds the ends of `count` lists.
  fn close_lists(&mut self, count: usize) -> Written {
    iter::repeat_n("]", count).try_for_each(|end: &str| self.push_close(end))
  }

  /// The input field or enum value named `name` on `def`, indexed the first time a literal asks
  /// of `def`.
  fn member_of(&mut self, def: DefId, name: &str) -> Option<MemberId> {
    member_of_in(
      self.lowered.model,
      &mut self.defaults.members,
      #[cfg(test)]
      &mut self.defaults.comparisons,
      def,
      name,
    )
  }

  /// The type of the field `field`, which a literal of `default` sets, in the input object
  /// `object`.
  fn field_type(
    &mut self,
    default: Stated<'a>,
    object: RowId,
    field: Field<'a>,
  ) -> Result<RowId, Stop> {
    let def = self
      .lowered
      .named
      .closed
      .rows
      .def(object)
      .ok_or(Stop::Untold(Why::Form))?;
    let member = self
      .member_of(def, field.name)
      .ok_or(Stop::Untold(Why::Form))?;
    if self.is_left_out(member) {
      let at = default.at.span().map_or(default.at, |whole: SimpleSpan| {
        let start = whole.start().saturating_add(field.at);
        Location::new(
          default.at.source(),
          SimpleSpan::new(start, start.saturating_add(field.name.len())),
        )
      });
      return Err(self.sets_left_out(default, member, at));
    }
    let held = Held { ty: object, member };
    match self.lowered.named.uses.get(&held) {
      Some(used) => Ok(used.ty),
      None => Err(Stop::Untold(Why::Form)),
    }
  }

  // ---- What a type takes ------------------------------------------------------------------------

  /// Whether the coerced value `filled` is structurally identical to `declared`, an invariant
  /// default stored on the field or its non-generic type definition. Propagates a nesting-depth
  /// limit stop when re-parsing an open default exceeds `max_nesting_depth`.
  fn same_value(
    &mut self,
    default: Stated<'a>,
    filled: ValueId,
    declared: ValueId,
  ) -> Result<bool, Stop> {
    let model = self.lowered.model;
    let mut pending: Vec<(ValueId, ValueId)> = vec![(filled, declared)];
    while let Some((left_id, right_id)) = pending.pop() {
      if left_id == right_id {
        continue;
      }
      let left = model.value(left_id);
      let right = model.value(right_id);
      match (left.kind(), right.kind()) {
        (ValueKind::Null, ValueKind::Null) => {}
        (ValueKind::Bool(a), ValueKind::Bool(b)) if a == b => {}
        (ValueKind::Char(a), ValueKind::Char(b)) if a == b => {}
        (ValueKind::String(a), ValueKind::String(b)) if a == b => {}
        (ValueKind::Bytes(a), ValueKind::Bytes(b)) if a == b => {}
        (ValueKind::Int(a), ValueKind::Int(b))
          if left.ty() == right.ty()
            && a.is_negative() == b.is_negative()
            && a.magnitude() == b.magnitude() => {}
        (ValueKind::Float(a), ValueKind::Float(b))
          if left.ty() == right.ty() && a.to_f64().to_bits() == b.to_f64().to_bits() => {}
        (ValueKind::Enum(a), ValueKind::Enum(b))
          if left.ty() == right.ty() && a.value() == b.value() => {}
        (ValueKind::List(a), ValueKind::List(b)) | (ValueKind::Set(a), ValueKind::Set(b))
          if a.len() == b.len() =>
        {
          pending.extend(a.iter().copied().zip(b.iter().copied()));
        }
        (ValueKind::Map(a), ValueKind::Map(b)) if a.len() == b.len() => {
          for (&(ak, av), &(bk, bv)) in a.iter().zip(b) {
            pending.push((ak, bk));
            pending.push((av, bv));
          }
        }
        (ValueKind::Object(a), ValueKind::Object(b)) if a.len() == b.len() => {
          for (ea, eb) in a.iter().zip(b) {
            if ea.field() != eb.field() {
              return Ok(false);
            }
            pending.push((ea.value(), eb.value()));
          }
        }
        (ValueKind::Variant(a), ValueKind::Variant(b))
          if left.ty() == right.ty() && a.index() == b.index() && a.member() == b.member() =>
        {
          match (a.value(), b.value()) {
            (Some(va), Some(vb)) => pending.push((va, vb)),
            (None, None) => {}
            _ => return Ok(false),
          }
        }
        (ValueKind::Literal(_), ValueKind::Literal(_))
          if left.ty() == right.ty()
            && matches!(self.taken_by(right.ty()), Takes::Literal)
            && left.literal_row().is_some()
            && left.literal_row() == right.literal_row() => {}
        (_, ValueKind::Literal(lit)) if !matches!(self.taken_by(right.ty()), Takes::Literal) => {
          match self.matches_open_value(left, right_id, lit.text(), &mut pending) {
            Ok(true) => {}
            Ok(false) | Err(UnreadLiteral::Spelling) => return Ok(false),
            Err(UnreadLiteral::TooDeep) => return Err(self.too_deep(default, right_id)),
          }
        }
        _ => return Ok(false),
      }
    }
    Ok(true)
  }

  /// Whether a coerced value `filled` (scalar, empty collection, byte list, list, or input object
  /// composed of them) equals the open default literal `declared` (`text`) evaluated at `filled`'s
  /// own concrete destination type. Any omitted field defaults filled on `filled` are enqueued onto
  /// `pending` for iterative comparison by [`same_value`](Self::same_value).
  fn matches_open_value(
    &mut self,
    filled: Value<'a>,
    declared: ValueId,
    text: &'a str,
    pending: &mut Vec<(ValueId, ValueId)>,
  ) -> Result<bool, UnreadLiteral> {
    let model = self.lowered.model;
    let depth = self.max_nesting_depth;
    let Defaults {
      read: cache,
      members,
      #[cfg(test)]
      comparisons,
      #[cfg(test)]
      open_parses,
      #[cfg(test)]
      number_scan_bytes,
      ..
    } = &mut self.defaults;
    let entry = cache.entry(declared).or_insert_with(|| {
      #[cfg(test)]
      {
        *open_parses = open_parses.saturating_add(1);
      }
      let mut scans = ScanCounter::default();
      let parsed = read(text, depth, &mut scans);
      #[cfg(test)]
      {
        *number_scan_bytes = number_scan_bytes.saturating_add(scans.bytes);
      }
      parsed
    });
    let nodes = entry.as_deref().map_err(|&why: &UnreadLiteral| why)?;
    let mut stack: Vec<MatchItem<'a>> = vec![MatchItem::Value {
      value: filled,
      expect_field: false,
    }];
    let mut cursor: usize = 0;
    while let Some(item) = stack.pop() {
      match item {
        MatchItem::Object {
          def,
          left,
          mut remaining,
        } => {
          if left == 0 {
            for (field, value_id) in remaining {
              let Some(field_def) = field_default(model, field) else {
                return Ok(false);
              };
              pending.push((value_id, field_def));
            }
            continue;
          }
          let Some(node) = nodes.get(cursor) else {
            return Ok(false);
          };
          let Some(field) = node.field else {
            return Ok(false);
          };
          let Some(member) = member_of_in(
            model,
            members,
            #[cfg(test)]
            comparisons,
            def,
            field.name,
          ) else {
            return Ok(false);
          };
          let Some(value_id) = remaining.remove(&member) else {
            return Ok(false);
          };
          stack.push(MatchItem::Object {
            def,
            left: left - 1,
            remaining,
          });
          stack.push(MatchItem::Value {
            value: model.value(value_id),
            expect_field: true,
          });
        }
        MatchItem::Value {
          mut value,
          expect_field,
        } => {
          let Some(node) = nodes.get(cursor) else {
            return Ok(false);
          };
          if node.field.is_some() != expect_field {
            return Ok(false);
          }
          // GraphQL wraps a single non-list value into a one-element list where a list is expected.
          while let ValueKind::List(&[only]) = value.kind()
            && !matches!(&node.kind, NodeKind::List(_) | NodeKind::Null)
          {
            value = model.value(only);
          }
          cursor += 1;
          let taken = taken_by_model(model, value.ty());
          match (value.kind(), &node.kind, taken) {
            (ValueKind::Bytes(expected), &NodeKind::List(count), Takes::Bytes) => {
              let Some(end) = cursor.checked_add(count) else {
                return Ok(false);
              };
              let Some(slice) = nodes.get(cursor..end) else {
                return Ok(false);
              };
              if expected.len() != count
                || !slice
                  .iter()
                  .zip(expected)
                  .all(|(item, &byte): (&Node<'_>, &u8)| {
                    item.field.is_none()
                      && matches!(&item.kind, NodeKind::Int(int) if int.byte == Some(byte))
                  })
              {
                return Ok(false);
              }
              cursor = end;
            }
            (ValueKind::List(items), &NodeKind::List(count), _) => {
              if items.len() != count {
                return Ok(false);
              }
              for &item in items.iter().rev() {
                stack.push(MatchItem::Value {
                  value: model.value(item),
                  expect_field: false,
                });
              }
            }
            (ValueKind::Object(entries), &NodeKind::Object(count), Takes::Object(def)) => {
              let mut remaining: BTreeMap<MemberId, ValueId> = BTreeMap::new();
              for entry in entries {
                if remaining.insert(entry.field(), entry.value()).is_some() {
                  return Ok(false);
                }
              }
              stack.push(MatchItem::Object {
                def,
                left: count,
                remaining,
              });
            }
            (ValueKind::Null, NodeKind::Null, _) => {}
            (ValueKind::Bool(a), NodeKind::Bool(b), Takes::Bool) if a == *b => {}
            (ValueKind::Int(a), NodeKind::Int(int), Takes::Int(_) | Takes::Id) => {
              #[cfg(test)]
              {
                *number_scan_bytes = number_scan_bytes.saturating_add(int.digits.len() as u64);
              }
              if !int_matches_cached(a.is_negative(), a.magnitude(), int) {
                return Ok(false);
              }
            }
            (
              ValueKind::Float(a),
              NodeKind::Int(CachedInt { float: parsed, .. })
              | NodeKind::Float(CachedFloat { parsed, .. }),
              Takes::Float { single },
            ) => {
              let Some(parsed) = *parsed else {
                return Ok(false);
              };
              let dest = if single {
                parsed.single.map(f64::from)
              } else {
                parsed.value
              };
              if !dest.is_some_and(|expected: f64| expected.to_bits() == a.to_f64().to_bits()) {
                return Ok(false);
              }
            }
            (ValueKind::String(a), NodeKind::String(b), Takes::Text | Takes::Id)
              if a == b.as_str() => {}
            (ValueKind::Char(a), NodeKind::String(b), Takes::Text)
              if b.as_str() == a.encode_utf8(&mut [0; 4]) => {}
            (ValueKind::Bytes(a), NodeKind::String(b), Takes::Bytes) if a == b.as_bytes() => {}
            (ValueKind::Enum(a), NodeKind::Path { last, .. }, Takes::Enum(def)) => {
              let member = model.member(a.value());
              if member.owner() != def || member.name() != *last {
                return Ok(false);
              }
            }
            (ValueKind::Map(&[]), NodeKind::EmptyMap, Takes::Map)
            | (ValueKind::Set(&[]), NodeKind::EmptySet, Takes::Set) => {}
            _ => return Ok(false),
          }
        }
      }
    }
    Ok(cursor == nodes.len())
  }

  /// What the closed type `ty` of the model takes, a `NonZero` what it holds does.
  fn taken_by(&self, ty: TyId) -> Takes {
    taken_by_model(self.lowered.model, ty)
  }

  /// What the type of `row` takes under its lists, a `NonZero` what it holds does.
  fn taken_under(&self, mut row: RowId) -> Takes {
    let model = self.lowered.model;
    let rows = &self.lowered.named.closed.rows;
    loop {
      match (rows.head(row), rows.args(row).first()) {
        (Head::List, Some(arg)) => row = arg.ty,
        (Head::List, None) => return Takes::Other,
        (Head::Def(def), Some(arg)) if def == model.builtins().non_zero() => row = arg.ty,
        (Head::Def(def), _) => return takes(model, def),
      }
    }
  }

  // ---- The leaves -------------------------------------------------------------------------------

  /// Adds the pre-normalized digits of `int` as GraphQL has them: with no `_` and no zero in
  /// front, and with no sign for zero.
  fn cached_decimal(&mut self, int: &CachedInt<'_>) -> Written {
    if int.digits.is_empty() {
      return self.push("0");
    }
    if int.negative {
      self.push("-")?;
    }
    self.push(&int.digits)
  }

  /// Adds an integer of any width in decimal: `magnitude`, little-endian, below zero when
  /// `negative`.
  fn integer(&mut self, negative: bool, magnitude: &[u8]) -> Written {
    let groups = nines(magnitude);
    let Some((first, rest)) = groups.split_last() else {
      return self.push("0");
    };
    if negative {
      self.push("-")?;
    }
    self.format(format_args!("{first}"))?;
    for group in rest.iter().rev() {
      self.format(format_args!("{group:09}"))?;
    }
    Ok(())
  }

  /// Adds the shortest decimal that a reader of doubles reads as `value`.
  ///
  /// The form is that of std's `Debug`, which has a fraction or an exponent for every finite
  /// float, as GraphQL's has. std does not promise to keep it, so the tests hold each shape of it.
  fn float(&mut self, value: f64) -> Written {
    self.format(format_args!("{value:?}"))
  }

  /// Adds `bytes` in Base64, in quotes: the standard alphabet, with its padding.
  fn base64(&mut self, bytes: &[u8]) -> Written {
    self.push("\"")?;
    for octets in bytes.chunks(3) {
      let mut group = [0u8; 4];
      group[1..=octets.len()].copy_from_slice(octets);
      let bits = u32::from_be_bytes(group);
      let mut four = [b'='; 4];
      for (place, letter) in (0u32..).zip(&mut four).take(octets.len() + 1) {
        *letter = BASE64[((bits >> (18 - 6 * place)) & 0x3f) as usize];
      }
      self.push(core::str::from_utf8(&four).unwrap_or_default())?;
    }
    self.push("\"")
  }

  /// Adds what `piece` formats to.
  fn format(&mut self, piece: fmt::Arguments<'_>) -> Written {
    Formatted(self)
      .write_fmt(piece)
      .map_err(|_: fmt::Error| Full)
  }

  // ---- What is refused --------------------------------------------------------------------------

  /// `Owner.member`, or `Owner.field(argument)`, quoted as a report quotes what the program spells.
  fn member_path(&self, member: Member<'a>) -> String {
    let model = self.lowered.model;
    let owner = model.def(member.owner()).name();
    let (owner, name) = (Excerpt(owner.as_bytes()), Excerpt(member.name().as_bytes()));
    match member.parent() {
      Some(field) => {
        let field = model.member(field).name();
        format!("{owner}.{}({name})", Excerpt(field.as_bytes()))
      }
      None => format!("{owner}.{name}"),
    }
  }

  /// Reports that `default` holds the value `id`, which nests deeper than
  /// [`Lowering::with_max_nesting_depth`](super::Lowering::with_max_nesting_depth) admits.
  fn too_deep(&mut self, default: Stated<'a>, id: ValueId) -> Stop {
    let at = self.lowered.model.value(id).location();
    if let Some(mut report) = self.reports.start(DiagnosticKind::ResourceLimit, at) {
      let member = self.member_path(default.member);
      report = report
        .message(format!(
          "the default of `{member}` nests deeper than `Lowering::with_max_nesting_depth`, {}, \
           admits",
          self.max_nesting_depth
        ))
        .help("raise the bound with `Lowering::with_max_nesting_depth`, or flatten the default");
      if !holds(default.at, at) {
        report = report.label(default.at, "this default uses it");
      }
      self.reports.keep(report);
    }
    Stop::Refused
  }

  /// Reports that `default` holds the value `id`, which GraphQL cannot say.
  fn untold(&mut self, default: Stated<'a>, id: ValueId, why: Why) -> Stop {
    let at = self.lowered.model.value(id).location();
    if let Some(mut report) = self.reports.start(DiagnosticKind::UnsupportedInGraphql, at) {
      let member = self.member_path(default.member);
      report = report
        .message(format!(
          "the default of `{member}` has a value that GraphQL cannot say"
        ))
        .help(why.help());
      if !holds(default.at, at) {
        report = report.label(default.at, "this default uses it");
      }
      self.reports.keep(report);
    }
    Stop::Refused
  }

  /// Reports that what `default` is in the instantiation `within` cannot be told. It stands in a
  /// definition that may be another package's, so what led to the instantiation is labelled.
  fn untold_in(&mut self, default: Stated<'a>, within: RowId, why: Why) -> Stop {
    let report = self
      .reports
      .start(DiagnosticKind::UnsupportedInGraphql, default.at);
    if let Some(report) = report {
      let member = self.member_path(default.member);
      let rows = &self.lowered.named.closed.rows;
      let within = format!("{}", ClosedType::new(self.lowered.model, rows, within));
      let within = Excerpt(within.as_bytes());
      self.reports.keep(
        report
          .message(format!(
            "the default of `{member}` cannot be told for `{within}`"
          ))
          .label(self.at, format!("this leads to `{within}`"))
          .help(why.help()),
      );
    }
    Stop::Refused
  }

  /// Reports that `default` sets, at `at`, the field `field`, which is left out of the schema.
  fn sets_left_out(&mut self, default: Stated<'a>, field: MemberId, at: Location) -> Stop {
    if let Some(mut report) = self.reports.start(DiagnosticKind::UnsupportedInGraphql, at) {
      let member = self.member_path(default.member);
      let field = self.member_path(self.lowered.model.member(field));
      report = report
        .message(format!(
          "the default of `{member}` sets `{field}`, which is left out"
        ))
        .help("take the field out of the default, or keep it in the schema");
      if !holds(default.at, at) {
        report = report.label(default.at, "this default uses it");
      }
      self.reports.keep(report);
    }
    Stop::Refused
  }
}

/// One unit of iterative work while comparing a coerced model value against a parsed open
/// default literal.
enum MatchItem<'a> {
  /// Compare the next literal node (carrying a field name iff `expect_field`) against `value`.
  Value {
    /// The coerced model value to match.
    value: Value<'a>,
    /// Whether the next literal node must carry an object field name.
    expect_field: bool,
  },
  /// Match `left` remaining explicit field subtrees of an input object of `def`, then enqueue any
  /// leftover entries in `remaining` against their field defaults.
  Object {
    /// The input object definition being compared.
    def: DefId,
    /// Remaining explicit field subtrees in the literal.
    left: usize,
    /// Entries in the coerced model object not yet matched by an explicit literal field.
    remaining: BTreeMap<MemberId, ValueId>,
  },
}

/// Looks up the input field or enum value named `name` on `def`, indexing `def`'s members once
/// into `members` on first query.
fn member_of_in<'a>(
  model: &'a Model,
  members: &mut BTreeMap<DefId, Vec<NamedMember<'a>>>,
  #[cfg(test)] comparisons: &mut u64,
  def: DefId,
  name: &str,
) -> Option<MemberId> {
  let mut counter = NameCounter::default();
  let list = members.entry(def).or_insert_with(|| {
    let of = model.def(def);
    let range = match of.kind() {
      DefKind::InputObject => of.input_fields(),
      DefKind::Enum => of.enum_values(),
      _ => return Vec::new(),
    };
    let mut list: Vec<NamedMember<'a>> = range
      .into_iter()
      .map(|id: MemberId| NamedMember {
        name: model.member(id).name(),
        id,
      })
      .collect();
    list.sort_by(|left: &NamedMember<'a>, right: &NamedMember<'a>| {
      counter.cmp(left.name, right.name)
    });
    list.dedup_by(
      |later: &mut NamedMember<'a>, earlier: &mut NamedMember<'a>| {
        counter.cmp(later.name, earlier.name).is_eq()
      },
    );
    list
  });
  let found = list
    .binary_search_by(|entry: &NamedMember<'a>| counter.cmp(entry.name, name))
    .ok()
    .map(|index: usize| list[index].id);
  #[cfg(test)]
  {
    *comparisons = comparisons.saturating_add(counter.comparisons);
  }
  found
}

/// What the closed type `ty` of `model` takes, a `NonZero` what it holds does.
fn taken_by_model(model: &Model, mut ty: TyId) -> Takes {
  while let TyKind::Named(NamedTy { def, args }) = model.ty(ty).kind() {
    match args.first() {
      Some(&held) if def == model.builtins().non_zero() => ty = held,
      _ => return takes(model, def),
    }
  }
  Takes::Other
}

/// The invariant default value stored on `field`, or on its non-generic type definition when
/// `field` itself declares no default.
fn field_default(model: &Model, field: MemberId) -> Option<ValueId> {
  let member = model.member(field);
  if let Some(default) = member.default() {
    return Some(default);
  }
  let written = member.ty()?;
  let TyKind::Named(NamedTy { def, args }) = model.ty(model.type_expr(written).ty()).kind() else {
    return None;
  };
  if args.is_empty() {
    model.def(def).default()
  } else {
    None
  }
}

/// Where a literal under a type parameter stands.
#[derive(Clone, Copy)]
struct Place<'a> {
  /// The type that is expected there.
  ty: RowId,
  /// The default that it is.
  default: Stated<'a>,
}

/// Whether `inner` lies within `outer`. A value that a constant gives does not lie in the default
/// that names it.
fn holds(outer: Location, inner: Location) -> bool {
  outer.source() == inner.source()
    && match (outer.span(), inner.span()) {
      (Some(outer), Some(inner)) => outer.start() <= inner.start() && inner.end() <= outer.end(),
      _ => false,
    }
}

/// Whether the signed magnitude (`negative`, little-endian `magnitude`) equals the pre-normalized
/// decimal integer `int`.
fn int_matches_cached(negative: bool, magnitude: &[u8], int: &CachedInt<'_>) -> bool {
  let groups = nines(magnitude);
  let Some((first, rest)) = groups.split_last() else {
    return int.digits.is_empty();
  };
  if int.digits.is_empty() || int.negative != negative {
    return false;
  }
  let mut expected = format!("{first}");
  for group in rest.iter().rev() {
    let _ = write!(expected, "{group:09}");
  }
  expected == int.digits
}

/// The digits of `magnitude`, little-endian, nine in each group, the last nine first; none for
/// zero. It divides again and again, which for the widest integer there is, of 65536 bits, is two
/// million small steps.
fn nines(magnitude: &[u8]) -> Vec<u32> {
  const GROUP: u64 = 1_000_000_000;
  let mut limbs: Vec<u32> = magnitude
    .chunks(4)
    .map(|octets: &[u8]| {
      let mut limb = [0u8; 4];
      limb[..octets.len()].copy_from_slice(octets);
      u32::from_le_bytes(limb)
    })
    .collect();
  let mut groups: Vec<u32> = Vec::new();
  while limbs.last() == Some(&0) {
    limbs.pop();
  }
  while !limbs.is_empty() {
    let mut left: u64 = 0;
    for limb in limbs.iter_mut().rev() {
      let value = (left << 32) | u64::from(*limb);
      // What is left is below the divisor, so the quotient has 32 bits at most.
      *limb = (value / GROUP) as u32;
      left = value % GROUP;
    }
    groups.push(left as u32);
    while limbs.last() == Some(&0) {
      limbs.pop();
    }
  }
  groups
}

/// Exercises `Writer::settle_default` with an unreported `Stop::Untold` so tests can verify it
/// fails closed for both closed and open defaults.
#[cfg(test)]
pub(super) fn settle_untold_for_test(
  lowered: &super::Lowered<'_>,
  member: MemberId,
  within: RowId,
  closed: bool,
  ceiling: usize,
) -> Result<String, crate::graphqlx::diagnostic::Diagnostics> {
  let model = lowered.model;
  let member = model.member(member);
  let value = member.default().expect("member has a default");
  let mut writer = Writer::new(
    lowered,
    super::MAX_TEXT_BYTES,
    morandi_lexer::limits::MAX_NESTING_DEPTH,
    ceiling,
  );
  let _ = writer.push("a: Int");
  let saved = Checkpoint {
    text: writer.text.len(),
    marks: writer.marks.len(),
    open_depth: writer.open_depth,
    max_depth: writer.max_depth,
    default_base_depth: writer.default_base_depth,
  };
  let _ = writer.push(" = ");
  let default = Stated {
    member,
    at: model.value(value).location(),
  };
  writer.mark(default.at);
  let _ = writer.settle_default(
    default,
    value,
    (!closed).then_some(within),
    saved,
    Err(Stop::Untold(Why::Form)),
  );
  assert_eq!(writer.text, "a: Int");
  assert_eq!(writer.marks.len(), saved.marks);
  writer.reports.finish()?;
  Ok(writer.text)
}
