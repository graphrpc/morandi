//! A server around a [`Program`]: resolvers with types, served over HTTP and WebSockets.
//!
//! A program answers the fields. What a server has to know beside that is a [`Site`], which the same
//! type implements: who is asking, and nothing else that must be written. Here the resolvers are put
//! into a program by hand; `morandi-codegen` writes that from a schema, as this crate's README shows.
//!
#![cfg_attr(feature = "tokio", doc = "```no_run")]
#![cfg_attr(not(feature = "tokio"), doc = "```ignore")]
//! use morandi_reactor::{
//!   AuthRequest, Authorized, Denial, Options,
//!   resolver::{self, Site},
//!   shutdown,
//! };
//! use morandi_resolver::{
//!   Failure, Resolver, arguments, graphql::Program, object, pin, root,
//! };
//!
//! struct Greeter;
//!
//! impl Resolver for Greeter {
//!   /// Who asks. Every resolver is lent it.
//!   type Context = ();
//!   type Error = Failure;
//! }
//!
//! struct Whom {
//!   name: String,
//! }
//! arguments!(Whom { name: "name" });
//!
//! impl Greeter {
//!   async fn hello(&self, whom: &Whom) -> Result<String, Failure> {
//!     Ok(format!("hello {}", whom.name))
//!   }
//! }
//!
//! impl Site for Greeter {
//!   async fn authenticate(&self, _: AuthRequest) -> Result<Authorized<()>, Denial> {
//!     Ok(Authorized::new(()))
//!   }
//! }
//!
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!   let hello = root(|greeter: &Greeter, whom: &Whom, _| pin(greeter.hello(whom)));
//!   let answers = [object("Query", [("hello", hello)])];
//!   let schema = "type Query { hello(name: String!): String! }";
//!   let program = Program::of(schema, answers, Greeter)?;
//!
//!   let (_trigger, stopped) = shutdown();
//!   let server = resolver::server(program, Options::new())?;
//!   server.serve_tokio("127.0.0.1:8080", stopped).await?;
//!   Ok(())
//! }
//! ```
//!
//! # Files
//!
//! An [`UploadHandle`] is what an argument of the scalar `Upload` is read into. A client sends the file
//! as a part of a multipart form, and [`attach`](UploadHandle::attach) gives its octets as they come.
//!
//! # Headers
//!
//! Over HTTP a call has a part, [`ResponseHeaders`], which adds to the response:
//! `cx.part::<ResponseHeaders>()`. On a WebSocket and on a stream of events there is none, since the
//! head of the response is long gone. So a resolver that sets a cookie asks for it before it does
//! anything else.
//!
//! # A client that goes away
//!
//! Its queries and its subscriptions end: the future of each call is dropped, and so is each source. A
//! mutation that has begun runs to its end, for the machine's
//! [`with_drain_timeout`](graphql_http_proto::Options::with_drain_timeout) at most, since a half of its
//! writes is worse than all.
//!
//! Over HTTP a client that has closed its socket cannot be told from one that has closed its side alone
//! and still reads. So a query goes on for the machine's
//! [`with_abandoned_timeout`](graphql_http_proto::Options::with_abandoned_timeout), 30 s by default,
//! unless the connection is reset. On a WebSocket and on a stream of events it ends at once.

use core::{any::Any, fmt, future::ready, panic::AssertUnwindSafe};
use std::{
  boxed::Box,
  io,
  net::{IpAddr, SocketAddr},
  panic::{catch_unwind, resume_unwind},
  sync::Arc,
  vec::Vec,
};

use agnostic_lite::RuntimeLite;
#[cfg(feature = "smol")]
use agnostic_lite::smol::SmolRuntime;
#[cfg(feature = "tokio")]
use agnostic_lite::tokio::TokioRuntime;
use agnostic_net::TcpListener;
#[cfg(any(feature = "tokio", feature = "smol"))]
use agnostic_net::ToSocketAddrs;
use futures_util::future::BoxFuture;
use graphql_http_proto::{
  ClassConfig, DownloadMethod, LateHeaders, RequestHead, SchemaClass, SchemaSet,
};
use morandi_resolver::{
  Failure, Held, Input, Kind, Resolver, Shared, Type, Written,
  graphql::{Program, drive},
};

use crate::{
  AuthRequest, Authorized, ConnectionId, Denial, Download, DownloadError, DownloadRequest,
  MemoryUse, Options, OptionsError, ResponseHeaders, Revoker, ServerEvent, Shutdown, UploadHandle,
  admission::{Permit, client},
  fields::by_program::{AtMost, ByProgram, Caller, Served},
  handler::Front,
  running::Running,
  server::{Answers, Core},
  task::{Guarded, blocking, caught, quiet_drop},
};

/// What a server asks of an application beside its fields.
///
/// The one that must be written says who is asking. Each future may borrow the application, and runs
/// on the server's runtime.
///
/// # Panics
///
/// One in the application's code while it answers is caught, and costs that answer alone, or the
/// connection where a method here says so. A destructor of the application's, its
/// [`Context`](Resolver::Context)'s among them, must not panic: the process may end then, as anywhere in
/// Rust where a destructor panics while another panic unwinds.
pub trait Site: Resolver<Context: Send + Sync> + Send + Sync {
  /// Who is asking. What it answers is the [`Context`](Resolver::Context) that
  /// [`begin`](Resolver::begin) makes each view of the data from. An input that the application does
  /// not know is refused, as [`AuthInput`](crate::AuthInput) says.
  ///
  /// An answer that is there at the first poll costs no task. Nothing bounds one that is not: a
  /// client that has closed its side still waits for it, and holds its place under the limits. Put a
  /// time of your own around what this awaits. A panic is no answer, and resets the connection.
  fn authenticate(
    &self,
    request: AuthRequest,
  ) -> impl Future<Output = Result<Authorized<Self::Context>, Denial>> + Send;

  /// Opens a file that `context` asks for. It is asked only under the machine's
  /// [`with_download_prefix`](graphql_http_proto::Options::with_download_prefix), and this body has
  /// nothing to download.
  fn open_download(
    &self,
    _context: &Self::Context,
    _file: FileRequest,
  ) -> impl Future<Output = Result<Download, DownloadError>> + Send {
    ready(Err(DownloadError::NotFound))
  }

  /// By what the requests of one client share the room for files on the disk, which
  /// [`with_spool_share`](crate::Options::with_spool_share) limits. This body gives the client's
  /// address as
  /// [`with_max_connections_per_address`](crate::Options::with_max_connections_per_address) counts it,
  /// which is the first 64 bits of an IPv6 one. So whoever comes from behind one proxy shares too. A
  /// site with accounts gives the account's, and one who comes from many addresses has one share.
  ///
  /// It is asked once for each request that was let in, whether that brings a file or not. A panic
  /// resets the connection, as one in [`authenticate`](Self::authenticate) does.
  fn share_key(&self, _context: &Self::Context, peer: SocketAddr) -> Vec<u8> {
    match client(peer.ip()) {
      IpAddr::V4(address) => address.octets().into(),
      IpAddr::V6(address) => address.octets().into(),
    }
  }

  /// Something worth a line in a log, or a counter. This body does nothing.
  ///
  /// It is called where the thing happened, on a connection's task or on the one that accepts, so it
  /// returns soon. A panic in it for a [`ServerEvent::Connection`] ends that connection, and one for
  /// anything else is caught.
  fn event(&self, _event: ServerEvent<'_>) {}
}

/// Which file a client asks for. The server alone makes one, and more may come.
#[non_exhaustive]
pub struct FileRequest {
  /// The path and the query behind the machine's `download_prefix`, as the client sent them.
  /// Decode it by segment, and refuse `..`, `%2F` and `%00`, before it goes near a file system.
  pub target: Box<str>,
  /// Whether it is a `GET` or a `HEAD`.
  pub method: DownloadMethod,
  /// The head of the request.
  pub head: Arc<RequestHead>,
}

/// Prints no query, as a [`RequestHead`] does not: the signature of a link can stand in it.
impl fmt::Debug for FileRequest {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let path = self.target.split_once('?');
    f.debug_struct("FileRequest")
      .field("path", &path.map_or(&*self.target, |(path, _)| path))
      .field("method", &self.method)
      .finish_non_exhaustive()
  }
}

/// The server of `program`, under `options`.
///
/// It serves the program's one schema to everybody whom [`Site::authenticate`] lets in, within the
/// program's budget, limits and costs.
///
/// # Errors
///
/// Those of [`Options::resolve`].
pub fn server<R: Site>(program: Program<R>, options: Options) -> Result<Server<R>, OptionsError> {
  let options = options.resolve()?;
  let bounds = drive::bounds(&program);
  let mut class = ClassConfig::new(Arc::clone(program.schema()))
    .with_budget(bounds.budget)
    .with_limits(bounds.limits)
    .with_cost(bounds.cost);
  if let Some(max) = bounds.per_socket {
    class = class.with_subscriptions_per_socket(max);
  }
  let at_most = AtMost {
    calls: options.max_blocking_calls,
    sources: options.max_blocking_sources,
  };
  let mut schemas = SchemaSet::new();
  let class = schemas.insert(class);
  let site = drive::resolver(&program);
  let front = Arc::new(Door { site, class });
  let asked = Asked {
    front,
    program,
    at_most,
  };
  Ok(Server(Core::new(options, Arc::new(schemas), asked)))
}

/// A server of a [`Program`], which [`server`] makes.
pub struct Server<R: Site>(Core<Asked<R>>);

impl<R: Site> Server<R> {
  /// A way to withdraw who was let in, from now on and for as long as the server lives.
  pub fn revoker(&self) -> Revoker {
    self.0.revoker()
  }

  /// A way to see how full the server's memory is, from now on.
  pub fn memory(&self) -> MemoryUse {
    self.0.memory()
  }

  /// Accepts and serves until `shutdown`, and returns once everything that it started has ended.
  ///
  /// At the shutdown the listener is closed at once, and what runs may finish within the grace. Then
  /// it is ended, and waited for: a resolver in the middle of a poll, or a `blocking` one, which
  /// nobody can end. If the future of this is dropped, the listener is closed too, and the
  /// connections run on to their own ends.
  ///
  /// # Errors
  ///
  /// Those of [`Server::serve`](crate::Server::serve).
  pub async fn serve<L: TcpListener>(self, listener: L, shutdown: Shutdown) -> io::Result<()> {
    self.0.serve(listener, shutdown).await
  }

  /// [`serve`](Self::serve) on tokio, at an address that this binds: `"127.0.0.1:8080"`.
  ///
  /// Whoever wants to know the port of an address with 0, or sets an option of the socket, binds a
  /// listener and gives that to [`serve`](Self::serve).
  ///
  /// # Errors
  ///
  /// The address cannot be bound, and those of [`serve`](Self::serve).
  ///
  /// # Panics
  ///
  /// Where it is polled outside of a tokio runtime, or in one without I/O or time.
  #[cfg(feature = "tokio")]
  #[cfg_attr(docsrs, doc(cfg(feature = "tokio")))]
  pub async fn serve_tokio(
    self,
    address: impl ToSocketAddrs<TokioRuntime>,
    shutdown: Shutdown,
  ) -> io::Result<()> {
    let listener = agnostic_net::tokio::TcpListener::bind(address).await?;
    self.serve(listener, shutdown).await
  }

  /// As [`serve_tokio`](Self::serve_tokio), on smol.
  ///
  /// # Errors
  ///
  /// The address cannot be bound, and those of [`serve`](Self::serve).
  #[cfg(feature = "smol")]
  #[cfg_attr(docsrs, doc(cfg(feature = "smol")))]
  pub async fn serve_smol(
    self,
    address: impl ToSocketAddrs<SmolRuntime>,
    shutdown: Shutdown,
  ) -> io::Result<()> {
    let listener = agnostic_net::smol::TcpListener::bind(address).await?;
    self.serve(listener, shutdown).await
  }

  /// As [`serve`](Self::serve), over TLS, as
  /// [`Server::serve_tls`](crate::Server::serve_tls) has it.
  ///
  /// # Errors
  ///
  /// Those of [`Server::serve_tls`](crate::Server::serve_tls).
  #[cfg(any(feature = "tls-aws-lc-rs", feature = "tls-ring"))]
  #[cfg_attr(docsrs, doc(cfg(any(feature = "tls-aws-lc-rs", feature = "tls-ring"))))]
  pub async fn serve_tls<L: TcpListener>(
    self,
    listener: L,
    tls: Arc<crate::tls::rustls::ServerConfig>,
    shutdown: Shutdown,
  ) -> io::Result<()> {
    self.0.serve_tls(listener, tls, shutdown).await
  }
}

/// A program, and who is asked for all that is no field.
struct Asked<R: Site> {
  front: Arc<Door<R>>,
  program: Program<R>,
  at_most: AtMost,
}

impl<R: Site> Answers for Asked<R> {
  type App = Served<R>;
  type Front = Door<R>;
  type Fields<T: RuntimeLite> = ByProgram<R, T>;

  fn front(&self) -> &Arc<Door<R>> {
    &self.front
  }

  fn fields<T: RuntimeLite>(&self, place: &Arc<Permit>, running: Running) -> ByProgram<R, T> {
    ByProgram::new(
      self.program.clone(),
      blocking::<T>,
      self.at_most,
      Arc::clone(place),
      running,
    )
  }
}

/// A [`Site`], as the loop asks it. Everybody has the program's one schema.
struct Door<R: Site> {
  site: Held<R, Shared>,
  class: SchemaClass,
}

impl<R: Site> Front<Served<R>> for Door<R> {
  fn authenticate(
    &self,
    request: AuthRequest,
  ) -> BoxFuture<'static, Result<Authorized<Caller<R::Context>>, Denial>> {
    let (class, peer) = (self.class, request.peer);
    // It can be the last one, where the server has stopped meanwhile.
    let held = Guarded::new(self.site.clone());
    Box::pin(async move {
      let Some(site) = held.as_ref() else {
        panicked()
      };
      let asks = Guarded::new(Box::pin(site.get().authenticate(request)));
      let Some(answer) = caught(asks).await else {
        panicked()
      };
      let answer = answer?.map_principal(|context| {
        let share = catch_unwind(AssertUnwindSafe(|| site.get().share_key(&context, peer)));
        match share {
          Ok(share) => Some(Caller {
            share: share.into(),
            context: Held::new(context),
            class,
          }),
          Err(payload) => {
            quiet_drop(context);
            quiet_drop(payload);
            None
          }
        }
      });
      Ok(answer.map_principal(|caller| caller.unwrap_or_else(|| panicked())))
    })
  }

  fn open_download(
    &self,
    _: ConnectionId,
    request: DownloadRequest<Served<R>>,
  ) -> BoxFuture<'static, Result<Download, DownloadError>> {
    let held = Guarded::new(self.site.clone());
    let mut request = Guarded::new(request);
    Box::pin(async move {
      let (Some(site), Some(request)) = (held.as_ref(), request.take()) else {
        panicked()
      };
      let DownloadRequest {
        target,
        method,
        principal,
        head,
      } = request;
      let file = FileRequest {
        target,
        method,
        head,
      };
      let principal = Guarded::new(principal);
      let Some(caller) = principal.as_ref() else {
        panicked()
      };
      let opens = site.get().open_download(caller.context.get(), file);
      let opened = caught(Guarded::new(Box::pin(opens))).await;
      opened.unwrap_or_else(|| panicked())
    })
  }

  fn event(&self, event: ServerEvent<'_>) {
    self.site.get().event(event);
  }
}

/// Goes on with a panic of the application's that was caught where it happened: with it nothing of the
/// application's is dropped any more, and so nothing panics a second time on its way.
fn panicked() -> ! {
  resume_unwind(Box::new("a panic of the application"))
}

/// What this transport has beside a call.
pub(crate) struct Extras<R>(pub(crate) LateHeaders<Served<R>>)
where
  R: Resolver<Context: Send + Sync> + Send + Sync;

impl<R> drive::Parts for Extras<R>
where
  R: Resolver<Context: Send + Sync> + Send + Sync,
{
  fn part(&self, part: &mut dyn Any) {
    if let Some(headers) = part.downcast_mut::<Option<ResponseHeaders>>() {
      // A response that takes no headers, or no more, has none of them.
      *headers = self.0.get().ok();
    }
  }
}

/// A file that a client sends, wherever the schema has the scalar `Upload`.
///
/// ```graphql
/// scalar Upload
/// type Mutation { setPicture(product: ID!, file: Upload!): Product! }
/// ```
impl<K: Kind> Input<K> for UploadHandle {
  fn describe() -> Type {
    Type::Named("Upload")
  }

  fn read(written: &Written<K>) -> Result<Self, Failure> {
    let handle = match written {
      Written::Own(own) => own.get::<Self>().cloned(),
      _ => None,
    };
    handle.ok_or_else(|| written.mismatch("a file"))
  }
}
