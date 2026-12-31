//! A shop whose table is written by hand.

use std::{
  collections::HashMap,
  net::SocketAddr,
  num::NonZeroU32,
  sync::{Arc, Mutex, MutexGuard, mpsc},
  time::{Duration, Instant},
};

use futures_channel::oneshot;
use futures_util::{StreamExt as _, stream};
use morandi_reactor::{
  AuthInput, AuthRequest, Authorized, Body, BoxFuture, Bytes, Challenge, ConnectionId, Denial,
  Download, DownloadError, DownloadSource, Event, Expiry, PullSource, Representation,
  ResponseHeaders, ServerEvent, Ticket, UploadError, UploadHandle,
  resolver::{FileRequest, Site},
};
use morandi_resolver::{
  Answers, Cx, Each, Failure, Level, Resolver, Root, Source, arguments, blocking, blocking_source,
  graphql::{Program, schema},
  input, level, object, pin, read, root, source,
};

const SDL: &str = "
  scalar Upload
  input Picture { name: String! file: Upload! }
  type Query { products: [Product!]! who: String! waits: Int! blocks: Int! naps: Int! }
  type Product { id: ID! reviews(first: Int! = 2): [Review!]! weight: Int! }
  type Review { stars: Int! }
  type Mutation {
    login(name: String!): String!
    store(files: [Upload!]!): [Int!]!
    picture(of: Picture!): String!
    waits: Int!
  }
  type Subscription { ticks(to: Int!): Int! waits: Int! flood: Int! ebb: Int! }
";

struct Product {
  id: i32,
}

struct Review {
  stars: i32,
}

object! { Product = "Product", Review = "Review" }

struct First {
  first: i32,
}
struct Named {
  name: String,
}
struct Files {
  files: Vec<UploadHandle>,
}
struct Picture {
  name: String,
  file: UploadHandle,
}
struct OfPicture {
  of: Picture,
}
struct To {
  to: i32,
}

arguments!(First { first: "first" });
arguments!(Named { name: "name" });
arguments!(Files { files: "files" });
arguments!(OfPicture { of: "of" });
arguments!(To { to: "to" });
input! { Picture = "Picture" { name: "name", file: "file" } }

/// Who asks.
#[derive(Clone)]
pub struct Visitor {
  name: String,
}

#[derive(Default)]
struct Book {
  /// What has happened, in its order.
  notes: Vec<String>,
  /// What waits until the row says so.
  gates: HashMap<&'static str, oneshot::Sender<()>>,
  /// The last question who asks.
  asked: Option<(ConnectionId, Ticket)>,
  /// Closes once the flood is over.
  flood: Option<mpsc::Receiver<()>>,
  /// How many threads take a nap, and how many did at once.
  naps: (usize, usize),
}

/// A clone is the same one.
#[derive(Clone, Default)]
pub struct Shop(Arc<Mutex<Book>>);

/// Notes that something was dropped.
struct Life(Shop, &'static str);

impl Drop for Life {
  fn drop(&mut self) {
    self.0.note(format!("{} is gone", self.1));
  }
}

impl Shop {
  fn book(&self) -> MutexGuard<'_, Book> {
    self.0.lock().unwrap()
  }

  fn note(&self, note: impl Into<String>) {
    self.book().notes.push(note.into());
  }

  /// Waits until `note` was made, and forgets all up to it.
  pub fn sees(&self, note: &str) {
    let begun = Instant::now();
    loop {
      let mut book = self.book();
      if let Some(at) = book.notes.iter().position(|made| made == note) {
        book.notes.drain(..=at);
        return;
      }
      let is_late = begun.elapsed() > Duration::from_secs(20);
      let notes = book.notes.clone();
      drop(book);
      assert!(!is_late, "no {note:?} in {notes:?}");
      std::thread::sleep(Duration::from_millis(2));
    }
  }

  pub fn has_noted(&self, note: &str) -> bool {
    self.book().notes.iter().any(|made| made == note)
  }

  /// Lets go on what waits at `gate`.
  pub fn opens(&self, gate: &str) {
    let opens = self
      .book()
      .gates
      .remove(gate)
      .expect("somebody waits there");
    let _ = opens.send(());
  }

  /// How many threads were asleep at once.
  pub fn most_naps(&self) -> usize {
    self.book().naps.1
  }

  fn nap(&self) -> i32 {
    {
      let mut book = self.book();
      let (now, most) = book.naps;
      book.naps = (now + 1, most.max(now + 1));
    }
    std::thread::sleep(Duration::from_millis(5));
    self.book().naps.0 -= 1;
    7
  }

  /// One event after another, on a thread, and something that is held until they are over.
  fn flood(&self) -> impl Iterator<Item = Result<i32, Failure>> + Send + use<> {
    let (holds, closes) = mpsc::channel();
    self.book().flood = Some(closes);
    (0..).map(move |at| {
      let _holds = &holds;
      std::thread::sleep(Duration::from_millis(2));
      Ok(at)
    })
  }

  /// No event, and an end when the flood is over.
  fn ebb(&self) -> impl Iterator<Item = Result<i32, Failure>> + Send + use<> {
    let (shop, flood) = (self.clone(), self.book().flood.take());
    std::iter::from_fn(move || {
      shop.note("the ebb waits");
      let _ = flood.as_ref().map(mpsc::Receiver::recv);
      shop.note("the ebb is over");
      None
    })
  }

  /// Whom the last question was about.
  pub fn asked(&self) -> (ConnectionId, Ticket) {
    self.book().asked.expect("somebody has asked for something")
  }

  /// Waits at `gate`. It is noted when this is dropped.
  async fn waits(&self, gate: &'static str) -> i32 {
    let _life = Life(self.clone(), gate);
    let (opens, opened) = oneshot::channel();
    self.book().gates.insert(gate, opens);
    self.note(format!("{gate} waits"));
    let _ = opened.await;
    self.note(format!("{gate} goes on"));
    7
  }

  async fn reviews(
    &self,
    products: Level<'_, Product>,
    first: i32,
  ) -> Result<Each<Vec<Review>>, Failure> {
    self.note(format!("reviews of {}", products.len()));
    let reviews = |product: &Product| {
      let stars = (0..first).map(|at| product.id + at);
      stars.map(|stars| Review { stars }).collect()
    };
    Ok(products.map(reviews))
  }

  async fn login(&self, name: &str, cx: Cx<'_, Self>) -> Result<String, Failure> {
    let headers = cx.part::<ResponseHeaders>();
    let headers = headers.ok_or_else(|| Failure::new("sign in with a plain request"))?;
    let cookie = format!("visitor={name}");
    headers
      .append("Set-Cookie", &cookie)
      .map_err(Failure::internal)?;
    Ok(name.to_owned())
  }

  /// The octets of `file`, read to its end.
  async fn read(&self, file: &UploadHandle) -> Result<Vec<u8>, UploadError> {
    let mut file = file.attach()?;
    let mut all = Vec::new();
    while let Some(octets) = file.next().await {
      all.extend_from_slice(&octets?);
    }
    Ok(all)
  }

  async fn store(&self, files: &[UploadHandle]) -> Result<Vec<i32>, Failure> {
    let mut lengths = Vec::new();
    for file in files {
      let octets = self.read(file).await.map_err(Failure::internal)?;
      lengths.push(i32::try_from(octets.len()).unwrap());
    }
    Ok(lengths)
  }

  async fn picture(&self, of: &Picture) -> Result<String, Failure> {
    let octets = self.read(&of.file).await.map_err(Failure::internal)?;
    Ok(format!("{}: {}", of.name, String::from_utf8_lossy(&octets)))
  }

  async fn ticks(&self, to: i32) -> Result<Source<i32>, Failure> {
    Ok(stream::iter(1..=to).map(Ok).boxed())
  }

  async fn events_that_wait(&self) -> Result<Source<i32>, Failure> {
    let shop = self.clone();
    let events = stream::once(async move { Ok(shop.waits("a source").await) });
    Ok(events.boxed())
  }
}

impl Resolver for Shop {
  type Context = Visitor;
  type Error = Failure;
}

/// Octets out of nothing.
struct Text(&'static [u8]);

impl PullSource for Text {
  fn read(&mut self, offset: u64, max: NonZeroU32) -> BoxFuture<'_, std::io::Result<Bytes>> {
    let from = usize::try_from(offset).unwrap();
    let to = self.0.len().min(from + usize::try_from(max.get()).unwrap());
    Box::pin(async move { Ok(Bytes::from_static(&self.0[from..to])) })
  }
}

impl Site for Shop {
  async fn authenticate(&self, request: AuthRequest) -> Result<Authorized<Visitor>, Denial> {
    self.book().asked = Some((request.connection, request.ticket));
    let credential = match request.input {
      AuthInput::Http { credential, .. } | AuthInput::WsInit { credential, .. } => credential,
      _ => return Err(Denial::Forbidden),
    };
    let name = match credential.as_deref() {
      Some(b"Bearer nobody") => return Err(Denial::Forbidden),
      Some(b"Bearer old") => {
        let expiry = Expiry::new(1, Challenge::new(b"Bearer").unwrap());
        let name = "somebody".to_owned();
        return Ok(Authorized::new(Visitor { name }).with_expiry(expiry));
      }
      Some(name) => String::from_utf8_lossy(name).into_owned(),
      None => "a visitor".to_owned(),
    };
    Ok(Authorized::new(Visitor { name }))
  }

  async fn open_download(
    &self,
    visitor: &Visitor,
    file: FileRequest,
  ) -> Result<Download, DownloadError> {
    self.note(format!("{} opens {}", visitor.name, file.target));
    // A link can be signed, and a log is no place for that.
    let printed = format!("{file:?}");
    assert!(!printed.contains("secret"), "{printed}");
    if file.target.split('?').next() != Some("a.txt") {
      return Err(DownloadError::NotFound);
    }
    let text = Text(b"hello");
    let body = Body::pull(Some(5));
    let representation = Representation::new("text/plain", body);
    Ok(Download::new(
      representation,
      DownloadSource::Pull(Box::new(text)),
    ))
  }

  fn share_key(&self, visitor: &Visitor, peer: SocketAddr) -> Vec<u8> {
    self.note(format!("{} is of {}", visitor.name, peer.ip()));
    visitor.name.clone().into_bytes()
  }

  fn event(&self, event: ServerEvent<'_>) {
    match event {
      ServerEvent::Connection {
        event: Event::WaitsForMemory,
        ..
      } => self.note("somebody waits for memory"),
      ServerEvent::Closed { .. } => self.note("a connection is over"),
      _ => {}
    }
  }
}

/// One that writes what it must, and no more.
pub struct Plain;

impl Resolver for Plain {
  type Context = ();
  type Error = Failure;
}

impl Site for Plain {
  async fn authenticate(&self, _: AuthRequest) -> Result<Authorized<()>, Denial> {
    Ok(Authorized::new(()))
  }
}

/// The program that `shop` answers.
pub fn program(shop: Shop) -> Program<Shop> {
  let query = object(
    "Query",
    [
      (
        "products",
        read(|_: &Root| vec![Product { id: 1 }, Product { id: 2 }]),
      ),
      (
        "who",
        root(|_: &Shop, _: &(), cx: Cx<'_, Shop>| {
          let name = cx.context().name.clone();
          pin(async move { Ok::<_, Failure>(name) })
        }),
      ),
      (
        "waits",
        root(|shop: &Shop, _: &(), _| {
          pin(async move { Ok::<_, Failure>(shop.waits("a query").await) })
        }),
      ),
      (
        "blocks",
        blocking(|shop: &Shop, roots: Level<'_, Root>, _: &(), _| {
          let seven = smol::block_on(shop.waits("a thread"));
          Ok::<_, Failure>(roots.map(|_| seven))
        }),
      ),
      (
        "naps",
        blocking(|shop: &Shop, roots: Level<'_, Root>, _: &(), _| {
          let seven = shop.nap();
          Ok::<_, Failure>(roots.map(|_| seven))
        }),
      ),
    ],
  );
  let product = object(
    "Product",
    [
      ("id", read(|product: &Product| product.id.to_string())),
      (
        "reviews",
        level(|shop: &Shop, products, args: &First, _| pin(shop.reviews(products, args.first))),
      ),
      (
        "weight",
        blocking(|shop: &Shop, products: Level<'_, Product>, _: &(), _| {
          shop.note(format!("weight of {}", products.len()));
          Ok::<_, Failure>(products.map(|product| product.id * 100))
        }),
      ),
    ],
  );
  let review = object("Review", [("stars", read(|review: &Review| review.stars))]);
  let mutation = object(
    "Mutation",
    [
      (
        "login",
        root(|shop: &Shop, args: &Named, cx| pin(shop.login(&args.name, cx))),
      ),
      (
        "store",
        root(|shop: &Shop, args: &Files, _| pin(shop.store(&args.files))),
      ),
      (
        "picture",
        root(|shop: &Shop, args: &OfPicture, _| pin(shop.picture(&args.of))),
      ),
      (
        "waits",
        root(|shop: &Shop, _: &(), _| {
          pin(async move { Ok::<_, Failure>(shop.waits("a mutation").await) })
        }),
      ),
    ],
  );
  let subscription = object(
    "Subscription",
    [
      (
        "ticks",
        source(|shop: &Shop, args: &To, _| pin(shop.ticks(args.to))),
      ),
      (
        "waits",
        source(|shop: &Shop, _: &(), _| pin(shop.events_that_wait())),
      ),
      (
        "flood",
        blocking_source(|shop: &Shop, _: &(), _| Ok::<_, Failure>(shop.flood())),
      ),
      (
        "ebb",
        blocking_source(|shop: &Shop, _: &(), _| Ok::<_, Failure>(shop.ebb())),
      ),
    ],
  );
  let answers = [query, product, review, mutation, subscription];
  let answers: Answers<Shop> = answers.into_iter().collect();
  let table = answers.check(&schema(SDL).unwrap()).unwrap();
  Program::new(table, shop)
}
