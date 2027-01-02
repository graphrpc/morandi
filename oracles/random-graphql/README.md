# Random Plain-GraphQL Differential Oracle

Seeded random differential oracle comparing `morandi` (`morandi-parser`, `morandi-compiler`,
and `morandi-proto`) against the reference JavaScript implementation **`graphql-js` v17.2.0**.

## What It Generates

Each `u64` seed deterministically produces a coupled plain-GraphQL program:

- a valid GraphQL schema (scalars, enums, ordinary and `@oneOf` input objects, interfaces
  including interface-implements-interface, objects, unions, repeatable and non-repeatable
  directives, `@deprecated` markers, `Query`, optional `Mutation`, optional `Subscription`);
- an executable document (queries, serial mutations, subscriptions, fragments, inline
  fragments, `@skip`/`@include`, aliases, merged fields, variables, and §4 introspection);
- matching JSON variables;
- a declarative resolver world executed identically by both engines (including nullable and
  non-null errors, null bubbling, leaf coercion failures, abstract type resolution, list shape
  errors, argument echoing, and stateful serial mutation steps).

Roughly 70% of seeds are valid programs and roughly 30% inject one targeted fault across all
29 GraphQL §5 validation rules plus §6.1 variable coercion and `GetOperation` selection.

## What It Compares

For every generated program, both `morandi` and `graphql-js` v17.2.0 must agree on:

1. whether the program is valid, and if invalid, which §5 validation rule(s) rejected it;
2. the returned `data`, including exact field order at every object level;
3. the returned `errors`, including their exact `path`s.

Any difference explicitly left open by the GraphQL specification is enumerated in
`src/compare.rs` (`SpecOpenDifference`) with its specification section:

- `error-list-order` (§7.1.6): ordering among entries in `errors`;
- `error-message-text` (§7.1.6): human-readable error message wording;
- `null-literal-required-rule-attribution` (§5.4.3 / §5.6.4 / §5.6.1): attributing literal `null`
  on a required non-null argument or input field;
- `unknown-variable-type-rule-attribution` (§5.5.1.2 / §5.8.2): attributing an unknown type
  name in a variable declaration;
- `invalid-document-secondary-cascade` (§5): secondary cascading diagnostics emitted after a
  shared primary validation error on an already-invalid document;
- `introspection-default-value-whitespace` (§4.5.5 / §2.1.7): non-semantic whitespace in
  `__InputValue.defaultValue` GraphQL text (`{a: 1}` vs `{ a: 1 }`), while still verifying
  exact token-sequence equivalence;
- `nulled-subtree-error-cancellation` (§6.2.1 / §6.4.3 / §6.4.4): concurrent execution /
  cancellation differences for errors strictly beneath an already-nulled query/list ancestor,
  while still enforcing exact `data`, exact surviving-parent error paths, exact root mutation
  errors (§6.2.2), and coverage of every nulled ancestor.

## Running

Node.js is used only as a test tool (`graphql` is pinned to `17.2.0` in `package.json` and
`package-lock.json`; `node_modules/` is never committed):

```sh
./oracles/random-graphql/run.sh --count 10000
```

To re-run a single seed directly with full diagnostics:

```sh
./oracles/random-graphql/run.sh --seed 42
```

To run the Rust unit and differential test suite:

```sh
cargo test --manifest-path oracles/random-graphql/Cargo.toml
```
