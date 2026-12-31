//! The server: it accepts sockets, and serves each on a task of its own.

use core::{marker::PhantomData, panic::AssertUnwindSafe, pin::pin, time::Duration};
use std::{io, net::SocketAddr, panic::catch_unwind, sync::Arc};

use agnostic_lite::RuntimeLite;
#[cfg(feature = "smol")]
use agnostic_lite::smol::SmolRuntime;
#[cfg(feature = "tokio")]
use agnostic_lite::tokio::TokioRuntime;
#[cfg(any(feature = "tokio", feature = "smol"))]
use agnostic_net::ToSocketAddrs;
use agnostic_net::{TcpListener, TcpStream};
use futures_channel::mpsc;
use futures_util::future::{Either, select};
use graphql_http_proto::{Connection, SchemaSet};

use crate::{
  AsyncHandler, ConnectionId, Resolved, Revoker, ServerApp, ServerEvent, Shutdown,
  adapter::{Adapter, ForFiles},
  admission::{Admission, Admitted, Permit},
  clock::Clock,
  conn::Conn,
  fields::{Fields, by_handler::ByHandler},
  handler::Front,
  memory::{MemoryUse, Pool},
  revoke::Row,
  running::{self, Running},
  spool::{self, Spool},
  stop::Stop,
  task::{done_apart, quiet_drop},
  wire::Wire,
};

/// How long the server accepts nothing after an error that is no client's.
const ACCEPT_WAIT: Duration = Duration::from_secs(1);

/// A GraphQL server: over HTTP, as event streams and over WebSockets.
pub struct Server<A: ServerApp, H: AsyncHandler<A>>(Core<Handled<A, H>>);

/// Whoever answers a server's clients.
pub(crate) trait Answers: Send + Sync + 'static {
  type App: ServerApp;
  /// Who answers all but the fields. There is one for the server.
  type Front: Front<Self::App>;
  /// Who answers the fields. Each connection has one.
  type Fields<R: RuntimeLite>: Fields<Self::App> + Send + 'static;

  fn front(&self) -> &Arc<Self::Front>;

  /// That of a new connection, whose tasks hold `running`. What outlives them holds `place`.
  fn fields<R: RuntimeLite>(&self, place: &Arc<Permit>, running: Running) -> Self::Fields<R>;
}

/// An application that answers one field at a time.
pub(crate) struct Handled<A, H> {
  handler: Arc<H>,
  _app: PhantomData<fn() -> A>,
}

impl<A: ServerApp, H: AsyncHandler<A>> Answers for Handled<A, H> {
  type App = A;
  type Front = H;
  type Fields<R: RuntimeLite> = ByHandler<A, H, R>;

  fn front(&self) -> &Arc<H> {
    &self.handler
  }

  fn fields<R: RuntimeLite>(&self, _: &Arc<Permit>, running: Running) -> ByHandler<A, H, R> {
    ByHandler::new(Arc::clone(&self.handler), running)
  }
}

/// A server, whoever answers its clients.
pub(crate) struct Core<P: Answers> {
  options: Resolved,
  schemas: Arc<SchemaSet>,
  answers: P,
  revoker: Revoker,
  memory: Arc<Pool>,
}

/// Where the server's sockets come from.
pub(crate) trait Accepts: Send + Sync {
  type Runtime: RuntimeLite;
  type Socket: Send;
  type Stream: Wire + 'static;

  /// The next socket, and its client.
  fn accept(&self) -> impl Future<Output = io::Result<(Self::Socket, SocketAddr)>> + Send;

  /// What the server does to a socket before it serves it. An error costs that one socket.
  fn prepare(&self, socket: Self::Socket) -> io::Result<Self::Stream>;
}

impl<L: TcpListener> Accepts for L {
  type Runtime = L::Runtime;
  type Socket = L::Stream;
  type Stream = L::Stream;

  fn accept(&self) -> impl Future<Output = io::Result<(Self::Socket, SocketAddr)>> + Send {
    TcpListener::accept(self)
  }

  fn prepare(&self, socket: Self::Socket) -> io::Result<Self::Stream> {
    socket.set_nodelay(true)?;
    Ok(socket)
  }
}

/// What the accept loop does behind an error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum After {
  /// It accepts again: it was one client's.
  Again,
  /// It waits first. A process that is out of descriptors is the common one, and accepts nothing
  /// until one is free.
  Wait,
}

fn after(error: &io::Error) -> After {
  match error.kind() {
    io::ErrorKind::ConnectionAborted
    | io::ErrorKind::ConnectionReset
    | io::ErrorKind::Interrupted => After::Again,
    _ => After::Wait,
  }
}

impl<A: ServerApp, H: AsyncHandler<A>> Server<A, H> {
  /// A server that serves the classes of `schemas` under `options`, and asks `handler`.
  pub fn new(options: Resolved, schemas: Arc<SchemaSet>, handler: H) -> Self {
    let answers = Handled {
      handler: Arc::new(handler),
      _app: PhantomData,
    };
    Self(Core::new(options, schemas, answers))
  }

  /// A way to revoke, from now on and for as long as the server lives.
  pub fn revoker(&self) -> Revoker {
    self.0.revoker()
  }

  /// A way to see how full the server's memory is, from now on.
  pub fn memory(&self) -> MemoryUse {
    self.0.memory()
  }

  /// Accepts and serves until `shutdown`, and returns once everything it started has ended.
  ///
  /// At the shutdown the listener is closed at once, and what runs may finish within the grace. If
  /// the future of this is dropped, the listener is closed too, and the connections run on to their
  /// own ends. Await it to its end; only then is what was spooled cleaned up for certain.
  ///
  /// The tasks of the application that are left then are stopped, and none of its code runs behind
  /// the return: what a resolver does in the middle of a poll, or on a thread that may block, is
  /// waited for.
  ///
  /// `shutdown` fires once. One that has been awaited to its end before, or a clone of that, stops
  /// nothing.
  ///
  /// An [`UploadReader`](crate::UploadReader) that the application has moved to a task of its own
  /// holds the return too, for as long as it uses a stored file. It does not once the last octets
  /// of that were read, though they may not have come to that task yet.
  ///
  /// # Errors
  ///
  /// The directory for uploads cannot be made (nobody is accepted then), or spooled files or the
  /// spool directory still cannot be removed when the server ends. An error of the listener does
  /// not end the server: the application is told of it, by [`ServerEvent::AcceptFailed`], and the
  /// server goes on.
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

  /// As [`serve`](Self::serve), over TLS.
  ///
  /// `tls` is the application's own. It offers `http/1.1` by ALPN, or nothing.
  ///
  /// # Errors
  ///
  /// Those of [`serve`](Self::serve), and [`InvalidInput`](io::ErrorKind::InvalidInput) for a
  /// configuration that offers any protocol but `http/1.1`, or whose `max_early_data_size` is not
  /// 0: early data is not read here, and a request in it would be lost. Nobody is accepted then.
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

  /// [`serve`](Self::serve), over sockets from anywhere.
  #[cfg(all(test, feature = "tokio"))]
  pub(crate) async fn run<S: Accepts>(self, sockets: S, shutdown: Shutdown) -> io::Result<()> {
    self.0.run(sockets, shutdown).await
  }
}

impl<P: Answers> Core<P> {
  pub(crate) fn new(options: Resolved, schemas: Arc<SchemaSet>, answers: P) -> Self {
    Self {
      memory: Pool::new(options.memory_max.get()),
      options,
      schemas,
      answers,
      revoker: Revoker::new(),
    }
  }

  pub(crate) fn revoker(&self) -> Revoker {
    self.revoker.clone()
  }

  pub(crate) fn memory(&self) -> MemoryUse {
    MemoryUse::of(&self.memory)
  }

  /// [`run`](Self::run) over the sockets of `listener`.
  pub(crate) async fn serve<L: TcpListener>(
    self,
    listener: L,
    shutdown: Shutdown,
  ) -> io::Result<()> {
    self.run(listener, shutdown).await
  }

  /// The same over TLS, unless `tls` is a configuration that this server does not serve.
  #[cfg(any(feature = "tls-aws-lc-rs", feature = "tls-ring"))]
  pub(crate) async fn serve_tls<L: TcpListener>(
    self,
    listener: L,
    tls: Arc<crate::tls::rustls::ServerConfig>,
    shutdown: Shutdown,
  ) -> io::Result<()> {
    crate::tls::check(&tls)?;
    let sockets = crate::tls::TlsListener::new(listener, tls);
    self.run(sockets, shutdown).await
  }

  /// Makes the spool, on a thread that may block. There is none where no request may have an
  /// upload.
  async fn spool<R: RuntimeLite>(&self) -> io::Result<Option<Arc<Spool>>> {
    if self.options.machine.max_uploads() == 0 {
      return Ok(None);
    }
    let options = self.options.spool.clone();
    let (released, files) = mpsc::unbounded();
    let spool = done_apart::<R, _>(move || Spool::create(&options, released)).await??;
    R::spawn_detach(spool::delete::<R>(files));
    Ok(Some(Arc::new(spool)))
  }

  /// Accepts and serves until `shutdown`, over sockets from anywhere.
  pub(crate) async fn run<S: Accepts>(self, sockets: S, shutdown: Shutdown) -> io::Result<()> {
    let (running, ended) = running::running();
    let mut stops = Stop::<S::Runtime>::new(shutdown);
    let spool = {
      let mut making = pin!(self.spool::<S::Runtime>());
      match select(&mut stops, &mut making).await {
        Either::Right((spool, _)) => spool?,
        // A disk can take its time. Meanwhile another server may want the address.
        Either::Left(_) => {
          drop(sockets);
          return clean::<S::Runtime>(making.await?).await;
        }
      }
    };
    let final_spool = spool.clone();
    let mut accepting = Accepting {
      spool,
      admission: Arc::new(Admission::new(&self.options)),
      memory: Arc::clone(&self.memory),
      server: self,
      next: ConnectionId::FIRST,
      running,
      stop: stops.clone(),
    };
    loop {
      let accepted = match select(&mut stops, pin!(sockets.accept())).await {
        Either::Left(_) => break,
        Either::Right((accepted, _)) => accepted,
      };
      match accepted {
        Ok((socket, peer)) => accepting.admit(&sockets, socket, peer),
        Err(error) => {
          accepting.failed(&error);
          if after(&error) == After::Wait {
            let wait = pin!(<S::Runtime as RuntimeLite>::sleep(ACCEPT_WAIT));
            if let Either::Left(_) = select(&mut stops, wait).await {
              break;
            }
          }
        }
      }
    }
    // New clients go elsewhere from here on, and are not left to wait for those that are served.
    drop(sockets);
    // The application can go with it, whose destructor may not keep this from waiting for the rest.
    quiet_drop(accepting);
    // Until every connection has dropped its own, and every task, positioned read and spooled file.
    ended.await;
    clean::<S::Runtime>(final_spool).await
  }
}

/// Deletes what was spooled, on a thread that may block.
async fn clean<R: RuntimeLite>(spool: Option<Arc<Spool>>) -> io::Result<()> {
  if let Some(spool) = spool {
    done_apart::<R, _>(move || spool.finish()).await??;
  }
  Ok(())
}

/// What the accept loop goes by.
struct Accepting<P: Answers, R: RuntimeLite> {
  server: Core<P>,
  admission: Arc<Admission>,
  spool: Option<Arc<Spool>>,
  memory: Arc<Pool>,
  next: ConnectionId,
  running: Running,
  /// Never polled, so that each connection hears it from its clone.
  stop: Stop<R>,
}

impl<P: Answers, R: RuntimeLite> Accepting<P, R> {
  fn tell(&self, event: ServerEvent<'_>) {
    tell(&**self.server.answers.front(), event);
  }

  fn failed(&self, error: &io::Error) {
    self.tell(ServerEvent::AcceptFailed { error });
  }

  /// Serves `socket`, refuses it, or closes it.
  fn admit<S: Accepts<Runtime = R>>(&mut self, sockets: &S, socket: S::Socket, peer: SocketAddr) {
    let (permit, is_served) = match self.admission.admit(peer.ip()) {
      Admitted::Serve(permit) => (permit, true),
      Admitted::Refuse(permit) => (permit, false),
      Admitted::Close => {
        drop(socket);
        let answered = false;
        self.tell(ServerEvent::Refused { peer, answered });
        return;
      }
    };
    match sockets.prepare(socket) {
      Err(error) => self.failed(&error),
      Ok(stream) if is_served => self.serve::<S>(stream, peer, permit),
      Ok(stream) => {
        let answered = true;
        self.tell(ServerEvent::Refused { peer, answered });
        self.refuse::<S>(stream, peer, permit);
      }
    }
  }

  fn serve<S: Accepts<Runtime = R>>(
    &mut self,
    stream: S::Stream,
    peer: SocketAddr,
    permit: Permit,
  ) {
    let connection = self.next;
    self.next = connection.next();
    let (row, revocations) = self.server.revoker.enter(connection);
    let front = Arc::clone(self.server.answers.front());
    let permit = Arc::new(permit);
    let running = self.running.of_a_connection();
    let files = ForFiles {
      spool: self.spool.clone(),
      place: Arc::clone(&permit),
      memory: Arc::clone(&self.memory),
      running: running.clone(),
      credit: self.server.options.machine.upload_credit_max(),
      copy_buffer: self.server.options.splice_copy_buffer,
    };
    let fields = (self.server.answers).fields::<S::Runtime>(&permit, running.clone());
    let holds = Holds {
      _row: Some(row),
      _permit: permit,
      _closed: Some(Closed {
        front: Arc::clone(&front),
        connection,
        _app: PhantomData,
      }),
      _running: running,
    };
    let clock = Clock::<S::Runtime>::new();
    let options = Arc::clone(&self.server.options.machine);
    let machine = Connection::new(options, Arc::clone(&self.server.schemas), clock.now());
    let connection = Some(connection);
    let host =
      Adapter::<P::App, _, _, S::Runtime>::new(front, fields, connection, peer, revocations, files);
    let memory = self.memory.share();
    let conn = Conn::new(machine, host, stream, clock, self.stop.clone(), memory);
    <S::Runtime as RuntimeLite>::spawn_detach(conn.serve(holds));
  }

  /// Answers 503 by the same loop. Its machine asks nobody, and its adapter tells nobody.
  fn refuse<S: Accepts<Runtime = R>>(&self, stream: S::Stream, peer: SocketAddr, permit: Permit) {
    let permit = Arc::new(permit);
    let running = self.running.of_a_connection();
    let files = ForFiles {
      spool: None,
      place: Arc::clone(&permit),
      memory: Arc::clone(&self.memory),
      running: running.clone(),
      credit: self.server.options.refusing.upload_credit_max(),
      copy_buffer: self.server.options.splice_copy_buffer,
    };
    let fields = (self.server.answers).fields::<S::Runtime>(&permit, running.clone());
    let holds = Holds::<P::App, P::Front> {
      _row: None,
      _permit: permit,
      _closed: None,
      _running: running,
    };
    let clock = Clock::<S::Runtime>::new();
    let options = Arc::clone(&self.server.options.refusing);
    let machine = Connection::refusing(options, clock.now());
    let front = Arc::clone(self.server.answers.front());
    let (_, revocations) = mpsc::unbounded();
    let host =
      Adapter::<P::App, _, _, S::Runtime>::new(front, fields, None, peer, revocations, files);
    let memory = self.memory.share();
    let conn = Conn::new(machine, host, stream, clock, self.stop.clone(), memory);
    <S::Runtime as RuntimeLite>::spawn_detach(conn.serve(holds));
  }
}

/// What a connection has of the server's until its task ends, however that is.
///
/// Its place under the limits is free when the task has ended and none of its files, nor of its jobs
/// that block, is left. A mutation can outlive its client, and work on a slow disk or in a resolver
/// that blocks can outlive the task: a client that starts any of these, leaves and comes again would
/// otherwise have any number of them.
///
/// The fields are dropped in this order: who is told that the connection has ended finds its place
/// free, unless it left files or jobs, and the server returns once all of them were told.
struct Holds<A: ServerApp, F: Front<A>> {
  _row: Option<Row>,
  _permit: Arc<Permit>,
  _closed: Option<Closed<A, F>>,
  _running: Running,
}

/// Tells the application that a connection has ended.
struct Closed<A: ServerApp, F: Front<A>> {
  front: Arc<F>,
  connection: ConnectionId,
  _app: PhantomData<fn() -> A>,
}

impl<A: ServerApp, F: Front<A>> Drop for Closed<A, F> {
  fn drop(&mut self) {
    let connection = self.connection;
    tell(&*self.front, ServerEvent::Closed { connection });
  }
}

/// Tells the application something outside the loop of a connection.
///
/// A client can cause most of it, so a panic of the application's may not end the server. Nor may
/// it leave a drop, where it would end the process if the connection's task had panicked before.
fn tell<A: ServerApp, F: Front<A>>(front: &F, event: ServerEvent<'_>) {
  if let Err(payload) = catch_unwind(AssertUnwindSafe(|| front.event(event))) {
    quiet_drop(payload);
  }
}

#[cfg(test)]
mod tests;
