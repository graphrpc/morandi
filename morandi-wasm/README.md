# morandi-wasm

WebAssembly bindings for GraphQLx syntax highlighting and diagnostics, backed directly by
`morandi-lexer` and `morandi-parser`.

## What it provides

- **Packed UTF-16 token streams** (`[start_utf16, end_utf16, kind_and_flags]` triples in a
  `Uint32Array`) covering 100% of the source text without gaps or overlaps.
- **Grammar-aware colors and recovering diagnostics** for both executable GraphQLx documents
  (queries, mutations, subscriptions, fragments) and GraphQLx schemas (type-system documents,
  modules, `use` items, generics, `const` blocks).
- **Plain-word diagnostics** carrying exact UTF-16 ranges, 1-based line and column positions,
  `morandi::syntax::*` codes, severities, and optional help hints.

## Building for the browser

```sh
wasm-pack build morandi-wasm --target web --release
```

## JavaScript exports (`wasm32`)

- `analyze_document(source: string): AnalyzedSource` — single-pass lossless parse for executable
  documents, exposing `.tokens(): Uint32Array`, `.diagnostics_json(): string`, `.has_errors()`,
  `.error_count()`, and `.refused_errors()`.
- `analyze_schema(source: string): AnalyzedSource` — single-pass lossless parse for GraphQLx
  schemas (SDL).
- `analyze_mixed(source: string): AnalyzedSource` — single-pass lossless parse for mixed documents.
- `tokenize(source: string): Uint32Array` — stateless lexical tokenization via `morandi-lexer`.
- `tokenize_document(source: string): Uint32Array` / `tokenize_schema(source: string): Uint32Array`
  — grammar-aware packed tokens alone.
- `check_document(source: string): string` / `check_schema(source: string): string` /
  `check_mixed(source: string): string` — JSON diagnostics report alone.
- `token_kind_names(): string` — JSON array mapping each `TokenKind` integer discriminant to its
  canonical CSS/theme name.

## Packed token layout

Every token is stored as three consecutive `u32` elements:

1. `start_utf16` — inclusive start offset in UTF-16 code units.
2. `end_utf16` — exclusive end offset in UTF-16 code units.
3. `kind_and_flags` — low 8 bits (`& 0xff`) hold the `TokenKind` index (`0..20`); bit 8
   (`0x100`) marks trivia; bit 9 (`0x200`) marks tokens inside a parser recovery hole or lexical
   error gap.
