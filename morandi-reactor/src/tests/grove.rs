//! A program for the loop's tests, and one connection of it that a test polls by hand.

use core::{
  future::{pending, ready},
  num::NonZeroU32,
  sync::atomic::{AtomicUsize, Ordering},
  task::{Context, Waker},
  time::Duration,
};
use std::{
  cell::RefCell,
  net::{IpAddr, Ipv4Addr, SocketAddr},
  sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
  task::Wake,
};

use agnostic_lite::tokio::TokioRuntime;
use futures_channel::{mpsc, oneshot};
use futures_util::{FutureExt as _, StreamExt as _, future::BoxFuture, stream};
use graphql_http_proto::{
  Authorized, ClassConfig, Connection, Denial, DownloadError, SchemaClass, SchemaSet, Ticket,
};
use morandi_compiler::schema::Schema;
use morandi_parser::graphql::Syntactic;
use morandi_resolver::{
  Answers, Cx, Each, Failure, Held, Level, Resolver, Root, Source, arguments, blocking,
  blocking_source,
  graphql::{Program, drive},
  level, now, object, pin, read, root, source,
};
use tokio::time::sleep;

use super::pipe::{Near, Pipe};
use crate::{
  AuthRequest, ConnectionId, Download, DownloadRequest, ResponseHeaders, ServerEvent,
  ShutdownTrigger, UploadHandle,
  adapter::{Adapter, ForFiles},
  admission::{Admission, Admitted},
  clock::Clock,
  conn::Conn,
  fields::by_program::{AtMost, ByProgram, Caller, Served},
  handler::Front,
  memory::Pool,
  revoke::Revocation,
  running::running,
  shutdown,
  stop::Stop,
};

const SDL: &str = "
  type Query { trees(from: Int!, count: Int!): [Tree!]!  one(id: Int!): Tree  quick: Int!  pair: [Tree]! }
  scalar Upload
  type Mutation { plant(id: Int!): Tree  weigh(file: Upload!): Int! }
  type Subscription { grows(from: Int!, count: Int!): Tree  counts(count: Int!): Int! }
  type Tree {
    id: Int!
    odd: Int
    late: Int!
    ready: Int!
    boom: Int
    blocks: Int!
    view: Int!
    must: Int!
    below(count: Int!): [Tree!]!
    first(count: Int!): [Tree!]!
    rest(count: Int!): [Tree!]!
  }
";

/// A tree. All that is said of it follows from its number.
pub(crate) struct Tree(i32);
object!(Tree = "Tree");

struct Row {
  from: i32,
  count: i32,
}
arguments!(Row {
  from: "from",
  count: "count"
});

struct Id {
  id: i32,
}
arguments!(Id { id: "id" });

struct Count {
  count: i32,
}
arguments!(Count { count: "count" });

struct OneFile {
  file: UploadHandle,
}
arguments!(OneFile { file: "file" });

/// What has happened in a grove, and the dice that say how long each thing takes.
#[derive(Default)]
pub(crate) struct Book {
  /// Each call of a level: its field, and how many parents it had.
  pub(crate) calls: Vec<(&'static str, usize)>,
  pub(crate) reports: Vec<String>,
  /// The calls and the sources that live.
  pub(crate) lives: usize,
  /// How many views of the data were begun.
  begun: i32,
  /// `rest` answers behind this.
  pub(crate) gate: Option<oneshot::Receiver<()>>,
  /// `late` never answers.
  pub(crate) holds: bool,
  /// 0 is one that answers everything as soon as it is asked.
  pub(crate) dice: u64,
}

#[derive(Clone, Default)]
pub(crate) struct Grove(Arc<Mutex<Book>>);

struct Life(Grove);

impl Drop for Life {
  fn drop(&mut self) {
    self.0.book().lives -= 1;
  }
}

/// The next of a row of numbers that looks like chance.
pub(crate) fn next(state: u64) -> u64 {
  let state = state ^ (state << 13);
  let state = state ^ (state >> 7);
  state ^ (state << 17)
}

impl Grove {
  pub(crate) fn book(&self) -> MutexGuard<'_, Book> {
    self.0.lock().unwrap_or_else(PoisonError::into_inner)
  }

  fn note(&self, call: &'static str, parents: usize) -> Life {
    let mut book = self.book();
    book.calls.push((call, parents));
    book.lives += 1;
    Life(self.clone())
  }

  /// Takes a while, and no time at all once in three.
  async fn wait(&self) {
    let ms = {
      let mut book = self.book();
      book.dice = next(book.dice);
      book.dice % 3 * (book.dice / 3 % 40)
    };
    if ms > 0 {
      sleep(Duration::from_millis(ms)).await;
    }
  }

  async fn trees(&self, args: &Row) -> Result<Vec<Tree>, Failure> {
    let _call = self.note("trees", 1);
    self.wait().await;
    Ok((args.from..args.from + args.count).map(Tree).collect())
  }

  async fn one(&self, id: i32) -> Result<Option<Tree>, Failure> {
    let _call = self.note("one", 1);
    self.wait().await;
    match id {
      13 => Err(Failure::internal(std::io::Error::other("a secret"))),
      id => Ok((id != 4).then_some(Tree(id))),
    }
  }

  /// Counts the octets of a file, and says how many in a header too.
  async fn weigh(&self, file: &UploadHandle, cx: Cx<'_, Self>) -> Result<i32, Failure> {
    let _call = self.note("weigh", 1);
    self.wait().await;
    let mut file = file.attach().map_err(Failure::internal)?;
    let mut weight = 0;
    while let Some(octets) = file.next().await {
      weight += octets.map_err(Failure::internal)?.len();
      self.wait().await;
    }
    let headers = cx.part::<ResponseHeaders>().expect("it came over HTTP");
    // The client may be gone.
    let _ = headers.insert("X-Weight", weight.to_string());
    Ok(i32::try_from(weight).unwrap())
  }

  async fn late(&self, trees: Level<'_, Tree>) -> Result<Each<i32>, Failure> {
    let _call = self.note("late", trees.len());
    if self.book().holds {
      return pending().await;
    }
    self.wait().await;
    Ok(trees.map(|tree| tree.0 * 10))
  }

  async fn below(&self, trees: Level<'_, Tree>, count: i32) -> Result<Each<Vec<Tree>>, Failure> {
    let _call = self.note("below", trees.len());
    self.wait().await;
    let one = |tree: &Tree| {
      let below = |at| Tree(tree.0.wrapping_mul(3).wrapping_add(at).rem_euclid(1_000));
      (0..count).map(below).collect()
    };
    Ok(trees.map(one))
  }

  /// An error for the tree 0, and `count` trees for any other.
  async fn rest(&self, trees: Level<'_, Tree>, count: i32) -> Result<Each<Vec<Tree>>, Failure> {
    let _call = self.note("rest", trees.len());
    let gate = self.book().gate.take();
    if let Some(gate) = gate {
      let _ = gate.await;
    }
    Ok(trees.try_map(|tree| match tree.0 {
      0 => Err(Failure::new("nothing below it")),
      _ => Ok((1..=count).map(Tree).collect()),
    }))
  }

  async fn grows(&self, args: &Row) -> Result<Source<Option<Tree>, Failure>, Failure> {
    let call = self.note("grows", 1);
    self.wait().await;
    if args.from == 13 {
      return Err(Failure::new("nothing grows here").with_code("BARREN"));
    }
    let start = (self.clone(), call, args.from);
    let end = args.from + args.count;
    let events = stream::unfold(start, move |(grove, call, id)| async move {
      if id == end {
        return None;
      }
      grove.wait().await;
      let tree = match id {
        66 => Err(Failure::new("a storm")),
        id => Ok((id % 7 != 3).then_some(Tree(id))),
      };
      Some((tree, (grove, call, id + 1)))
    });
    Ok(events.boxed())
  }
}

impl Resolver for Grove {
  /// The view that a call reads in, by its number. It is 0 for who asks.
  type Context = i32;
  type Error = Failure;

  fn begin(&self, _: &i32) -> i32 {
    let mut book = self.book();
    book.begun += 1;
    book.begun
  }

  fn report(&self, _: &i32, field: &str, error: &(dyn core::error::Error + 'static)) {
    self.book().reports.push(format!("{field}: {error}"));
  }
}

fn odd(id: i32) -> Result<Option<i32>, Failure> {
  match id % 3 {
    2 => Err(Failure::new("it is not odd").with_code("EVEN")),
    0 => Ok(None),
    _ => Ok(Some(id)),
  }
}

fn schema() -> &'static Arc<Schema> {
  static SCHEMA: OnceLock<Arc<Schema>> = OnceLock::new();
  SCHEMA.get_or_init(|| {
    let parsed = Syntactic::new().type_system_document(SDL, &mut ()).unwrap();
    Arc::new(Schema::build(parsed.document()).unwrap())
  })
}

pub(crate) fn program(grove: &Grove) -> Program<Grove> {
  let query = object(
    "Query",
    [
      (
        "trees",
        root(|grove: &Grove, args: &Row, _| pin(grove.trees(args))),
      ),
      (
        "one",
        root(|grove: &Grove, args: &Id, _| pin(grove.one(args.id))),
      ),
      ("quick", read(|_: &Root| 1)),
      ("pair", read(|_: &Root| vec![Some(Tree(0)), Some(Tree(1))])),
    ],
  );
  let mutation = object(
    "Mutation",
    [
      (
        "plant",
        root(|grove: &Grove, args: &Id, _| pin(grove.one(args.id))),
      ),
      (
        "weigh",
        root(|grove: &Grove, args: &OneFile, cx| pin(grove.weigh(&args.file, cx))),
      ),
    ],
  );
  let subscription = object(
    "Subscription",
    [
      (
        "grows",
        source(|grove: &Grove, args: &Row, _| pin(grove.grows(args))),
      ),
      (
        "counts",
        blocking_source(|grove: &Grove, args: &Count, _| {
          let grove = grove.clone();
          let one = move |at| {
            drop(grove.note("counts", 1));
            Ok::<_, Failure>(at)
          };
          Ok::<_, Failure>((0..args.count).map(one))
        }),
      ),
    ],
  );
  let tree = object(
    "Tree",
    [
      ("id", read(|tree: &Tree| tree.0)),
      ("odd", now(|_: &Grove, tree: &Tree, _: &(), _| odd(tree.0))),
      // It blocks, and fails for each tree. So its error comes when a test has it come.
      (
        "must",
        blocking(|grove: &Grove, trees: Level<'_, Tree>, _: &(), _| {
          let _call = grove.note("must", trees.len());
          Ok::<_, Failure>(trees.try_map(|_| Err::<i32, _>(Failure::new("it must not be"))))
        }),
      ),
      (
        "view",
        now(|_: &Grove, _: &Tree, _: &(), cx: Cx<'_, Grove>| Ok::<_, Failure>(*cx.context())),
      ),
      (
        "late",
        level(|grove: &Grove, trees, _: &(), _| pin(grove.late(trees))),
      ),
      (
        "ready",
        level(|grove: &Grove, trees: Level<'_, Tree>, _: &(), _| {
          let call = grove.note("ready", trees.len());
          pin(ready(Ok::<_, Failure>(trees.map(|tree| tree.0))).inspect(move |_| drop(call)))
        }),
      ),
      (
        "boom",
        level(|grove: &Grove, trees: Level<'_, Tree>, _: &(), _| {
          let _call = grove.note("boom", trees.len());
          pin(async move {
            if trees.len() < 1_000 {
              panic!("a secret");
            }
            Ok::<_, Failure>(trees.map(|_| 1))
          })
        }),
      ),
      (
        "blocks",
        blocking(|grove: &Grove, trees: Level<'_, Tree>, _: &(), _| {
          let _call = grove.note("blocks", trees.len());
          Ok::<_, Failure>(trees.map(|tree| tree.0 + 1))
        }),
      ),
      (
        "below",
        level(|grove: &Grove, trees, args: &Count, _| pin(grove.below(trees, args.count))),
      ),
      // The other way round: `count` trees for the tree 0 alone.
      (
        "first",
        level(|grove: &Grove, trees: Level<'_, Tree>, args: &Count, _| {
          let _call = grove.note("first", trees.len());
          let count = args.count;
          let below = move |tree: &Tree| match tree.0 {
            0 => (1..=count).map(Tree).collect::<Vec<_>>(),
            _ => Vec::new(),
          };
          pin(ready(Ok::<_, Failure>(trees.map(below))))
        }),
      ),
      (
        "rest",
        level(|grove: &Grove, trees, args: &Count, _| pin(grove.rest(trees, args.count))),
      ),
    ],
  );
  let answers = [query, mutation, subscription, tree];
  let table = answers.into_iter().collect::<Answers<Grove>>();
  Program::new(table.check(schema()).unwrap(), grove.clone())
}

thread_local! {
  /// What blocks, until the test has it done.
  static JOBS: RefCell<Vec<Box<dyn FnOnce() + Send>>> = const { RefCell::new(Vec::new()) };
}

fn enqueue(job: Box<dyn FnOnce() + Send>) {
  JOBS.with_borrow_mut(|jobs| jobs.push(job));
}

/// Does one job that blocks, the one that `pick` chooses of so many. Answers whether there was one.
pub(crate) fn do_a_job(pick: impl FnOnce(usize) -> usize) -> bool {
  let job = JOBS.with_borrow_mut(|jobs| {
    let count = jobs.len();
    (count > 0).then(|| jobs.remove(pick(count)))
  });
  job.map(|job| job()).is_some()
}

/// Drops all that blocks undone, as a runtime that stops does.
pub(crate) fn drop_the_jobs() {
  drop(JOBS.take());
}

/// Everybody may come in. Every other one is told so at once, and the rest a moment later.
pub(crate) struct Gate {
  class: SchemaClass,
  asked: AtomicUsize,
  /// That of the last question.
  ticket: Arc<OnceLock<Ticket>>,
}

impl Front<Served<Grove>> for Gate {
  fn authenticate(
    &self,
    request: AuthRequest,
  ) -> BoxFuture<'static, Result<Authorized<Caller<i32>>, Denial>> {
    let caller = Caller {
      context: Held::new(0),
      class: self.class,
      share: Arc::from(&b"all"[..]),
    };
    let _ = self.ticket.set(request.ticket);
    let is_late = self.asked.fetch_add(1, Ordering::Relaxed) % 2 == 1;
    Box::pin(async move {
      if is_late {
        tokio::task::yield_now().await;
      }
      Ok(Authorized::new(caller))
    })
  }

  fn open_download(
    &self,
    _: ConnectionId,
    _: DownloadRequest<Served<Grove>>,
  ) -> BoxFuture<'static, Result<Download, DownloadError>> {
    Box::pin(ready(Err(DownloadError::NotFound)))
  }

  fn event(&self, _: ServerEvent<'_>) {}
}

#[derive(Default)]
struct Bell(AtomicUsize);

impl Wake for Bell {
  fn wake(self: Arc<Self>) {
    self.0.fetch_add(1, Ordering::Relaxed);
  }
}

type Fields = ByProgram<Grove, TokioRuntime>;
type Wire = Near<{ usize::MAX }>;
type Loop =
  Conn<Served<Grove>, Adapter<Served<Grove>, Gate, Fields, TokioRuntime>, Wire, TokioRuntime>;

/// One connection, whose task is polled when it was woken and not before.
pub(crate) struct Path {
  task: Option<Loop>,
  pipe: Arc<Mutex<Pipe>>,
  bell: Arc<Bell>,
  ticket: Arc<OnceLock<Ticket>>,
  revoking: mpsc::UnboundedSender<Revocation>,
  _trigger: ShutdownTrigger,
}

impl Path {
  /// A connection to `program`, which reads into the memory of `pool`.
  pub(crate) fn new(program: &Program<Grove>, pool: &Arc<Pool>) -> Self {
    let bounds = drive::bounds(program);
    let class = ClassConfig::new(Arc::clone(program.schema()))
      .with_budget(bounds.budget)
      .with_limits(bounds.limits)
      .with_cost(bounds.cost);
    let mut set = SchemaSet::new();
    let class = set.insert(class);
    // There is no disk here, so no file is ever put there.
    let machine =
      graphql_http_proto::Options::new().with_upload_wait_spool(Duration::from_secs(3_600));
    let options = crate::Options::new().with_machine(machine);
    let resolved = options.resolve().unwrap();
    let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 1);
    let Admitted::Serve(permit) = Arc::new(Admission::new(&resolved)).admit(peer.ip()) else {
      panic!("there is no place");
    };
    let (running, _) = running();
    let place = Arc::new(permit);
    let at_most = AtMost {
      calls: resolved.max_blocking_calls,
      sources: resolved.max_blocking_sources,
    };
    let files = ForFiles {
      spool: None,
      place: Arc::clone(&place),
      memory: Arc::clone(pool),
      running: running.clone(),
      credit: NonZeroU32::new(1_000).unwrap(),
      copy_buffer: NonZeroU32::MIN,
    };
    let (revoking, revocations) = mpsc::unbounded();
    let ticket = Arc::<OnceLock<_>>::default();
    let clock = Clock::new();
    let machine = Connection::new(Arc::clone(&resolved.machine), Arc::new(set), clock.now());
    let adapter = Adapter::new(
      Arc::new(Gate {
        class,
        asked: AtomicUsize::new(0),
        ticket: Arc::clone(&ticket),
      }),
      ByProgram::new(program.clone(), enqueue, at_most, place, running),
      Some(ConnectionId::FIRST),
      peer,
      revocations,
      files,
    );
    let (near, pipe) = Near::new();
    let (trigger, stopped) = shutdown();
    let bell = Arc::new(Bell::default());
    bell.0.store(1, Ordering::Relaxed);
    Self {
      task: Some(Conn::new(
        machine,
        adapter,
        near,
        clock,
        Stop::new(stopped),
        pool.share(),
      )),
      pipe,
      bell,
      ticket,
      revoking,
      _trigger: trigger,
    }
  }

  pub(crate) fn pipe(&self) -> MutexGuard<'_, Pipe> {
    self.pipe.lock().unwrap()
  }

  /// Polls the task if it was woken since the last poll. Answers whether it was.
  pub(crate) fn poll(&mut self) -> bool {
    let Some(task) = &mut self.task else {
      return false;
    };
    if self.bell.0.swap(0, Ordering::Relaxed) == 0 {
      return false;
    }
    let waker = Waker::from(Arc::clone(&self.bell));
    if task.poll(&mut Context::from_waker(&waker)).is_ready() {
      self.task = None;
    }
    true
  }

  /// The ticket of the first question that it asked.
  pub(crate) fn ticket(&self) -> Ticket {
    *self.ticket.get().expect("it has asked who sends a request")
  }

  /// Something for the loop to tell its machine, ahead of what the application answers. Of a
  /// `ticket` that is another connection's it is nothing to the machine.
  pub(crate) fn revoke(&self, ticket: Ticket) {
    let reason = "withdrawn";
    let _ = self.revoking.unbounded_send(Revocation { ticket, reason });
  }

  /// Whether it reads nothing for want of memory.
  pub(crate) fn waits_for_memory(&self) -> bool {
    self.task.as_ref().is_some_and(Conn::waits_for_memory)
  }

  /// Whether the connection is over.
  pub(crate) fn is_over(&self) -> bool {
    self.task.is_none()
  }

  /// Lets everything run that has something to do, while the clock stands still.
  pub(crate) async fn settle(&mut self) {
    let mut quiet = 0;
    while quiet < 5 {
      quiet = if self.poll() { 0 } else { quiet + 1 };
      tokio::task::yield_now().await;
    }
  }
}
