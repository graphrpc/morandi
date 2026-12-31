# morandi-reactor

A GraphQL server over tokio or smol: queries and mutations over HTTP, subscriptions as event streams
and over WebSockets. The protocols are `graphql-http-proto`'s, a state machine that does no I/O.
This crate joins it to sockets, through `agnostic-net` and `agnostic-lite`.

**Neither it nor the crates beside it are on crates.io yet.** Until then a `path` to a checkout names them,
as below.

A request can bring files, which resolvers read as streams, and the application can serve files
beside its GraphQL endpoint.

## A server in four files

With the feature `resolver` the schema is a file, the build writes its types and its traits, and an
application implements those. The third trait is `Site`, which says who is asking. This is all of a
shop that takes pictures and tells who listens of each:

```toml
# Cargo.toml
[dependencies]
morandi-resolver = { path = "../morandi/morandi-resolver", features = ["graphql"] }
morandi-reactor = { path = "../morandi/morandi-reactor", features = ["resolver"] }
futures-util = "0.3"
tokio = { version = "1", features = ["macros", "rt-multi-thread", "signal", "sync"] }
# What the generated types are made of.
packvec = "0.3"
vitrina = "0.1.6"

[build-dependencies]
morandi-codegen = { path = "../morandi/morandi-codegen", features = ["resolver"] }
```

`schema/shop.graphql`:

```graphql
type Query {
  product(id: ID!): Product
}

type Mutation {
  setPicture(product: ID!, file: Upload!): Product!
}

type Product {
  id: ID!
  pictureOctets: Int!
}

scalar Upload @extern(lang: "rust", type: "morandi_reactor::UploadHandle")
```

`build.rs`:

```rust,ignore
fn main() -> Result<(), morandi_codegen::build::Failed> {
  morandi_codegen::resolver::graphql("schema").write("shop")?;
  Ok(())
}
```

`src/main.rs`:

```rust,ignore
use std::{collections::BTreeMap, error::Error, sync::Mutex, time::Duration};

use futures_util::{Stream, StreamExt as _, stream};
use morandi_reactor::{
  AuthInput, AuthRequest, Authorized, Denial, Options,
  resolver::{self, Site},
  shutdown,
};
use morandi_resolver::{
  Answers, Failure, Resolver, arguments,
  graphql::{self, Program},
  object, pin, source,
};
use tokio::sync::broadcast::{self, error::RecvError};

morandi_resolver::schema!(mod shop = "shop.rs");
use shop::*;

/// The schema that the build wrote, and the subscription, whose resolver is written by hand.
const SDL: &str = concat!(
  include_str!(concat!(env!("OUT_DIR"), "/shop.graphql")),
  "type Subscription { pictureChanged(product: ID!): Product! }",
);

struct Shop {
  products: Mutex<BTreeMap<String, Product>>,
  changes: broadcast::Sender<Product>,
}

/// Who asks: whoever has signed in, or a guest.
#[derive(Clone)]
struct Visitor {
  name: Option<String>,
}

impl Resolver for Shop {
  type Context = Visitor;
  type Error = Failure;
}

impl QueryResolver for Shop {
  async fn product(
    &self,
    args: &QueryProductArgs,
    _: ProductCx<'_, Self>,
  ) -> Result<Option<Product>, Failure> {
    Ok(self.products.lock().unwrap().get(args.id()).cloned())
  }
}

impl MutationResolver for Shop {
  async fn set_picture(
    &self,
    args: &MutationSetPictureArgs,
    cx: ProductCx<'_, Self>,
  ) -> Result<Product, Failure> {
    if cx.context().name.is_none() {
      return Err(Failure::new("sign in to set a picture"));
    }
    let mut file = args.file().attach().map_err(Failure::internal)?;
    let mut octets = 0;
    while let Some(piece) = file.next().await {
      octets += piece.map_err(Failure::internal)?.len();
    }
    let octets = i32::try_from(octets).map_err(|_| Failure::new("this picture is too large"))?;

    let id = args.product().to_owned();
    let product = Product::new(id.clone().into(), octets);
    let mut products = self.products.lock().unwrap();
    products.insert(id, product.clone());
    // Nobody may be listening.
    let _ = self.changes.send(product.clone());
    Ok(product)
  }
}

struct Changed {
  product: String,
}
arguments!(Changed { product: "product" });

impl Shop {
  async fn picture_changed(
    &self,
    args: &Changed,
  ) -> Result<impl Stream<Item = Result<Product, Failure>> + use<>, Failure> {
    let wanted = args.product.clone();
    let changes = stream::unfold(self.changes.subscribe(), |mut changes| async {
      loop {
        match changes.recv().await {
          Ok(product) => return Some((product, changes)),
          // It was slower than the changes, and goes on with those that are left.
          Err(RecvError::Lagged(_)) => {}
          Err(RecvError::Closed) => return None,
        }
      }
    });
    Ok(changes.filter_map(move |product| {
      let is_wanted = product.id() == wanted;
      async move { is_wanted.then_some(Ok(product)) }
    }))
  }
}

impl Site for Shop {
  async fn authenticate(&self, request: AuthRequest) -> Result<Authorized<Visitor>, Denial> {
    // The field `Authorization`, of a request or of what opened a WebSocket.
    let credential = match request.input {
      AuthInput::Http { credential, .. } | AuthInput::WsInit { credential, .. } => credential,
      _ => return Err(Denial::Forbidden),
    };
    // A real shop checks here whose it is, and refuses what it does not know.
    let name = credential.map(|name| String::from_utf8_lossy(&name).into_owned());
    Ok(Authorized::new(Visitor { name }))
  }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
  let changed = source(|shop: &Shop, args: &Changed, _| pin(shop.picture_changed(args)));
  let events = object("Subscription", [("pictureChanged", changed)]);
  let answers: Answers<Shop> = answers::<Shop>().into_iter().chain([events]).collect();
  let table = answers.check(&graphql::schema(SDL)?)?;
  let shop = Shop {
    products: Mutex::default(),
    changes: broadcast::Sender::new(16),
  };

  let address = std::env::var("ADDRESS").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
  let (trigger, stopped) = shutdown();
  tokio::spawn(async move {
    // What runs has ten seconds more, and the directory of the uploads goes with the server.
    if tokio::signal::ctrl_c().await.is_ok() {
      trigger.trigger(Duration::from_secs(10));
    }
  });
  let server = resolver::server(Program::new(table, shop), Options::new())?;
  server.serve_tokio(address, stopped).await?;
  Ok(())
}
```

It answers at `/graphql`, with queries and mutations as JSON, files as a multipart form, and
subscriptions as a stream of events or over a WebSocket:

```sh
curl http://127.0.0.1:8080/graphql -H 'Content-Type: application/json' \
  -d '{"query": "{ product(id: \"tea\") { pictureOctets } }"}'

curl http://127.0.0.1:8080/graphql -H 'GraphQL-Require-Preflight: 1' -H 'Authorization: Ada' \
  -F operations='{"query": "mutation ($file: Upload!) { setPicture(product: \"tea\", file: $file) { pictureOctets } }", "variables": {"file": null}}' \
  -F map='{"0": ["variables.file"]}' -F 0=@tea.png

curl -N http://127.0.0.1:8080/graphql -H 'Content-Type: application/json' -H 'Accept: text/event-stream' \
  -d '{"query": "subscription { pictureChanged(product: \"tea\") { pictureOctets } }"}'
```

- **A form needs a header that no page can have a browser send without asking,** such as
  `GraphQL-Require-Preflight` with any value. Without one it is refused with a 400.
- **`serve_tokio` and `serve_smol` take an address.** `serve` takes a listener of either, for whoever
  has one, and `serve_tls` adds TLS.
- **A file is an argument** of the scalar `Upload`: see "Uploads". It may stand in a list and in an
  input object.
- **A resolver adds a header** by `cx.part::<ResponseHeaders>()`. It is `None` on a WebSocket and on a
  stream of events, whose head is gone.
- **A field below a list is asked once for the whole list,** and a resolver that blocks runs on a thread
  that may. Nobody can end it there, so it holds its connection's place until it returns, and one
  connection has 16 of them at a time (`with_max_blocking_calls`).
- **A client that goes away** ends its queries and its subscriptions, whose futures are dropped. A
  mutation that has begun runs to its end. A query over HTTP whose client has closed its socket goes
  on for the machine's `abandoned_timeout`, 30 s: nobody can tell that from a client that has closed
  its own side alone, and still reads.

## A handler of your own

An application whose schema is not known when it is built, or that has values of its own, implements
`AsyncHandler`: who is asking, and what each field is. An answer is there at once or comes later, from
a future of its own. `App` names its types, and `SchemaSet` holds its schema for each class of principal.

```rust,ignore
use std::{sync::Arc, time::Duration};

use morandi_reactor::{
  Answer, AsyncHandler, AuthRequest, Authorized, BoxFuture, Bytes, Denial, FieldCx, FieldError,
  FieldRequest, Options, Owned, RequestContext, Server, SourceAnswer, SourceCx, SourceField,
  Uploads,
  agnostic_net::{TcpListener as _, tokio::TcpListener},
  graphql_http_proto::{ClassConfig, SchemaSet},
  shutdown,
};

// The application's own: its `App`, with its values, their space and its principal.
use crate::shop::{Shop, ShopSpace, ShopValue, User, schema};

struct Handler;

impl AsyncHandler<Shop> for Handler {
  fn begin(&self, _: &RequestContext<Shop>, uploads: &Uploads) -> (ShopSpace, ShopValue) {
    // Its `custom_scalar` turns the number of an upload into the file, by `uploads.get(number)`.
    (ShopSpace::with(uploads.clone()), ShopValue::Root)
  }

  fn field(
    &self,
    cx: &mut FieldCx<'_, Bytes, ShopSpace, RequestContext<Shop>>,
    field: &FieldRequest<'_, 'static, Bytes, ShopValue, Owned<Bytes>>,
  ) -> Answer<ShopValue> {
    let user = cx.context().principal().clone();
    match field.name() {
      "name" => Answer::Now(Ok(ShopValue::Text(user.name))),
      "orders" => Answer::Later(Box::pin(async move { user.orders().await })),
      _ => Answer::Now(Err(FieldError::new("unknown field"))),
    }
  }

  fn source(
    &self,
    _: &mut SourceCx<'_, Bytes, ShopSpace, RequestContext<Shop>>,
    _: &SourceField<'_, 'static, Bytes, ShopValue, Owned<Bytes>>,
  ) -> SourceAnswer<ShopValue> {
    SourceAnswer::Now(Err(FieldError::new("there are no subscriptions")))
  }

  fn authenticate(
    &self,
    request: AuthRequest,
  ) -> BoxFuture<'static, Result<Authorized<User>, Denial>> {
    Box::pin(async move {
      // `User::of` matches on the input, and its last arm is `None`. So a way to sign in that it
      // does not know is refused, and nobody comes in by it as anonymous.
      let principal = User::of(request.input).await.ok_or(Denial::Forbidden)?;
      Ok(Authorized::new(principal))
    })
  }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
  let mut schemas = SchemaSet::new();
  User::set_class(schemas.insert(ClassConfig::new(Arc::new(schema()))));

  let listener = TcpListener::bind("127.0.0.1:8080").await?;
  let (trigger, stopped) = shutdown();
  tokio::spawn(async move {
    if tokio::signal::ctrl_c().await.is_ok() {
      trigger.trigger(Duration::from_secs(10));
    }
  });
  let server = Server::new(Options::new().resolve()?, Arc::new(schemas), Handler);
  server.serve(listener, stopped).await?;
  Ok(())
}
```

An application that names `morandi` beside this crate turns on `morandi`'s feature `http`. The README of
`graphql-http-proto` says why.

## Headers of its own

The code that runs an operation can add headers to its answer: a trace id where it begins, a cookie
where a field signs its client in.

```rust,ignore
fn begin(&self, cx: &RequestContext<Shop>, uploads: &Uploads) -> (ShopSpace, ShopValue) {
  if let Ok(headers) = cx.response_headers() {
    let _ = headers.insert("X-Trace-Id", trace_id());
  }
  (ShopSpace::with(uploads.clone()), ShopValue::Root)
}

/// The field `login`.
fn login(cx: &RequestContext<Shop>, name: String, password: String) -> Answer<ShopValue> {
  // A WebSocket and an event stream take no headers. That is known before anything is done.
  let Ok(headers) = cx.response_headers() else {
    return Answer::Now(Err(FieldError::new("sign in with a plain request")));
  };
  Answer::Later(Box::pin(async move {
    let session = Session::of(name, password).await?;
    // The cookie first. It is refused where the client has gone meanwhile, and then no session is
    // stored that nobody knows of.
    let cookie = format!("session={}; HttpOnly; Secure; SameSite=Lax", session.token());
    headers
      .append("Set-Cookie", cookie)
      .map_err(|_| FieldError::new("nobody waits for this session"))?;
    session.store().await?;
    Ok(ShopValue::Bool(true))
  }))
}
```

- **Store the session behind its cookie.** A mutation that has begun runs on when its client goes, so
  a login can be in the middle of its work then. If storing fails, the client has an error and a
  cookie that opens nothing.
- `Ok` says that the header stands in the answer, and not that the client reads it. So let a session
  that nobody uses expire.
- Every refusal is a `ResponseHeaderError` at the call: a name that the server states itself, a value
  that would split the response, more than the machine's `max_response_headers`, or a response that
  takes no more.
- A `Cache-Control` of yours takes the place of the `no-store` that a `GET` is answered with. An
  answer that has an error in it or sets a cookie always states `no-store` (replacing any
  `Cache-Control` of yours), whatever the method.
- A page of another origin reads a header only if `CorsPolicy::with_expose_graphql` lists it.

## Uploads

`UploadHandle::attach` gives the one reader of a file, a `Stream` of its octets. They come from the
client as fast as they are asked for. A file that nobody asks for within the machine's
`upload_wait_spool`, a second by default, is stored in the server's own directory, and its reader
cannot tell. So resolvers may read files in any order, or leave them. A mutation whose client is
gone still reads the files that had come whole.

The name of a file is the client's word. Never use it as a path.

## Downloads

A path under the machine's `download_prefix` is a download. `AsyncHandler::open_download` is asked
for it, with its raw target and the principal of its own request, and answers with a
`Representation` and a source: octets that the application gives piece by piece (`PullSource`), or a
`File` that the server reads by itself.

```rust,ignore
let length = file.metadata().map_err(|_| DownloadError::Failed)?.len();
let report = Representation::new("text/csv; charset=utf-8", Body::splice(length))
  .with_header("Content-Disposition", "attachment")
  .with_seekable(true);
Ok(Download::new(report, DownloadSource::File(file)))
```

**The target is the client's word.** Decode it by segment, and refuse `..`, `%2F` and `%00`, before
it goes near a file system.

## TLS

With the feature `tls-aws-lc-rs` (or `tls`, which is the same) or `tls-ring`, `Server::serve_tls`
serves the same over TLS, with a configuration of your own:

```rust,ignore
use std::sync::Arc;

use morandi_reactor::tls::{provider, rustls::ServerConfig};

let config = ServerConfig::builder_with_provider(provider())
  .with_safe_default_protocol_versions()?
  .with_no_client_auth()
  .with_single_cert(certificates, key)?;
server.serve_tls(listener, Arc::new(config), stopped).await?;
```

- Use `builder_with_provider`. `ServerConfig::builder` panics where both providers are compiled in
  and none is installed.
- Offer `http/1.1` by ALPN, or nothing. A configuration that offers anything else is refused.
- Leave `max_early_data_size` at 0. Early data is not read here, and a configuration that accepts it
  is refused.
- The handshake counts as the wait for the first request, and `idle_timeout` bounds it.
- Under TLS a client's progress is seen by the record, 16,384 octets. With the defaults a client has
  to take two records in each window of 30 s, about 1,093 octets a second. A `rate_window` or a
  `write_stall_timeout` that is shorter than a record takes at `min_response_rate` cuts honest
  clients.
- At its end a connection waits for at most 5 s for a client that does not take the alert, and holds
  its place for that long. Over TCP alone there is nothing to wait for.

## What it holds to

- What a late loop finds in a socket is told to the machine before anything else, so a request that
  came in time is not cut off.
- One pass of a connection's loop resolves at most 128 fields, whatever an operation asks for. One
  poll makes at most 16 passes, and ends behind a pass that resolved as many.
- Whatever a connection started ends with it: its tasks, and its place under the limits. A resolver
  that blocks cannot be ended. It runs on, and has that place until it returns.
- A panic in the application's code while it answers is caught, and costs that answer alone: a field,
  a stream of events, or who is asking. What the machine calls in the middle of its own work has no
  answer that could fail. So a panic in `AsyncHandler::begin`, in the application's own `App` types and
  in `event` for a connection costs the connection, with a mutation that has begun on it.
- **A destructor of the application's must not panic.** What can be guarded there is, and nothing is
  promised: the process may end, as anywhere in Rust where a destructor panics while another panic
  unwinds.
- Who a request runs as is the application's answer. This crate carries it and builds none.

## Limits

| Option | Default |
|---|---|
| `with_max_connections` | 10,000 |
| `with_max_connections_per_address` | 256 |
| `with_max_refusing` | 64 |
| `with_refusing_timeout` | 2 s |
| `with_spool_total` | 16 GiB |
| `with_spool_share` | 4 GiB |
| `with_spool_dir` | the system's temporary directory |
| `with_splice_copy_buffer` | 64 KiB |
| `with_memory_max` | 512 MiB |
| `with_max_blocking_calls`, of a program and for each connection | 16 |
| `with_max_blocking_sources`, the same for its subscriptions | 32 |

A client over the first two is answered 503, and one over the third is closed without an answer.

The two sizes are how much of the disk uploads may take, in total and for all principals with one
`share_key`. `with_machine` takes the options of each connection, its timeouts and the sizes it
reads.

### Memory

`with_memory_max` is one limit over all connections. It counts what they keep: requests and messages
that have not come whole, results that wait to be written, and the pieces of files on their way out.
The buffers that sockets are read into are not among it, since each thread has one, of 16 KiB, and
lends it to the connection that it runs.

- **A connection that waits for its client has none of it,** and neither has one whose request came
  whole and runs.
- **At the limit nothing new begins.** A request that does not come whole at once is told 503, and
  its connection closes. A WebSocket with half a message is not read until there is room, and is
  closed with 1013 after `with_memory_timeout` of the machine (30 s). Until then
  it holds what it has of that uncounted: 16 KiB at most, or `with_input_buffer_max` of the machine
  where it came behind another one in a larger buffer. A mutation that runs on it is finished before
  the Close.
- **What comes whole is served at the limit too,** a `ping` and a `complete` among them. A request
  that a client sends behind another one, before it has the answer to that, can be told 503 although
  it came whole.
- **Each request and each message asks for itself,** once, at its beginning, and has 16 KiB at the
  least until its end. One that does not go on is ended by `with_body_idle_timeout` and
  `with_min_request_rate`.
- **The server says how full it is.** `Server::memory` gives a `MemoryUse`: how much is used, of how
  much, and how many connections stand in the line. Each that begins to wait is told as an
  `Event::WaitsForMemory`.
- **What has begun goes on,** so the count can pass the limit. For each connection that has begun it
  is at most what the machine's options say:

| A connection holds at most | Option of the machine | Default |
|---|---|---|
| what it has read and not understood yet | `with_input_buffer_max` | 64 KiB |
| the text of one request | `with_plain_body_max` | 1 MiB |
| on a WebSocket, one message | `with_ws_max_message` | 1 MiB |
| results that wait to be written | `with_transmit_high_water`, and one result of `with_response_bytes_max` | 256 KiB and 16 MiB |
| a piece of a file | `with_splice_copy_buffer`, of the server | 64 KiB |

A result is held whole until its last octet is written.

Not counted, and beside the limit for each connection that has an upload:

| Uploads | Option of the machine | Default |
|---|---|---|
| on the way to the disk | `with_spool_inflight_max` | 1 MiB |
| on the way to a reader | `with_upload_credit_max` | 256 KiB |

So a server that must not pass a given size lowers `with_response_bytes_max` first. What the
operations and the application hold is counted by nobody here: the limits of a class and its cost
policy bound the first.

## For an operator

- **Addresses.** Behind a proxy every client has the proxy's address, so raise
  `max_connections_per_address` there. An IPv6 client is counted by the first 64 bits of its
  address.
- **Descriptors.** Raise the process's limit of descriptors above twice `max_connections`, by what
  the application itself opens: a connection can have its socket and one file, which it stores or
  serves. Each reader of a stored file has that one open while it reads, and `max_refusing` more
  sockets are answered 503. When the limit is reached the server accepts nothing until a connection
  ends. It tells the application so, with `ServerEvent::AcceptFailed`, and tries again every second.
- **Stopping.** `ShutdownTrigger::trigger` closes the listener at once and gives what runs a grace.
  A trigger that is dropped stops nothing. A `serve` that is dropped closes the listener, and its
  connections run on to their own ends.
- **`serve` returns once every file is let go of.** A reader in the middle of a stored file holds
  it, so an application that keeps readers beyond their operations keeps `serve` too.
- **The disk.** The directory is `morandi-spool-<process>-<time>-<digits>`, and is gone when `serve`
  returns. A process that is killed leaves it, with up to `spool_total` in it. Linux deletes such a
  thing from `/tmp` where `systemd-tmpfiles` runs, macOS cleans its temporary directories by itself,
  and Windows does so only where Storage Sense is on. Nothing here cleans up behind an earlier
  process. A temporary directory in memory (`tmpfs`) stores uploads in memory.
- **Who may read it.** On Unix the directory has the mode 0700 and each file 0600. Elsewhere they
  have what `spool_dir` gives them, so choose one that is the server's own. The octets are not
  encrypted.
- **Without uploads** (`max_uploads` at 0 in the machine's options) there is no directory.
- **Execution has no deadline of its own.** A resolver that never answers holds its connection, and
  its place under the limits, for as long as the client stays. Once the client has closed its side
  alone, an operation over HTTP has `abandoned_timeout`, 30 s. Once the client is gone everything
  ends but a mutation that has begun, which has `drain_timeout`, 30 s. A time longer than the clock
  can count is no limit at all. Nothing bounds `authenticate`, whatever the client does: put a time
  of your own around what it awaits.

## Features

- `tokio` (default) and `smol`: the runtimes.
- `tls-aws-lc-rs` (also `tls`) and `tls-ring`: TLS, by which provider of cryptography.
- `resolver`: a server of typed resolvers, `morandi_reactor::resolver`.
- `serde`: `Options` as configuration.

## License

Licensed under either of [Apache License, Version 2.0](https://github.com/graphrpc/morandi/blob/main/LICENSE-APACHE) or
[MIT license](https://github.com/graphrpc/morandi/blob/main/LICENSE-MIT) at your option.
