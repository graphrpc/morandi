# morandi-resolver

What a resolver is given, and what it answers. No transport and no runtime is named here, so the
resolvers of a program can serve GraphQL, or whatever else calls them. Every interface
can still change.

This is the ground floor: the values, what a client wrote, the parents of a call, its answers, its
errors, and the table that says how each field is answered. The feature `graphql` is the half for
GraphQL, which answers an operation over that table. What a build writes comes on top of it.

## A resolver

A resolver below a root is given every parent of its level at once, and answers each of them. So the
reviews of a hundred products are one query, and nobody has to know of the problem that this solves.

```rust
use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes, object};

struct Product {
  id: Utf8Bytes,
}

struct Review {
  stars: i32,
}

object! { Product = "Product", Review = "Review" }

struct Shop;

impl Resolver for Shop {
  /// Who asks.
  type Context = Utf8Bytes;
  type Error = Failure;
}

impl Shop {
  /// `Product.reviews(first: Int!): [Review!]!`
  async fn reviews(
    &self,
    products: Level<'_, Product>,
    first: i32,
    _: Cx<'_, Self>,
  ) -> Result<Each<Vec<Review>>, Failure> {
    // Here stands one query, for `products.iter().map(|product| &product.id)`.
    Ok(products.try_map(|product| match &*product.id {
      "tea" => Ok((0..first).map(|_| Review { stars: 5 }).collect()),
      _ => Err(Failure::new("nobody knows this product").with_code("NOT_FOUND")),
    }))
  }
}
```

- **An `Each` has one answer for each parent,** and only a `Level` makes one. A resolver must
  answer the level it was given (`Level::of` is for tests); an `Each` from another level is refused
  as an internal error. One parent can fail alone. An `Err` of the whole call is the error of each.
- **For a service that knows one key at a time,** `products.map(|product|
  self.stock(product)).join()` awaits the calls side by side.
- **A client reads of an error what a `Failure` states,** and an application states it. The text of
  a database reaches nobody by accident: `Failure::internal(error)` is "internal error" to a client,
  and `Resolver::report` is given the rest.
- **A resolver is a method,** so a test calls it: `Shop.reviews(Level::of(&[&tea]), 2,
  Cx::of(&visitor))`.

## Two kinds of program

| | Its futures | What it may hold |
|---|---|---|
| `Shared` | move between threads | what is `Send + Sync` |
| `Local` | stay on one, as in a server with a program on each core | an `Rc`, a `RefCell` |

A program that blocks has no futures, and is a `Local` one. What a resolver is given is the same
type in each: `Level`, `Each`, `Cx` and `Failure` know no kind.

**Nothing in a `Local` program is asked for `Send` or `Sync`:** not the resolver, its context and its
error, not the closures of the table, and not what they answer. So its table stays on its thread as
well. A server with a program on each core makes a table on each, and the cores share the schema. An
error with an `Rc` in it becomes a `Failure` by `Failure::internal_text`, which keeps what it says.

A closure has no name, so a function that makes answers names the kind, and is not generic over it.
What serves both kinds is a macro.

## Out of a schema

`morandi-codegen`, with its feature `resolver`, writes the types of a schema, a trait for each object whose
methods are its fields, and `answers::<Shop>()`, which gives this crate the table of all of them. A build
script calls it, and `morandi_resolver::schema!(mod shop = "shop.rs");` takes the file in. A field without a
method, a method that answers another type and a wrong argument are then errors of the compiler. What
follows is the same by hand, for a program without a build script and for a field that no build knows.

## A table by hand

A build writes a table for a schema. By hand it is the same: an answer for each field, an object of
answers for each type, and the objects collected.

```rust
use morandi_resolver::{
  Answers, Each, Failure, Level, Resolver, Utf8Bytes, arguments, lend, level, object, pin, read,
  root,
};

struct Money {
  cents: i32,
}

struct Product {
  id: Utf8Bytes,
  price: Money,
}

struct Review {
  stars: i32,
}

object! { Money = "Money", Product = "Product", Review = "Review" }

struct ById {
  id: Utf8Bytes,
}

struct First {
  first: i32,
}

arguments!(ById { id: "id" });
arguments!(First { first: "first" });

struct Shop;

impl Resolver for Shop {
  type Context = ();
  type Error = Failure;
}

impl Shop {
  async fn product(&self, args: &ById) -> Result<Option<Product>, Failure> {
    let price = Money { cents: 250 };
    Ok((*args.id == *"tea").then(|| Product { id: args.id.clone(), price }))
  }

  async fn reviews(
    &self,
    products: Level<'_, Product>,
    args: &First,
  ) -> Result<Each<Vec<Review>>, Failure> {
    Ok(products.map(|_| (0..args.first).map(|_| Review { stars: 5 }).collect()))
  }
}

let shop: Answers<Shop> = [
  object(
    "Query",
    [("product", root(|shop: &Shop, args: &ById, _| pin(shop.product(args))))],
  ),
  object(
    "Product",
    [
      ("id", read(|product: &Product| product.id.clone())),
      ("price", lend(|product: &Product| &product.price)),
      (
        "reviews",
        level(|shop: &Shop, products, args: &First, _| pin(shop.reviews(products, args))),
      ),
    ],
  ),
  object("Money", [("cents", read(|money: &Money| money.cents))]),
  object("Review", [("stars", read(|review: &Review| review.stars))]),
]
.into_iter()
.collect();
```

| | It is given | It answers |
|---|---|---|
| `read` | the parent | a value made of it |
| `lend` | the parent | a part of it, which is shared and not copied |
| `lend_option` | the parent | the same, or `null` |
| `try_read`, `try_lend` | the parent, which may not decode | the same, or an error |
| `now` | the resolver, the parent, the arguments and the context | a value, at once |
| `level` | the resolver, every parent of the level, the arguments and the context | an `Each`, by a future |
| `blocking` | the same | an `Each`, by a function that may block |
| `root` | the resolver, the arguments and the context | a value, by a future |
| `source` | the same | a stream of values, by a future: the events of a subscription |
| `blocking_source` | the same | an iterator of values, by a function; both may block |

- **An answer is a value,** and nothing runs until an operation selects its field.
- **`read`, `lend` and their kin run as soon as the parent is there.** They may run again for the same
  parent, and have to come to the same each time: a closure that takes its value out of a cell does
  not. What has a side effect is a `now`.
- **Any Rust type can stand for an object type:** the one that its answers read. Two crates can
  give their objects to one table.
- **`arguments!`, `input!` and `enumeration!`** say what a struct or an enum of your own reads.
  What a client wrote amiss is said to it with its way: `` `range`: `to`: expected an Int, found a
  String ``. A name that a reader does not know is refused, and never read as left out.
- **Whoever serves a schema compares the table with it** before anything runs, and says at once
  each field that nothing answers, each that the schema does not have, and each whose types do not
  agree. For an answer, the check compares its type and kind (object, scalar, enum, list, or
  abstract) where both sides say it; enum values and union members of an answer are not compared.
  All answers of one object type read one Rust type.
- **With the feature `graphql`,** `shop.check(&schema)` makes that comparison with a schema of
  `morandi-compiler`. What it gives, a `graphql::Table`, holds the answers and their schema as one
  value. Anyone using `morandi` beside `morandi-resolver` with `graphql` must enable `morandi`'s
  `packvec_0_3` feature as well; without it `morandi` refuses to compile and says so.

## A query, in process

With the feature `graphql` a program answers queries without a server: a test asks them, or another
part of the same program.

```rust,ignore
use morandi_resolver::graphql::Program;

let shop = Program::new(shop.check(&schema)?, Shop);

// Once, where the program starts: the query is parsed and validated.
let query = "query($id: ID!) { product(id: $id) { reviews(first: 2) { stars } } }";
let product = shop.prepare(query)?;

// At each call its variables are values, and no text is read.
let response = product.call(()).with("id", "tea").await;
assert_eq!(
  response.as_str(),
  r#"{"data":{"product":{"reviews":[{"stars":5},{"stars":5}]}}}"#
);
```

- **`prepare` is the door for a query that nobody knows when the program is compiled:** one of a
  tool, of a client, or of a test. The typed way, for a query that is known then, comes from the
  code generator.
- **A document is asked as often as somebody wants.** It holds its program, so no program of another
  schema can run it, and a clone is a count.
- **A variable is given a value** of what Rust has: a number, a text, a list, an `Option`. A name that
  the operation does not declare is refused. Whoever has the variables as JSON says so: `with_json`
  reads them as a server does.
- **An operation is a future** of any runtime. It holds what it needs, and dropping it ends each
  call that is out.
- **A request that is refused is answered too,** with `errors` and no `data`: one whose variables do
  not fit, or that costs too much.
- **A level is one call.** Its parents are all that wait for one field of the document when nothing
  else can be asked: of a hundred products, whichever list or field they came by.
- **A call that nobody waits for is dropped,** as where a field beside it has failed and its parent
  is `null` for that.
- **What is not of the schema is an error of its field,** and never another value: a number that is
  too large for an `Int`, an enum's value that the schema does not have.
- **A panic is "internal error"** to a client, and ends the call that it is in, not the program,
  where a panic unwinds. A destructor of yours must not panic: the process may end then, as anywhere in
  Rust where a destructor panics while another panic unwinds.
- **What `blocking` answers holds the thread** that polls the operation, for as long as it takes, and so
  does each step of a `blocking_source`. No server is there to hand it to another thread.

### A subscription

A field of its root is answered by a source: any stream of `Result`s that owns what it needs. Each
event is the value of that field, and goes through the same answers as any other value.

```rust,ignore
let answers = object("Subscription", [
  ("priceChanged", source(|shop: &Shop, args: &ById, _| pin(shop.prices(args)))),
]);

impl Shop {
  async fn prices(&self, args: &ById) -> Result<Source<Product, Problem>, Problem> {
    Ok(self.db.prices(&args.id).await?.map_err(Problem::Db).boxed())
  }
}

let mut responses = document.call(visitor).with("id", "tea").responses();
while let Some(response) = responses.next().await {
  println!("{response}");
}
```

- **One response for each event, in their order.** The next event is asked for when the response to the
  last one was taken. So a slow reader slows its source, and nothing is kept for it.
- **Each event reads in a view of its own:** `Resolver::begin` is called for it, and once for the
  resolver that opens the source.
- **The first `Err` of a source is its end.** It is the last response, with `errors` and no `data`. An
  error of a field below an event is one of its response, and the next event comes.
- **Whoever drops the responses ends the subscription,** its source and the calls that are out.
- **`responses` takes any operation.** A query has one.

### Without a runtime

`run` answers on the thread that calls it: an `Operation` gives its response, and `Responses` an
iterator. A shop whose answers are `blocking`, `now` and `blocking_source` needs no more than that. A
resolver that waits is waited for, and the thread sleeps as long, so on a thread of a runtime an
operation is awaited and not run.

```rust,ignore
let response = document.call(visitor).with("id", "tea").run();
for response in events.call(visitor).responses().run() {
  println!("{response}");
}
```

## What a resolver made

It has one owner, and every value in it is a part of that: a price in a product in a list is one
count and no copy, however deep. A list of a thousand products costs one allocation.

- `Output` says how a Rust type is seen as a `Value`. It is there for the built-in scalars, for
  `Option`, `Vec` and `Box`. `object!`, `union!` and `enumeration!` write it for the types of a
  schema.
- Text is best a `Utf8Bytes`, which is shared. A `String` in a row is copied each time that it is
  read.
- `Held` is a value or a part of one, with its owner. All of the crate's `unsafe` is in its module.

## License

Licensed under either of [Apache License, Version 2.0](https://github.com/graphrpc/morandi/blob/main/LICENSE-APACHE) or
[MIT license](https://github.com/graphrpc/morandi/blob/main/LICENSE-MIT) at your option.
