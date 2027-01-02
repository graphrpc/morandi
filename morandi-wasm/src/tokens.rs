//! Packed UTF-16 syntax token classification for GraphQLx lexer streams and lossless CSTs.

use morandi_lexer::{
  Tokens,
  graphqlx::{
    ContextualKeyword,
    keyword::contextual_keyword,
    lossless::{LosslessLexer, LosslessToken},
  },
};
use morandi_parser::graphqlx::{
  kinds::SyntaxKind,
  lossless::{Parse, SyntaxNode, SyntaxToken},
};
use rowan::{NodeOrToken, WalkEvent};
use tokora::lexer::Lexed;

use crate::utf16::Utf16Index;

/// Number of `u32` elements stored per token in a packed token array:
/// `[start_utf16, end_utf16, kind_and_flags]`.
pub const TOKEN_STRIDE: usize = 3;

/// Flag bit set in `kind_and_flags` when the token is trivia (whitespace, comma trivia, BOM, or
/// comment).
pub const FLAG_TRIVIA: u32 = 1 << 8;

/// Flag bit set in `kind_and_flags` when the token sits inside a parser recovery hole (`Error`)
/// or represents an unlexed error gap.
pub const FLAG_IN_ERROR: u32 = 1 << 9;

/// Syntax-highlighting category encoded in the low 8 bits of each packed token's `kind_and_flags`
/// word.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum TokenKind {
  /// Spaces, tabs, line breaks, trivia commas, and byte-order marks.
  Whitespace = 0,
  /// `# ...` line comments.
  Comment = 1,
  /// Contextual keywords in keyword positions (`query`, `type`, `interface`, `use`, `const`, ...).
  Keyword = 2,
  /// Named types, generic type parameters, and type paths.
  TypeName = 3,
  /// Field names in selection sets and field definitions.
  FieldName = 4,
  /// Argument names, input field definitions, and object field names.
  ArgumentName = 5,
  /// Variable markers (`$`) and variable names.
  Variable = 6,
  /// Directive markers (`@`) and directive names or paths.
  Directive = 7,
  /// Enum values, enum value definitions, and directive location names.
  EnumValue = 8,
  /// Boolean literals (`true`, `false`).
  Boolean = 9,
  /// The `null` literal.
  Null = 10,
  /// Integer and floating-point literals across all supported radices and suffixes.
  Number = 11,
  /// String literals (`"..."`, `"""..."""`, `b"..."`, `i"..."`).
  String = 12,
  /// Description strings decorating definitions, fields, arguments, variables, or modules.
  DocString = 13,
  /// Character literals (`'a'`).
  Char = 14,
  /// Operators and sigils (`!`, `=`, `|`, `&`, `+`, `-`, `*`, `/`, `%`, `<<`, `>>`, `=>`, `...`,
  /// `::`, `~`, `..`, `^`).
  Operator = 15,
  /// Structural punctuation (`:` and block-level `,` separators).
  Punctuation = 16,
  /// Paired delimiters (`(`, `)`, `[`, `]`, `{`, `}`, `<`, `>`).
  Delimiter = 17,
  /// Plain identifiers such as aliases, operation names, fragment names, and module names.
  Identifier = 18,
  /// Invalid lexemes, unrecognized characters, or unparsed gap tiles.
  Invalid = 19,
}

impl TokenKind {
  /// All token kinds in discriminant order.
  pub const ALL: &'static [Self] = &[
    Self::Whitespace,
    Self::Comment,
    Self::Keyword,
    Self::TypeName,
    Self::FieldName,
    Self::ArgumentName,
    Self::Variable,
    Self::Directive,
    Self::EnumValue,
    Self::Boolean,
    Self::Null,
    Self::Number,
    Self::String,
    Self::DocString,
    Self::Char,
    Self::Operator,
    Self::Punctuation,
    Self::Delimiter,
    Self::Identifier,
    Self::Invalid,
  ];

  /// Returns the canonical lowercase name for CSS classes and theme tables.
  #[inline]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Whitespace => "whitespace",
      Self::Comment => "comment",
      Self::Keyword => "keyword",
      Self::TypeName => "type-name",
      Self::FieldName => "field-name",
      Self::ArgumentName => "argument-name",
      Self::Variable => "variable",
      Self::Directive => "directive",
      Self::EnumValue => "enum-value",
      Self::Boolean => "boolean",
      Self::Null => "null",
      Self::Number => "number",
      Self::String => "string",
      Self::DocString => "doc-string",
      Self::Char => "char",
      Self::Operator => "operator",
      Self::Punctuation => "punctuation",
      Self::Delimiter => "delimiter",
      Self::Identifier => "identifier",
      Self::Invalid => "invalid",
    }
  }

  /// Decodes a raw discriminant byte into its [`TokenKind`].
  #[inline]
  pub const fn from_u8(raw: u8) -> Option<Self> {
    match raw {
      0 => Some(Self::Whitespace),
      1 => Some(Self::Comment),
      2 => Some(Self::Keyword),
      3 => Some(Self::TypeName),
      4 => Some(Self::FieldName),
      5 => Some(Self::ArgumentName),
      6 => Some(Self::Variable),
      7 => Some(Self::Directive),
      8 => Some(Self::EnumValue),
      9 => Some(Self::Boolean),
      10 => Some(Self::Null),
      11 => Some(Self::Number),
      12 => Some(Self::String),
      13 => Some(Self::DocString),
      14 => Some(Self::Char),
      15 => Some(Self::Operator),
      16 => Some(Self::Punctuation),
      17 => Some(Self::Delimiter),
      18 => Some(Self::Identifier),
      19 => Some(Self::Invalid),
      _ => None,
    }
  }

  /// Packs this kind together with `flags` (`FLAG_*`) into a single `u32`.
  #[inline]
  pub const fn pack(self, flags: u32) -> u32 {
    (self as u32) | (flags & !0xff)
  }

  /// Extracts the [`TokenKind`] from a packed `kind_and_flags` word.
  #[inline]
  pub const fn from_packed(packed: u32) -> Option<Self> {
    Self::from_u8((packed & 0xff) as u8)
  }
}

/// Tokenizes `source` with `morandi_lexer::graphqlx::lossless::LosslessLexer`, returning packed
/// `[start_utf16, end_utf16, kind_and_flags]` triples covering 100% of the source text.
pub(crate) fn tokenize_with_index(source: &str, index: &Utf16Index) -> Vec<u32> {
  let mut out = Vec::with_capacity(source.len().saturating_mul(TOKEN_STRIDE) / 4);
  let mut cursor_byte = 0usize;

  for item in Tokens::<LosslessLexer<'_, &str>>::new(source) {
    let start = item.span.start().min(source.len());
    let end = item.span.end().min(source.len());

    if start > cursor_byte {
      push_span(
        &mut out,
        source,
        index,
        cursor_byte,
        start,
        TokenKind::Invalid,
        FLAG_IN_ERROR,
      );
    }

    if end > start {
      let (kind, flags) = match item.data {
        Lexed::Token(token) => classify_lex_token(&token),
        Lexed::Error(_) => (TokenKind::Invalid, FLAG_IN_ERROR),
      };
      push_span(&mut out, source, index, start, end, kind, flags);
      cursor_byte = end;
    }
  }

  if cursor_byte < source.len() {
    push_span(
      &mut out,
      source,
      index,
      cursor_byte,
      source.len(),
      TokenKind::Invalid,
      FLAG_IN_ERROR,
    );
  }

  out
}

/// Collects grammar-aware packed `[start_utf16, end_utf16, kind_and_flags]` triples from a
/// lossless `rowan` [`Parse`] tree, covering 100% of the source text.
pub(crate) fn collect_cst_tokens(source: &str, index: &Utf16Index, parse: &Parse) -> Vec<u32> {
  let mut out = Vec::with_capacity(source.len().saturating_mul(TOKEN_STRIDE) / 4);
  let mut error_depth = 0usize;

  for event in parse.syntax().preorder_with_tokens() {
    match event {
      WalkEvent::Enter(NodeOrToken::Node(node)) => {
        if node.kind() == SyntaxKind::Error {
          error_depth = error_depth.saturating_add(1);
        }
      }
      WalkEvent::Leave(NodeOrToken::Node(node)) => {
        if node.kind() == SyntaxKind::Error {
          error_depth = error_depth.saturating_sub(1);
        }
      }
      WalkEvent::Enter(NodeOrToken::Token(token)) => {
        let range = token.text_range();
        let start = usize::from(range.start());
        let end = usize::from(range.end());
        if start >= end {
          continue;
        }
        let in_error = error_depth > 0;
        let (kind, mut flags) = classify_cst_token(&token, in_error);
        if in_error || token.kind() == SyntaxKind::Gap {
          flags |= FLAG_IN_ERROR;
        }
        push_span(&mut out, source, index, start, end, kind, flags);
      }
      WalkEvent::Leave(NodeOrToken::Token(_)) => {}
    }
  }

  out
}

#[inline]
fn push_span(
  out: &mut Vec<u32>,
  source: &str,
  index: &Utf16Index,
  start_byte: usize,
  end_byte: usize,
  kind: TokenKind,
  flags: u32,
) {
  let start_u16 = index.byte_to_utf16(source, start_byte);
  let end_u16 = index.byte_to_utf16(source, end_byte);
  if end_u16 > start_u16 {
    out.push(start_u16);
    out.push(end_u16);
    out.push(kind.pack(flags));
  }
}

fn classify_lex_token(token: &LosslessToken<&str>) -> (TokenKind, u32) {
  match token {
    LosslessToken::Space
    | LosslessToken::Tab
    | LosslessToken::Newline
    | LosslessToken::CarriageReturn
    | LosslessToken::CarriageReturnAndNewline
    | LosslessToken::Comma
    | LosslessToken::Bom(_) => (TokenKind::Whitespace, FLAG_TRIVIA),
    LosslessToken::Comment(_) => (TokenKind::Comment, FLAG_TRIVIA),
    LosslessToken::Identifier(spelling) => (classify_identifier_spelling(spelling), 0),
    LosslessToken::LitInt(_) | LosslessToken::LitFloat(_) => (TokenKind::Number, 0),
    LosslessToken::LitInlineStr(_)
    | LosslessToken::LitBlockStr(_)
    | LosslessToken::LitPrefixedStr(_) => (TokenKind::String, 0),
    LosslessToken::LitChar(_) => (TokenKind::Char, 0),
    LosslessToken::At => (TokenKind::Directive, 0),
    LosslessToken::Dollar => (TokenKind::Variable, 0),
    LosslessToken::LParen
    | LosslessToken::RParen
    | LosslessToken::LBracket
    | LosslessToken::RBracket
    | LosslessToken::LBrace
    | LosslessToken::RBrace
    | LosslessToken::LAngle
    | LosslessToken::RAngle => (TokenKind::Delimiter, 0),
    LosslessToken::Colon | LosslessToken::Separator => (TokenKind::Punctuation, 0),
    LosslessToken::Asterisk
    | LosslessToken::FatArrow
    | LosslessToken::Spread
    | LosslessToken::Equal
    | LosslessToken::Pipe
    | LosslessToken::Bang
    | LosslessToken::Ampersand
    | LosslessToken::Plus
    | LosslessToken::Minus
    | LosslessToken::PathSeparator
    | LosslessToken::Tilde
    | LosslessToken::DotDot
    | LosslessToken::Caret
    | LosslessToken::Slash
    | LosslessToken::Percent
    | LosslessToken::Shl
    | LosslessToken::Shr => (TokenKind::Operator, 0),
    _ => (TokenKind::Invalid, FLAG_IN_ERROR),
  }
}

fn classify_identifier_spelling(spelling: &str) -> TokenKind {
  match contextual_keyword(spelling.as_bytes()) {
    Some(ContextualKeyword::True | ContextualKeyword::False) => TokenKind::Boolean,
    Some(ContextualKeyword::Null) => TokenKind::Null,
    Some(
      ContextualKeyword::QueryLocation
      | ContextualKeyword::MutationLocation
      | ContextualKeyword::SubscriptionLocation
      | ContextualKeyword::FieldLocation
      | ContextualKeyword::FragmentDefinitionLocation
      | ContextualKeyword::FragmentSpreadLocation
      | ContextualKeyword::InlineFragmentLocation
      | ContextualKeyword::VariableDefinitionLocation
      | ContextualKeyword::SchemaLocation
      | ContextualKeyword::ScalarLocation
      | ContextualKeyword::ObjectLocation
      | ContextualKeyword::FieldDefinitionLocation
      | ContextualKeyword::ArgumentDefinitionLocation
      | ContextualKeyword::InterfaceLocation
      | ContextualKeyword::UnionLocation
      | ContextualKeyword::EnumLocation
      | ContextualKeyword::EnumValueLocation
      | ContextualKeyword::InputObjectLocation
      | ContextualKeyword::InputFieldDefinitionLocation
      | ContextualKeyword::DirectiveDefinitionLocation,
    ) => TokenKind::EnumValue,
    Some(_) => TokenKind::Keyword,
    None => TokenKind::Identifier,
  }
}

fn classify_cst_token(token: &SyntaxToken, in_error: bool) -> (TokenKind, u32) {
  match token.kind() {
    SyntaxKind::Space
    | SyntaxKind::Tab
    | SyntaxKind::Newline
    | SyntaxKind::Comma
    | SyntaxKind::Bom => (TokenKind::Whitespace, FLAG_TRIVIA),
    SyntaxKind::Comment => (TokenKind::Comment, FLAG_TRIVIA),
    SyntaxKind::Gap => (TokenKind::Invalid, FLAG_IN_ERROR),
    SyntaxKind::Int | SyntaxKind::Float => (TokenKind::Number, 0),
    SyntaxKind::Char => (TokenKind::Char, 0),
    SyntaxKind::PrefixedString => (TokenKind::String, 0),
    SyntaxKind::InlineString | SyntaxKind::BlockString => {
      let kind = match token.parent().map(|node| node.kind()) {
        Some(SyntaxKind::StringValue | SyntaxKind::UseTree | SyntaxKind::Error) | None => {
          TokenKind::String
        }
        Some(_) => TokenKind::DocString,
      };
      (kind, 0)
    }
    SyntaxKind::At => (TokenKind::Directive, 0),
    SyntaxKind::Dollar => (TokenKind::Variable, 0),
    SyntaxKind::LParen
    | SyntaxKind::RParen
    | SyntaxKind::LBracket
    | SyntaxKind::RBracket
    | SyntaxKind::LBrace
    | SyntaxKind::RBrace
    | SyntaxKind::LAngle
    | SyntaxKind::RAngle => (TokenKind::Delimiter, 0),
    SyntaxKind::Colon | SyntaxKind::Separator => (TokenKind::Punctuation, 0),
    SyntaxKind::Asterisk
    | SyntaxKind::FatArrow
    | SyntaxKind::Spread
    | SyntaxKind::Equal
    | SyntaxKind::Pipe
    | SyntaxKind::Bang
    | SyntaxKind::Ampersand
    | SyntaxKind::Plus
    | SyntaxKind::Minus
    | SyntaxKind::PathSeparator
    | SyntaxKind::Tilde
    | SyntaxKind::DotDot
    | SyntaxKind::Caret
    | SyntaxKind::Slash
    | SyntaxKind::Percent
    | SyntaxKind::Shl
    | SyntaxKind::Shr => (TokenKind::Operator, 0),
    SyntaxKind::Name => (classify_cst_name(token, in_error), 0),
    _ => (TokenKind::Invalid, FLAG_IN_ERROR),
  }
}

fn classify_cst_name(token: &SyntaxToken, in_error: bool) -> TokenKind {
  let Some(parent) = token.parent() else {
    return classify_identifier_spelling(token.text());
  };

  match parent.kind() {
    SyntaxKind::Error => classify_identifier_spelling(token.text()),
    SyntaxKind::BooleanValue => TokenKind::Boolean,
    SyntaxKind::NullValue => TokenKind::Null,
    SyntaxKind::VariableValue | SyntaxKind::VariableDefinition => TokenKind::Variable,
    SyntaxKind::EnumValue | SyntaxKind::EnumValueDefinition | SyntaxKind::DirectiveLocations => {
      TokenKind::EnumValue
    }
    SyntaxKind::Field | SyntaxKind::FieldDefinition => TokenKind::FieldName,
    SyntaxKind::Alias => TokenKind::Identifier,
    SyntaxKind::Argument
    | SyntaxKind::ArgumentsDefinition
    | SyntaxKind::InputValueDefinition
    | SyntaxKind::ObjectField => TokenKind::ArgumentName,
    SyntaxKind::DefinitionTypeParam
    | SyntaxKind::ExtensionTypeGenerics
    | SyntaxKind::ExecutableDefinitionTypeGenerics => TokenKind::TypeName,
    SyntaxKind::DefinitionName
    | SyntaxKind::ExtensionName
    | SyntaxKind::ExecutableDefinitionName => classify_definition_name(&parent),
    SyntaxKind::Path => classify_path_name(&parent),
    SyntaxKind::ModDefinition => {
      if token.text() == "mod" && !has_prior_name_sibling(token, "mod") {
        TokenKind::Keyword
      } else {
        TokenKind::Identifier
      }
    }
    SyntaxKind::UseTree => {
      if token.text() == "as" && !has_prior_name_sibling(token, "as") {
        TokenKind::Keyword
      } else {
        TokenKind::Identifier
      }
    }
    SyntaxKind::RootOperationTypeDefinition
    | SyntaxKind::OperationDefinition
    | SyntaxKind::FragmentDefinition
    | SyntaxKind::SchemaDefinition
    | SyntaxKind::ScalarTypeDefinition
    | SyntaxKind::ObjectTypeDefinition
    | SyntaxKind::InterfaceTypeDefinition
    | SyntaxKind::UnionTypeDefinition
    | SyntaxKind::EnumTypeDefinition
    | SyntaxKind::InputObjectTypeDefinition
    | SyntaxKind::TypeAliasDefinition
    | SyntaxKind::DirectiveDefinition
    | SyntaxKind::SchemaExtension
    | SyntaxKind::ScalarTypeExtension
    | SyntaxKind::ObjectTypeExtension
    | SyntaxKind::InterfaceTypeExtension
    | SyntaxKind::UnionTypeExtension
    | SyntaxKind::EnumTypeExtension
    | SyntaxKind::InputObjectTypeExtension
    | SyntaxKind::DirectiveExtension
    | SyntaxKind::ImplementInterfaces
    | SyntaxKind::TypeCondition
    | SyntaxKind::UseDefinition
    | SyntaxKind::WhereClause
    | SyntaxKind::SetValue
    | SyntaxKind::MapValue
    | SyntaxKind::ConstBlock => TokenKind::Keyword,
    _ if in_error => classify_identifier_spelling(token.text()),
    _ => TokenKind::Identifier,
  }
}

fn classify_definition_name(name_node: &SyntaxNode) -> TokenKind {
  match name_node.parent().map(|node| node.kind()) {
    Some(SyntaxKind::DirectiveDefinition | SyntaxKind::DirectiveExtension) => TokenKind::Directive,
    Some(
      SyntaxKind::OperationDefinition
      | SyntaxKind::FragmentDefinition
      | SyntaxKind::ConstDefinition,
    ) => TokenKind::Identifier,
    _ => TokenKind::TypeName,
  }
}

fn classify_path_name(path_node: &SyntaxNode) -> TokenKind {
  let Some(path_parent) = path_node.parent() else {
    return TokenKind::Identifier;
  };
  match path_parent.kind() {
    SyntaxKind::TypePath => match path_parent.parent().map(|node| node.kind()) {
      Some(SyntaxKind::Directive) => TokenKind::Directive,
      Some(SyntaxKind::FragmentSpread) => TokenKind::Identifier,
      _ => TokenKind::TypeName,
    },
    SyntaxKind::DefinitionTypePath | SyntaxKind::ExtensionName => TokenKind::TypeName,
    SyntaxKind::EnumValue => TokenKind::EnumValue,
    _ => TokenKind::Identifier,
  }
}

fn has_prior_name_sibling(token: &SyntaxToken, spelling: &str) -> bool {
  let mut cursor = token.prev_sibling_or_token();
  while let Some(elem) = cursor {
    if let NodeOrToken::Token(prev) = &elem
      && prev.kind() == SyntaxKind::Name
      && prev.text() == spelling
    {
      return true;
    }
    cursor = elem.prev_sibling_or_token();
  }
  false
}
