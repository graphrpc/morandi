# morandi-proto

The GraphQL protocol machine, Sans-I/O.

Draft §6 execution as a state machine: it takes events as inputs and emits actions as outputs,
owning no I/O and no clock, and nothing it emits depends on randomness: an `extensions` map
hashes its keys at `RandomState`'s random seed with `std` and at a fixed, public seed without it,
and it iterates in insertion order whatever the seed. It says which field it needs and waits to be
told the answer.

It defines no value type. The driver keeps values in its own representation and answers structural
questions about them through the `Values` trait — the same choice `morandi-lexer` makes about its
source, for the same reason: an owned enum would force an allocation per leaf and would make a
wasm or FFI handle second-class.

It depends on `morandi-compiler` with **default features off** and no compiler feature, so reading a
schema at execution time does not put the front end in the graph.

## Feature flags

| Feature | Description | Default |
|---------|-------------|---------|
| `alloc` | The executor, the response tree, the request errors, the `Values` trait and the `json` writer, without the standard library. `std` gives the same API; with neither, the crate is `no_std` and exports nothing. Implied by no feature | |
| `std` | Standard library support, and with it the executor; it does not turn `alloc` on. Off, the crate is `no_std` | ✓ |
| `serde` | `Serialize` and `Deserialize` for `Limits`, so a deployment can read the executor's ceilings from its own configuration; a field the input leaves out takes its default. Implies no tier | |

`serde` is the one feature beside the tiers and it implies neither, so a `default-features = false`
consumer names `std` or `alloc` itself.

## License

Licensed under either of [Apache License, Version 2.0](https://github.com/graphrpc/morandi/blob/main/LICENSE-APACHE) or
[MIT license](https://github.com/graphrpc/morandi/blob/main/LICENSE-MIT) at your option.
