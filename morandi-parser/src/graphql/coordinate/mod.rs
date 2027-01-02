//! GraphQL September 2025 §2.14 schema coordinates.
//!
//! A schema coordinate uniquely identifies a schema element — a named type, a field, an input
//! field, an enum value, a field argument, a directive, or a directive argument — using a compact,
//! self-contained grammar with no whitespace, comments, commas, or other ignored tokens:
//!
//! ```text
//! SchemaCoordinate ::
//!   TypeCoordinate              -- Name
//!   MemberCoordinate            -- Name . Name
//!   ArgumentCoordinate          -- Name . Name ( Name : )
//!   DirectiveCoordinate         -- @ Name
//!   DirectiveArgumentCoordinate -- @ Name ( Name : )
//! ```
//!
//! [`parse_schema_coordinate`] (and [`SchemaCoordinate::parse`]) reads any source implementing
//! `AsRef<[u8]>` with zero heap allocation, borrowing every name straight from the input text.
//! Formatting a parsed [`SchemaCoordinate`] with [`Display`](core::fmt::Display) reproduces its
//! exact canonical spelling.

use core::fmt;

use derive_more::IsVariant;
use morandi_lexer::SyntaxErrorKind;
use tokora::{
  SimpleSpan,
  diagnostic::{Code, Diagnose, Label, Location, PathSegment, Severity},
  span::{AsSpan, IntoSpan},
};

/// A GraphQL `Name` token borrowed from a schema coordinate, carrying its byte span.
///
/// Every `CoordinateName` produced by [`parse_schema_coordinate`] satisfies GraphQL's `Name`
/// grammar (`/[_A-Za-z][_0-9A-Za-z]*/`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CoordinateName<'a> {
  span: SimpleSpan,
  name: &'a str,
}

impl<'a> CoordinateName<'a> {
  #[inline]
  const fn new(span: SimpleSpan, name: &'a str) -> Self {
    Self { span, name }
  }

  /// Returns the byte span of this name within the coordinate source text.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    self.span
  }

  /// Returns the borrowed name string.
  #[inline]
  pub const fn as_str(&self) -> &'a str {
    self.name
  }

  /// Returns the borrowed name bytes.
  #[inline]
  pub const fn as_bytes(&self) -> &'a [u8] {
    self.name.as_bytes()
  }
}

impl AsRef<str> for CoordinateName<'_> {
  #[inline]
  fn as_ref(&self) -> &str {
    self.name
  }
}

impl AsRef<[u8]> for CoordinateName<'_> {
  #[inline]
  fn as_ref(&self) -> &[u8] {
    self.name.as_bytes()
  }
}

impl AsSpan<SimpleSpan> for CoordinateName<'_> {
  #[inline]
  fn as_span(&self) -> &SimpleSpan {
    &self.span
  }
}

impl IntoSpan<SimpleSpan> for CoordinateName<'_> {
  #[inline]
  fn into_span(self) -> SimpleSpan {
    self.span
  }
}

impl fmt::Display for CoordinateName<'_> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.name)
  }
}

/// A named-type schema coordinate: `Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeCoordinate<'a> {
  span: SimpleSpan,
  name: CoordinateName<'a>,
}

impl<'a> TypeCoordinate<'a> {
  /// Returns the byte span covering the entire coordinate.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    self.span
  }

  /// Returns the named type.
  #[inline]
  pub const fn name(&self) -> CoordinateName<'a> {
    self.name
  }
}

impl AsSpan<SimpleSpan> for TypeCoordinate<'_> {
  #[inline]
  fn as_span(&self) -> &SimpleSpan {
    &self.span
  }
}

impl IntoSpan<SimpleSpan> for TypeCoordinate<'_> {
  #[inline]
  fn into_span(self) -> SimpleSpan {
    self.span
  }
}

impl fmt::Display for TypeCoordinate<'_> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.name.as_str())
  }
}

/// A type-member schema coordinate: `Type.member`.
///
/// Depending on the kind of `Type` in a schema, `member` names a field (on an object or
/// interface), an input field (on an input object), or an enum value (on an enum).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MemberCoordinate<'a> {
  span: SimpleSpan,
  type_name: CoordinateName<'a>,
  member_name: CoordinateName<'a>,
}

impl<'a> MemberCoordinate<'a> {
  /// Returns the byte span covering the entire coordinate.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    self.span
  }

  /// Returns the containing type name.
  #[inline]
  pub const fn type_name(&self) -> CoordinateName<'a> {
    self.type_name
  }

  /// Returns the member name (field, input field, or enum value).
  #[inline]
  pub const fn member_name(&self) -> CoordinateName<'a> {
    self.member_name
  }
}

impl AsSpan<SimpleSpan> for MemberCoordinate<'_> {
  #[inline]
  fn as_span(&self) -> &SimpleSpan {
    &self.span
  }
}

impl IntoSpan<SimpleSpan> for MemberCoordinate<'_> {
  #[inline]
  fn into_span(self) -> SimpleSpan {
    self.span
  }
}

impl fmt::Display for MemberCoordinate<'_> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "{}.{}", self.type_name, self.member_name)
  }
}

/// A field-argument schema coordinate: `Type.field(arg:)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArgumentCoordinate<'a> {
  span: SimpleSpan,
  type_name: CoordinateName<'a>,
  field_name: CoordinateName<'a>,
  argument_name: CoordinateName<'a>,
}

impl<'a> ArgumentCoordinate<'a> {
  /// Returns the byte span covering the entire coordinate.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    self.span
  }

  /// Returns the containing object or interface type name.
  #[inline]
  pub const fn type_name(&self) -> CoordinateName<'a> {
    self.type_name
  }

  /// Returns the containing field name.
  #[inline]
  pub const fn field_name(&self) -> CoordinateName<'a> {
    self.field_name
  }

  /// Returns the field argument name.
  #[inline]
  pub const fn argument_name(&self) -> CoordinateName<'a> {
    self.argument_name
  }
}

impl AsSpan<SimpleSpan> for ArgumentCoordinate<'_> {
  #[inline]
  fn as_span(&self) -> &SimpleSpan {
    &self.span
  }
}

impl IntoSpan<SimpleSpan> for ArgumentCoordinate<'_> {
  #[inline]
  fn into_span(self) -> SimpleSpan {
    self.span
  }
}

impl fmt::Display for ArgumentCoordinate<'_> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      f,
      "{}.{}({}:)",
      self.type_name, self.field_name, self.argument_name
    )
  }
}

/// A directive schema coordinate: `@directive`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DirectiveCoordinate<'a> {
  span: SimpleSpan,
  name: CoordinateName<'a>,
}

impl<'a> DirectiveCoordinate<'a> {
  /// Returns the byte span covering the entire coordinate, including `@`.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    self.span
  }

  /// Returns the directive name, without `@`.
  #[inline]
  pub const fn name(&self) -> CoordinateName<'a> {
    self.name
  }
}

impl AsSpan<SimpleSpan> for DirectiveCoordinate<'_> {
  #[inline]
  fn as_span(&self) -> &SimpleSpan {
    &self.span
  }
}

impl IntoSpan<SimpleSpan> for DirectiveCoordinate<'_> {
  #[inline]
  fn into_span(self) -> SimpleSpan {
    self.span
  }
}

impl fmt::Display for DirectiveCoordinate<'_> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "@{}", self.name)
  }
}

/// A directive-argument schema coordinate: `@directive(arg:)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DirectiveArgumentCoordinate<'a> {
  span: SimpleSpan,
  directive_name: CoordinateName<'a>,
  argument_name: CoordinateName<'a>,
}

impl<'a> DirectiveArgumentCoordinate<'a> {
  /// Returns the byte span covering the entire coordinate, including `@`.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    self.span
  }

  /// Returns the containing directive name, without `@`.
  #[inline]
  pub const fn directive_name(&self) -> CoordinateName<'a> {
    self.directive_name
  }

  /// Returns the directive argument name.
  #[inline]
  pub const fn argument_name(&self) -> CoordinateName<'a> {
    self.argument_name
  }
}

impl AsSpan<SimpleSpan> for DirectiveArgumentCoordinate<'_> {
  #[inline]
  fn as_span(&self) -> &SimpleSpan {
    &self.span
  }
}

impl IntoSpan<SimpleSpan> for DirectiveArgumentCoordinate<'_> {
  #[inline]
  fn into_span(self) -> SimpleSpan {
    self.span
  }
}

impl fmt::Display for DirectiveArgumentCoordinate<'_> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "@{}({}:)", self.directive_name, self.argument_name)
  }
}

/// A parsed GraphQL §2.14 schema coordinate, borrowed from its source text without allocation.
///
/// Five syntactic forms cover all seven kinds of GraphQL schema elements:
///
/// - [`Type`](Self::Type): `Type`
/// - [`Member`](Self::Member): `Type.member`
/// - [`Argument`](Self::Argument): `Type.field(arg:)`
/// - [`Directive`](Self::Directive): `@directive`
/// - [`DirectiveArgument`](Self::DirectiveArgument): `@directive(arg:)`
///
/// [`Display`](fmt::Display) writes any parsed coordinate back in its exact canonical form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, IsVariant)]
#[non_exhaustive]
pub enum SchemaCoordinate<'a> {
  /// A named type coordinate: `Type`.
  Type(TypeCoordinate<'a>),
  /// A type member coordinate: `Type.member`.
  Member(MemberCoordinate<'a>),
  /// A field argument coordinate: `Type.field(arg:)`.
  Argument(ArgumentCoordinate<'a>),
  /// A directive coordinate: `@directive`.
  Directive(DirectiveCoordinate<'a>),
  /// A directive argument coordinate: `@directive(arg:)`.
  DirectiveArgument(DirectiveArgumentCoordinate<'a>),
}

impl<'a> SchemaCoordinate<'a> {
  /// Parses a schema coordinate from `source` without allocating.
  ///
  /// Equivalent to [`parse_schema_coordinate`].
  #[inline]
  pub fn parse<S>(source: &'a S) -> Result<Self, SchemaCoordinateError>
  where
    S: AsRef<[u8]> + ?Sized,
  {
    parse_schema_coordinate(source)
  }

  /// Returns the byte span covering the entire coordinate.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    match self {
      Self::Type(c) => c.span(),
      Self::Member(c) => c.span(),
      Self::Argument(c) => c.span(),
      Self::Directive(c) => c.span(),
      Self::DirectiveArgument(c) => c.span(),
    }
  }

  /// Returns the named type coordinate if this is [`Self::Type`].
  #[inline]
  pub const fn as_type(&self) -> Option<TypeCoordinate<'a>> {
    match self {
      Self::Type(c) => Some(*c),
      _ => None,
    }
  }

  /// Returns the member coordinate if this is [`Self::Member`].
  #[inline]
  pub const fn as_member(&self) -> Option<MemberCoordinate<'a>> {
    match self {
      Self::Member(c) => Some(*c),
      _ => None,
    }
  }

  /// Returns the field-argument coordinate if this is [`Self::Argument`].
  #[inline]
  pub const fn as_argument(&self) -> Option<ArgumentCoordinate<'a>> {
    match self {
      Self::Argument(c) => Some(*c),
      _ => None,
    }
  }

  /// Returns the directive coordinate if this is [`Self::Directive`].
  #[inline]
  pub const fn as_directive(&self) -> Option<DirectiveCoordinate<'a>> {
    match self {
      Self::Directive(c) => Some(*c),
      _ => None,
    }
  }

  /// Returns the directive-argument coordinate if this is [`Self::DirectiveArgument`].
  #[inline]
  pub const fn as_directive_argument(&self) -> Option<DirectiveArgumentCoordinate<'a>> {
    match self {
      Self::DirectiveArgument(c) => Some(*c),
      _ => None,
    }
  }

  /// Returns the type name for type, member, and field-argument coordinates.
  #[inline]
  pub const fn type_name(&self) -> Option<CoordinateName<'a>> {
    match self {
      Self::Type(c) => Some(c.name()),
      Self::Member(c) => Some(c.type_name()),
      Self::Argument(c) => Some(c.type_name()),
      Self::Directive(_) | Self::DirectiveArgument(_) => None,
    }
  }

  /// Returns the directive name (without `@`) for directive and directive-argument coordinates.
  #[inline]
  pub const fn directive_name(&self) -> Option<CoordinateName<'a>> {
    match self {
      Self::Directive(c) => Some(c.name()),
      Self::DirectiveArgument(c) => Some(c.directive_name()),
      Self::Type(_) | Self::Member(_) | Self::Argument(_) => None,
    }
  }

  /// Returns the argument name for field-argument and directive-argument coordinates.
  #[inline]
  pub const fn argument_name(&self) -> Option<CoordinateName<'a>> {
    match self {
      Self::Argument(c) => Some(c.argument_name()),
      Self::DirectiveArgument(c) => Some(c.argument_name()),
      Self::Type(_) | Self::Member(_) | Self::Directive(_) => None,
    }
  }
}

impl AsSpan<SimpleSpan> for SchemaCoordinate<'_> {
  #[inline]
  fn as_span(&self) -> &SimpleSpan {
    match self {
      Self::Type(c) => c.as_span(),
      Self::Member(c) => c.as_span(),
      Self::Argument(c) => c.as_span(),
      Self::Directive(c) => c.as_span(),
      Self::DirectiveArgument(c) => c.as_span(),
    }
  }
}

impl IntoSpan<SimpleSpan> for SchemaCoordinate<'_> {
  #[inline]
  fn into_span(self) -> SimpleSpan {
    self.span()
  }
}

impl fmt::Display for SchemaCoordinate<'_> {
  #[inline]
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Type(c) => fmt::Display::fmt(c, f),
      Self::Member(c) => fmt::Display::fmt(c, f),
      Self::Argument(c) => fmt::Display::fmt(c, f),
      Self::Directive(c) => fmt::Display::fmt(c, f),
      Self::DirectiveArgument(c) => fmt::Display::fmt(c, f),
    }
  }
}

impl<'a> TryFrom<&'a str> for SchemaCoordinate<'a> {
  type Error = SchemaCoordinateError;

  #[inline]
  fn try_from(value: &'a str) -> Result<Self, Self::Error> {
    parse_schema_coordinate(value)
  }
}

impl<'a> TryFrom<&'a [u8]> for SchemaCoordinate<'a> {
  type Error = SchemaCoordinateError;

  #[inline]
  fn try_from(value: &'a [u8]) -> Result<Self, Self::Error> {
    parse_schema_coordinate(value)
  }
}

/// Which ignored GraphQL lexical token appeared inside a schema coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum IgnoredKind {
  Whitespace,
  LineTerminator,
  Comma,
  Comment,
  UnicodeBom,
}

/// What the schema coordinate grammar expected at the failure point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Expected {
  TypeOrDirective,
  Name,
  DotOrEnd,
  LParenOrEnd,
  Colon,
  RParen,
}

/// Why parsing a schema coordinate failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum ErrorReason {
  InvalidUtf8,
  UnknownCharacter,
  Ignored(IgnoredKind),
  UnexpectedToken(Expected),
  TrailingToken,
  UnexpectedEndOfInput(Expected),
  UnclosedParen,
}

/// A syntax error raised while parsing a GraphQL §2.14 schema coordinate.
///
/// Carries the exact byte span of the refusal and maps onto the parser's [`SyntaxErrorKind`]
/// vocabulary (`morandi::syntax::*`) through [`Diagnose`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SchemaCoordinateError {
  span: SimpleSpan,
  reason: ErrorReason,
}

impl SchemaCoordinateError {
  #[inline]
  const fn new(span: SimpleSpan, reason: ErrorReason) -> Self {
    Self { span, reason }
  }

  /// Returns the byte span of the offending token, character, or position.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    self.span
  }

  /// Returns the [`SyntaxErrorKind`] that classifies this refusal.
  #[inline]
  pub const fn kind(&self) -> SyntaxErrorKind {
    match self.reason {
      ErrorReason::InvalidUtf8 => SyntaxErrorKind::InvalidUtf8,
      ErrorReason::UnknownCharacter => SyntaxErrorKind::UnknownCharacter,
      ErrorReason::Ignored(_) | ErrorReason::UnexpectedToken(_) | ErrorReason::TrailingToken => {
        SyntaxErrorKind::UnexpectedToken
      }
      ErrorReason::UnexpectedEndOfInput(_) => SyntaxErrorKind::UnexpectedEndOfInput,
      ErrorReason::UnclosedParen => SyntaxErrorKind::UnclosedDelimiter,
    }
  }
}

impl AsSpan<SimpleSpan> for SchemaCoordinateError {
  #[inline]
  fn as_span(&self) -> &SimpleSpan {
    &self.span
  }
}

impl IntoSpan<SimpleSpan> for SchemaCoordinateError {
  #[inline]
  fn into_span(self) -> SimpleSpan {
    self.span
  }
}

impl fmt::Display for SchemaCoordinateError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self.reason {
      ErrorReason::InvalidUtf8 => f.write_str("invalid UTF-8"),
      ErrorReason::UnknownCharacter => f.write_str("unknown character"),
      ErrorReason::Ignored(IgnoredKind::Whitespace) => {
        f.write_str("unexpected whitespace in schema coordinate")
      }
      ErrorReason::Ignored(IgnoredKind::LineTerminator) => {
        f.write_str("unexpected line terminator in schema coordinate")
      }
      ErrorReason::Ignored(IgnoredKind::Comma) => {
        f.write_str("unexpected comma in schema coordinate")
      }
      ErrorReason::Ignored(IgnoredKind::Comment) => {
        f.write_str("unexpected comment in schema coordinate")
      }
      ErrorReason::Ignored(IgnoredKind::UnicodeBom) => {
        f.write_str("unexpected Unicode BOM in schema coordinate")
      }
      ErrorReason::UnexpectedToken(expected) => {
        write!(f, "unexpected token, expected {}", expected.description())
      }
      ErrorReason::TrailingToken => f.write_str("unexpected trailing token in schema coordinate"),
      ErrorReason::UnexpectedEndOfInput(expected) => {
        write!(
          f,
          "unexpected end of input, expected {}",
          expected.description()
        )
      }
      ErrorReason::UnclosedParen => f.write_str("unclosed `(`"),
    }
  }
}

impl core::error::Error for SchemaCoordinateError {}

impl Diagnose for SchemaCoordinateError {
  #[inline]
  fn code(&self) -> Code {
    self.kind().code()
  }

  #[inline]
  fn severity(&self) -> Severity {
    self.kind().severity()
  }

  #[inline]
  fn primary(&self) -> Location {
    Location::new(0, self.span)
  }

  #[inline]
  fn primary_label(&self) -> Option<&str> {
    Some(self.kind().message())
  }

  #[inline]
  fn labels(&self) -> usize {
    0
  }

  #[inline]
  fn label(&self, _index: usize) -> Option<Label<'_>> {
    None
  }

  #[inline]
  fn path_segments(&self) -> usize {
    0
  }

  #[inline]
  fn path_segment(&self, _index: usize) -> Option<PathSegment<'_>> {
    None
  }

  #[inline]
  fn help(&self) -> Option<&str> {
    self.kind().help()
  }
}

impl Expected {
  #[inline]
  const fn description(self) -> &'static str {
    match self {
      Self::TypeOrDirective => "a type name or `@`",
      Self::Name => "a name",
      Self::DotOrEnd => "`.` or end of schema coordinate",
      Self::LParenOrEnd => "`(` or end of schema coordinate",
      Self::Colon => "`:`",
      Self::RParen => "`)`",
    }
  }
}

/// Parses a GraphQL §2.14 schema coordinate from `source` without allocating.
///
/// Accepts any source implementing `AsRef<[u8]>` (`&str`, `&[u8]`, `&String`, `Bytes`, `BStr`,
/// `HipStr`, and friends). The entire input must be well-formed UTF-8 (`SourceCharacter` sequence),
/// contain no whitespace, comments, commas, BOM, or other ignored lexical tokens, and have no
/// trailing input after the coordinate.
///
/// ```
/// use morandi_parser::graphql::parse_schema_coordinate;
///
/// let coord = parse_schema_coordinate("Query.searchBusiness(criteria:)").unwrap();
/// assert_eq!(coord.to_string(), "Query.searchBusiness(criteria:)");
/// assert_eq!(coord.type_name().unwrap().as_str(), "Query");
/// assert_eq!(coord.argument_name().unwrap().as_str(), "criteria");
/// ```
pub fn parse_schema_coordinate<S>(source: &S) -> Result<SchemaCoordinate<'_>, SchemaCoordinateError>
where
  S: AsRef<[u8]> + ?Sized,
{
  let bytes = source.as_ref();
  let text = match core::str::from_utf8(bytes) {
    Ok(text) => text,
    Err(err) => {
      let start = err.valid_up_to();
      let end = match err.error_len() {
        Some(len) => start + len,
        None => bytes.len(),
      };
      return Err(SchemaCoordinateError::new(
        SimpleSpan::new(start, end),
        ErrorReason::InvalidUtf8,
      ));
    }
  };

  let mut scanner = Scanner::new(text);
  let whole = SimpleSpan::new(0, bytes.len());

  let Some(first) = scanner.peek() else {
    return Err(SchemaCoordinateError::new(
      SimpleSpan::new(0, 0),
      ErrorReason::UnexpectedEndOfInput(Expected::TypeOrDirective),
    ));
  };

  if first == b'@' {
    scanner.pos += 1;
    let name = scanner.read_name()?;
    let Some(next) = scanner.peek() else {
      return Ok(SchemaCoordinate::Directive(DirectiveCoordinate {
        span: whole,
        name,
      }));
    };
    if next != b'(' {
      return Err(scanner.refuse_current(ErrorReason::UnexpectedToken(Expected::LParenOrEnd)));
    }
    let argument = scanner.read_argument_clause()?;
    scanner.expect_eof()?;
    return Ok(SchemaCoordinate::DirectiveArgument(
      DirectiveArgumentCoordinate {
        span: whole,
        directive_name: name,
        argument_name: argument,
      },
    ));
  }

  if !is_name_start(first) {
    return Err(scanner.refuse_current(ErrorReason::UnexpectedToken(Expected::TypeOrDirective)));
  }

  let type_name = scanner.read_name()?;
  let Some(after_type) = scanner.peek() else {
    return Ok(SchemaCoordinate::Type(TypeCoordinate {
      span: whole,
      name: type_name,
    }));
  };

  if after_type != b'.' {
    return Err(scanner.refuse_current(ErrorReason::UnexpectedToken(Expected::DotOrEnd)));
  }
  scanner.pos += 1;

  let member_name = scanner.read_name()?;
  let Some(after_member) = scanner.peek() else {
    return Ok(SchemaCoordinate::Member(MemberCoordinate {
      span: whole,
      type_name,
      member_name,
    }));
  };

  if after_member != b'(' {
    return Err(scanner.refuse_current(ErrorReason::UnexpectedToken(Expected::LParenOrEnd)));
  }

  let argument_name = scanner.read_argument_clause()?;
  scanner.expect_eof()?;
  Ok(SchemaCoordinate::Argument(ArgumentCoordinate {
    span: whole,
    type_name,
    field_name: member_name,
    argument_name,
  }))
}

#[inline]
const fn is_name_start(byte: u8) -> bool {
  byte.is_ascii_alphabetic() || byte == b'_'
}

#[inline]
const fn is_name_continue(byte: u8) -> bool {
  byte.is_ascii_alphanumeric() || byte == b'_'
}

#[inline]
const fn is_coordinate_punctuator(byte: u8) -> bool {
  matches!(byte, b'(' | b')' | b'.' | b':' | b'@')
}

struct Scanner<'a> {
  text: &'a str,
  bytes: &'a [u8],
  pos: usize,
}

impl<'a> Scanner<'a> {
  #[inline]
  const fn new(text: &'a str) -> Self {
    Self {
      text,
      bytes: text.as_bytes(),
      pos: 0,
    }
  }

  #[inline]
  fn peek(&self) -> Option<u8> {
    self.bytes.get(self.pos).copied()
  }

  /// Reads one GraphQL `Name` (`/[_A-Za-z][_0-9A-Za-z]*/`) at the current position.
  fn read_name(&mut self) -> Result<CoordinateName<'a>, SchemaCoordinateError> {
    let Some(first) = self.peek() else {
      return Err(SchemaCoordinateError::new(
        SimpleSpan::new(self.pos, self.pos),
        ErrorReason::UnexpectedEndOfInput(Expected::Name),
      ));
    };
    if !is_name_start(first) {
      return Err(self.refuse_current(ErrorReason::UnexpectedToken(Expected::Name)));
    }
    let start = self.pos;
    self.pos += 1;
    while let Some(byte) = self.peek() {
      if is_name_continue(byte) {
        self.pos += 1;
      } else {
        break;
      }
    }
    let span = SimpleSpan::new(start, self.pos);
    Ok(CoordinateName::new(span, &self.text[start..self.pos]))
  }

  /// Reads `( Name : )` starting at the opening `(`.
  fn read_argument_clause(&mut self) -> Result<CoordinateName<'a>, SchemaCoordinateError> {
    let open_span = SimpleSpan::new(self.pos, self.pos + 1);
    self.pos += 1;
    let argument = self.read_name()?;

    match self.peek() {
      Some(b':') => self.pos += 1,
      Some(_) => return Err(self.refuse_current(ErrorReason::UnexpectedToken(Expected::Colon))),
      None => {
        return Err(SchemaCoordinateError::new(
          SimpleSpan::new(self.pos, self.pos),
          ErrorReason::UnexpectedEndOfInput(Expected::Colon),
        ));
      }
    }

    match self.peek() {
      Some(b')') => {
        self.pos += 1;
        Ok(argument)
      }
      Some(_) => Err(self.refuse_current(ErrorReason::UnexpectedToken(Expected::RParen))),
      None => Err(SchemaCoordinateError::new(
        open_span,
        ErrorReason::UnclosedParen,
      )),
    }
  }

  /// Ensures nothing remains after a complete coordinate.
  fn expect_eof(&self) -> Result<(), SchemaCoordinateError> {
    if self.pos < self.bytes.len() {
      Err(self.refuse_current(ErrorReason::TrailingToken))
    } else {
      Ok(())
    }
  }

  /// Classifies the offending token or character at `self.pos`.
  ///
  /// Ignored tokens (whitespace, line terminators, commas, comments, Unicode BOM) are diagnosed as
  /// ignored-token refusals, valid coordinate tokens out of position receive `fallback`, and any
  /// character outside the coordinate lexical grammar is reported as an unknown character.
  #[cold]
  fn refuse_current(&self, fallback: ErrorReason) -> SchemaCoordinateError {
    let start = self.pos;
    let rest = &self.bytes[start..];
    match rest[0] {
      b' ' | b'\t' => SchemaCoordinateError::new(
        SimpleSpan::new(start, start + 1),
        ErrorReason::Ignored(IgnoredKind::Whitespace),
      ),
      b'\n' => SchemaCoordinateError::new(
        SimpleSpan::new(start, start + 1),
        ErrorReason::Ignored(IgnoredKind::LineTerminator),
      ),
      b'\r' => {
        let len = if rest.get(1) == Some(&b'\n') { 2 } else { 1 };
        SchemaCoordinateError::new(
          SimpleSpan::new(start, start + len),
          ErrorReason::Ignored(IgnoredKind::LineTerminator),
        )
      }
      b',' => SchemaCoordinateError::new(
        SimpleSpan::new(start, start + 1),
        ErrorReason::Ignored(IgnoredKind::Comma),
      ),
      b'#' => {
        let mut end = start + 1;
        while let Some(&byte) = self.bytes.get(end) {
          if byte == b'\n' || byte == b'\r' {
            break;
          }
          end += 1;
        }
        SchemaCoordinateError::new(
          SimpleSpan::new(start, end),
          ErrorReason::Ignored(IgnoredKind::Comment),
        )
      }
      0xEF if rest.starts_with(&[0xEF, 0xBB, 0xBF]) => SchemaCoordinateError::new(
        SimpleSpan::new(start, start + 3),
        ErrorReason::Ignored(IgnoredKind::UnicodeBom),
      ),
      byte if is_coordinate_punctuator(byte) => {
        SchemaCoordinateError::new(SimpleSpan::new(start, start + 1), fallback)
      }
      byte if is_name_start(byte) => {
        let mut end = start + 1;
        while let Some(&next) = self.bytes.get(end) {
          if is_name_continue(next) {
            end += 1;
          } else {
            break;
          }
        }
        SchemaCoordinateError::new(SimpleSpan::new(start, end), fallback)
      }
      _ => {
        let len = self.text[start..].chars().next().map_or(1, char::len_utf8);
        SchemaCoordinateError::new(
          SimpleSpan::new(start, start + len),
          ErrorReason::UnknownCharacter,
        )
      }
    }
  }
}

#[cfg(test)]
mod tests;
