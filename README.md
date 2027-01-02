<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo-dark.webp">
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo.webp">
  <img alt="morandi" src="https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo.webp" height="140">
</picture>

<h1>morandi</h1>

<p>
  <a href="https://github.com/graphrpc/morandi"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/github-graphrpc%2Fmorandi-8F77A8?style=flat&logo=github&logoColor=FADBE4&labelColor=362A35"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/badge/github-graphrpc%2Fmorandi-DFD3EC?style=flat&logo=github&logoColor=6E4C5E&labelColor=F5E4EA"><img alt="GitHub" src="https://img.shields.io/badge/github-graphrpc%2Fmorandi-DFD3EC?style=flat&logo=github&logoColor=6E4C5E&labelColor=F5E4EA" height="24"></picture></a>
  <a href="https://crates.io/crates/morandi"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/crates/v/morandi?style=flat&logo=rust&logoColor=FADBE4&label=crates.io&labelColor=362A35&color=C87F9B"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/crates/v/morandi?style=flat&logo=rust&logoColor=6E4C5E&label=crates.io&labelColor=F5E4EA&color=F3C8D7"><img alt="Crates.io" src="https://img.shields.io/crates/v/morandi?style=flat&logo=rust&logoColor=6E4C5E&label=crates.io&labelColor=F5E4EA&color=F3C8D7" height="24"></picture></a>
  <a href="https://docs.rs/morandi"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/docsrs/morandi?style=flat&logo=docsdotrs&logoColor=FADBE4&label=docs.rs&labelColor=362A35&color=6F97BC"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/docsrs/morandi?style=flat&logo=docsdotrs&logoColor=6E4C5E&label=docs.rs&labelColor=F5E4EA&color=CEE2F2"><img alt="Docs.rs" src="https://img.shields.io/docsrs/morandi?style=flat&logo=docsdotrs&logoColor=6E4C5E&label=docs.rs&labelColor=F5E4EA&color=CEE2F2" height="24"></picture></a>
  <a href="https://github.com/graphrpc/morandi/actions/workflows/ci.yml"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/github/actions/workflow/status/graphrpc/morandi/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=FADBE4&label=ci&labelColor=362A35"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/github/actions/workflow/status/graphrpc/morandi/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=6E4C5E&label=ci&labelColor=F5E4EA"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/graphrpc/morandi/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=6E4C5E&label=ci&labelColor=F5E4EA" height="24"></picture></a>
  <a href="https://app.codecov.io/gh/graphrpc/morandi"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/codecov/c/github/graphrpc/morandi?style=flat&logo=codecov&logoColor=CBEAD9&label=coverage&labelColor=362A35"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/codecov/c/github/graphrpc/morandi?style=flat&logo=codecov&logoColor=4A7C64&label=coverage&labelColor=F5E4EA"><img alt="Coverage" src="https://img.shields.io/codecov/c/github/graphrpc/morandi?style=flat&logo=codecov&logoColor=4A7C64&label=coverage&labelColor=F5E4EA" height="24"></picture></a>
  <a href="#license"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-BC917C?style=flat&labelColor=362A35"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-F1DFD2?style=flat&labelColor=F5E4EA"><img alt="License" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-F1DFD2?style=flat&labelColor=F5E4EA" height="24"></picture></a>
</p>

**A GraphQL and GraphQLx toolkit for Rust: parse, check, run, and serve — each part by itself.**

Named after Giorgio Morandi, who painted the same few bottles for a lifetime and kept only what the picture needed.

</div>

---

> **Status:** early development. Every interface can still change, and nothing is ready for production.

- **Your strings.** Source text can be `&str`, `&[u8]`, `Bytes` and others, and tokens borrow from it.
- **Your runtime.** Parsing, checking and running do no I/O. The machine says which field it needs next, and your code answers when it can: at once, from a thread, or from a future.
- **Your types.** Resolvers give their own Rust types. No value has to pass through an enum of ours.
- **No allocation per request in the validator.** What it needs lies in a scratch space that you keep and use again.
- **Two trees.** One for servers, without comments and blanks, and one for editors, which keeps every character and goes on behind a mistake.
- **Two languages.** GraphQL, and GraphQLx, which adds modules, generics, constants, maps and sets, and lowers to plain GraphQL.

## A look

Parse a query:

```rust
use morandi::parser::graphql::syntactic::{self, executable_document};

let document = syntactic::parse(executable_document, "query Hero { hero { name } }")
  .expect("the query parses");
assert_eq!(document.definitions().len(), 1);
```

Check it against a schema, with the feature `validator`:

```rust
use morandi::{
  parser::graphql::syntactic::{self, executable_document, type_system_document},
  validator::{Budget, First, Rule, Schema, Scratch, validate_executable},
};

let sdl = "type Query { hero: Character } interface Character { name: String! }";
let sdl = syntactic::parse(type_system_document, sdl).expect("the SDL parses");
let schema = Schema::build(&sdl).expect("the SDL is a schema");

let request = syntactic::parse(executable_document, "{ hero { title } }").expect("the query parses");
let (mut scratch, mut first) = (Scratch::new(), First::new());
let checked = validate_executable(&schema, &request, &mut scratch, &Budget::default(), &mut first);

assert!(checked.is_err());
assert_eq!(first.get().expect("a diagnostic").rule(), Rule::FieldSelections);
```

Serve it: [`morandi-reactor`](morandi-reactor) has a whole server in four files, over HTTP and WebSockets, with uploads and downloads.

## Crates

| Crate | Holds |
|---|---|
| `morandi` | the crates below up to the protocols, each behind a feature |
| `morandi-lexer`, `morandi-parser` | tokens and trees of both languages |
| `morandi-compiler` | schemas and the checks of queries, and the analyzer of GraphQLx |
| `morandi-proto` | execution, as a state machine |
| `graphql-http-proto` | GraphQL over HTTP, event streams and WebSockets, as a state machine |
| `morandi-resolver`, `morandi-reactor` | typed resolvers, and a server on tokio or smol |
| `morandi-codegen`, `morandi-cli` | Rust types and resolver traits from a schema, in a build script or by hand |
| `morandi-client` | what a client's code stands on |

## Features of `morandi`

| Feature | Turns on |
|---|---|
| `std` (default), `alloc` | the standard library, or the heap alone; neither turns the other on |
| `graphql`, `graphqlx`, `parser` (default) | the two languages and their parsers |
| `validator` | schemas, and the checks of queries |
| `analysis` | the analyzer of GraphQLx |
| `proto`, `http` | execution, and the protocols over it |
| `rowan` | the tree for editors; needs `std` |
| `bytes`, `bstr`, `hipstr`, `packvec` | these types as source text |

Without `std` and `alloc` the crates still build, and hold only what needs no heap.

## MSRV

MSRV: **1.100** (Edition 2024).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.
