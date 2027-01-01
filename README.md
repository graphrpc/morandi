<div align="center">

<img alt="morandi" src="https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo.webp" height="140">

<h1>morandi</h1>

[![GitHub][github-badge]][github-url]
[![Crates.io][crates-badge]][crates-url]
[![Docs.rs][docs-badge]][docs-url]
[![CI][ci-badge]][ci-url]
[![Coverage][codecov-badge]][codecov-url]
[![License][license-badge]](#license)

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

[github-badge]: https://img.shields.io/badge/github-graphrpc%2Fmorandi-6E5A78?style=flat-square&logo=github&logoColor=F4B8C8&labelColor=2B222C
[crates-badge]: https://img.shields.io/crates/v/morandi?style=flat-square&logo=rust&logoColor=F4B8C8&label=crates.io&labelColor=2B222C&color=C88AA4
[docs-badge]: https://img.shields.io/docsrs/morandi?style=flat-square&logo=docsdotrs&logoColor=F4B8C8&label=docs.rs&labelColor=2B222C&color=869BB8
[ci-badge]: https://img.shields.io/github/actions/workflow/status/graphrpc/morandi/ci.yml?branch=main&style=flat-square&logo=githubactions&logoColor=F4B8C8&label=ci&labelColor=2B222C
[codecov-badge]: https://img.shields.io/codecov/c/github/graphrpc/morandi?style=flat-square&logo=codecov&logoColor=A8D8C6&label=coverage&labelColor=2B222C
[license-badge]: https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-5A4B61?style=flat-square&labelColor=2B222C

[github-url]: https://github.com/graphrpc/morandi
[crates-url]: https://crates.io/crates/morandi
[docs-url]: https://docs.rs/morandi
[ci-url]: https://github.com/graphrpc/morandi/actions/workflows/ci.yml
[codecov-url]: https://app.codecov.io/gh/graphrpc/morandi
