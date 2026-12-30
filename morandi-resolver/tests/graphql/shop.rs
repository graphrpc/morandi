//! A shop by hand, which writes down what it is asked.

use std::{
  collections::HashMap,
  error::Error,
  future::poll_fn,
  pin::Pin,
  sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicUsize, Ordering},
  },
  task::{Context, Poll, Wake, Waker},
};

use morandi_compiler::schema::Schema;
use morandi_parser::graphql::Syntactic;
use morandi_resolver::{
  Answers, Cx, Each, Failure, Level, ObjectAnswers, Resolver, Root, Utf8Bytes, arguments,
  graphql::{Operation, Program, Response},
  lend, level, now, object, pin, read, root,
};

use crate::K;

pub(crate) const SDL: &str = "
  type Query {
    product(id: ID!): Product
    products(ids: [ID!]!): [Product]
    whole(ids: [ID!]!): [Product!]
    slow: Int
    relic: Relic
  }
  type Mutation {
    add(id: ID!): Product
    bump(id: ID!): Product
    slow: Int
  }
  type Product {
    id: ID!
    price: Money!
    picture(size: Int! = 64): String!
    stock: Int
    must: Int!
    fuse: Int
    part: Part!
    among(ids: [ID!]!): Int
    reviews(first: Int! = 2): [Review!]
    total: Int!
    view: Int!
  }
  type Part { safe: Int! stock: Int }
  type Relic { id: ID! }
  type Money { cents: Int! }
  type Review { stars: Int! product: ID! author: Int }
";

pub(crate) struct Money {
  cents: i32,
}

pub(crate) struct Product {
  pub(crate) id: Utf8Bytes,
  price: Money,
}

pub(crate) struct Review {
  stars: i32,
  product: Utf8Bytes,
}

/// A part of the product of this id.
pub(crate) struct Part(Utf8Bytes);

/// A row that panics when it is dropped.
pub(crate) struct Relic;

impl Drop for Relic {
  fn drop(&mut self) {
    panic!("a relic");
  }
}

object! { Money = "Money", Product = "Product", Review = "Review", Relic = "Relic", Part = "Part" }

pub(crate) struct ById {
  id: Utf8Bytes,
}

pub(crate) struct ByIds {
  ids: Vec<Utf8Bytes>,
}

pub(crate) struct Size {
  size: i32,
}

pub(crate) struct First {
  first: i32,
}

arguments!(ById { id: "id" });
arguments!(ByIds { ids: "ids" });
arguments!(Size { size: "size" });
arguments!(First { first: "first" });

/// A door that a resolver waits at until the test opens it.
#[derive(Default)]
struct Door {
  is_open: bool,
  waiting: Vec<Waker>,
}

/// What the shop has written down, and what it is told to do.
#[derive(Default)]
pub(crate) struct Book {
  /// Each call: `reviews(2) of a, b`.
  pub(crate) calls: Vec<String>,
  /// What was told to `report`.
  pub(crate) reports: Vec<String>,
  /// The calls whose futures were dropped before they were done.
  pub(crate) dropped: Vec<&'static str>,
  /// How many products were ever added.
  added: i32,
  doors: HashMap<&'static str, Door>,
}

#[derive(Clone, Default)]
pub(crate) struct Shop {
  book: Arc<Mutex<Book>>,
  begun: Arc<AtomicUsize>,
}

/// Who asks, and what one view of the data shares: how many products were there when it was read
/// first.
#[derive(Clone, Default)]
pub(crate) struct Visitor {
  pub(crate) name: &'static str,
  /// Which `begin` made this view, from 1. It is 0 for who asks.
  view: usize,
  seen: Option<Arc<Mutex<Option<i32>>>>,
}

impl Visitor {
  pub(crate) fn named(name: &'static str) -> Self {
    Self {
      name,
      ..Self::default()
    }
  }
}

/// Notes that a call was dropped before it was done.
struct Noted {
  shop: Shop,
  call: &'static str,
  is_done: bool,
}

impl Drop for Noted {
  fn drop(&mut self) {
    if !self.is_done {
      self.shop.book().dropped.push(self.call);
    }
  }
}

#[derive(Debug)]
pub(crate) struct Torn;

impl core::fmt::Display for Torn {
  fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    f.write_str("the disk at /var/shop is gone")
  }
}

impl Error for Torn {}

impl Resolver for Shop {
  type Context = Visitor;
  type Error = Failure;

  fn begin(&self, visitor: &Visitor) -> Visitor {
    let begun = self.begun.fetch_add(1, Ordering::Relaxed);
    if visitor.name == "a panic" {
      panic!("begin");
    }
    Visitor {
      view: begun + 1,
      seen: Some(Arc::default()),
      ..visitor.clone()
    }
  }

  fn report(&self, _: &Visitor, field: &str, error: &(dyn Error + 'static)) {
    self.book().reports.push(format!("{field}: {error}"));
  }
}

impl Shop {
  pub(crate) fn book(&self) -> MutexGuard<'_, Book> {
    self.book.lock().unwrap_or_else(PoisonError::into_inner)
  }

  pub(crate) fn begun(&self) -> usize {
    self.begun.load(Ordering::Relaxed)
  }

  /// Takes the calls that were written down.
  pub(crate) fn calls(&self) -> Vec<String> {
    core::mem::take(&mut self.book().calls)
  }

  /// Lets those in who wait at `door`, the last one first.
  pub(crate) fn open(&self, door: &'static str) {
    let mut book = self.book();
    let door = book.doors.entry(door).or_default();
    door.is_open = true;
    for waker in door.waiting.drain(..).rev() {
      waker.wake();
    }
  }

  /// Waits at `door`, if the test has put one there.
  async fn pass(&self, door: &'static str) {
    let mut noted = Noted {
      shop: self.clone(),
      call: door,
      is_done: false,
    };
    poll_fn(|cx| {
      let mut book = self.book();
      match book.doors.get_mut(door) {
        Some(door) if !door.is_open => {
          door.waiting.push(cx.waker().clone());
          Poll::Pending
        }
        _ => Poll::Ready(()),
      }
    })
    .await;
    noted.is_done = true;
  }

  /// Puts a door there.
  pub(crate) fn shut(&self, door: &'static str) {
    self.book().doors.insert(door, Door::default());
  }

  fn note(&self, call: String) {
    self.book().calls.push(call);
  }

  /// What the view of `visitor` sees: how many were added when it read first.
  fn total(&self, visitor: &Visitor) -> i32 {
    let now = self.book().added;
    let seen = visitor.seen.as_ref().expect("a view of the data");
    *seen.lock().unwrap().get_or_insert(now)
  }

  async fn product(&self, args: &ById, cx: Cx<'_, Self>) -> Result<Option<Product>, Failure> {
    self.note(format!("product({}) for {}", args.id, cx.context().name));
    self.pass("product").await;
    Ok((*args.id != *"none").then(|| product(&args.id)))
  }

  async fn products(&self, args: &ByIds) -> Result<Vec<Option<Product>>, Failure> {
    self.note(format!("products of {}", args.ids.len()));
    self.pass("products").await;
    let one = |id: &Utf8Bytes| (**id != *"none").then(|| product(id));
    Ok(args.ids.iter().map(one).collect())
  }

  async fn whole(&self, args: &ByIds) -> Result<Vec<Product>, Failure> {
    self.note(format!("whole of {}", args.ids.len()));
    Ok(args.ids.iter().map(|id| product(id)).collect())
  }

  async fn slow(&self) -> Result<i32, Failure> {
    self.note("slow".to_owned());
    self.pass("slow").await;
    Ok(1)
  }

  async fn add(&self, args: &ById, cx: Cx<'_, Self>) -> Result<Option<Product>, Failure> {
    // It looks first, and so takes its view before its own write.
    let before = self.total(cx.context());
    self.note(format!("add({}) behind {before}", args.id));
    self.pass("add").await;
    self.book().added += 1;
    Ok(Some(product(&args.id)))
  }

  /// The same as `add`, at once.
  fn bump(&self, id: &Utf8Bytes, visitor: &Visitor) -> Product {
    let before = self.total(visitor);
    self.note(format!("bump({id}) behind {before}"));
    self.book().added += 1;
    product(id)
  }

  fn picture(&self, product: &Product, args: &Size) -> Result<Utf8Bytes, Failure> {
    match &*product.id {
      "bomb" => panic!("a picture"),
      "torn" => Err(Failure::internal(Torn)),
      id => Ok(format!("/{id}/{}", args.size).into()),
    }
  }

  async fn stock(&self, products: Level<'_, Product>) -> Result<Each<Option<i32>>, Failure> {
    self.note(format!("stock of {}", ids(products)));
    if products.iter().any(|product| *product.id == *"bomb") {
      panic!("a stock");
    }
    if products.iter().any(|product| *product.id == *"torn") {
      return Err(Failure::internal(Torn));
    }
    self.pass("stock").await;
    Ok(products.map(|product| i32::try_from(product.id.len()).ok()))
  }

  /// Fails for each product with the id `bad`.
  async fn must(&self, products: Level<'_, Product>) -> Result<Each<i32>, Failure> {
    self.note(format!("must of {}", ids(products)));
    self.pass("must").await;
    Ok(products.try_map(|product| match &*product.id {
      "bad" => Err(Failure::new("nobody knows this product").with_code("NOT_FOUND")),
      _ => Ok(1),
    }))
  }

  async fn part(&self, products: Level<'_, Product>) -> Result<Each<Part>, Failure> {
    self.note(format!("part of {}", ids(products)));
    Ok(products.map(|product| Part(product.id.clone())))
  }

  async fn among(&self, products: Level<'_, Product>, args: &ByIds) -> Result<Each<i32>, Failure> {
    self.note(format!("among {} for {}", args.ids.len(), ids(products)));
    Ok(products.map(|_| 1))
  }

  async fn stock_of_parts(&self, parts: Level<'_, Part>) -> Result<Each<i32>, Failure> {
    self.note(format!("stock of {} parts", parts.len()));
    Ok(parts.map(|_| 1))
  }

  /// Waits, and holds what panics when it is dropped.
  async fn fuse(&self, products: Level<'_, Product>) -> Result<Each<Option<i32>>, Failure> {
    self.note(format!("fuse of {}", ids(products)));
    let relic = Relic;
    self.pass("fuse").await;
    core::mem::forget(relic);
    Ok(products.map(|_| None))
  }

  async fn reviews(
    &self,
    products: Level<'_, Product>,
    args: &First,
  ) -> Result<Each<Vec<Review>>, Failure> {
    self.note(format!("reviews({}) of {}", args.first, ids(products)));
    self.pass("reviews").await;
    Ok(products.map(|product| {
      let review = |stars| Review {
        stars,
        product: product.id.clone(),
      };
      (0..args.first).map(review).collect()
    }))
  }

  async fn author(&self, reviews: Level<'_, Review>) -> Result<Each<i32>, Failure> {
    self.note(format!("author of {}", reviews.len()));
    Ok(reviews.map(|_| 1))
  }

  async fn total_of(
    &self,
    products: Level<'_, Product>,
    cx: Cx<'_, Self>,
  ) -> Result<Each<i32>, Failure> {
    let total = self.total(cx.context());
    self.note(format!("total of {}", ids(products)));
    Ok(products.map(|_| total))
  }

  /// In which view it is asked. `total` cannot say so: it counts when a view is read first.
  async fn view_of(
    &self,
    products: Level<'_, Product>,
    cx: Cx<'_, Self>,
  ) -> Result<Each<i32>, Failure> {
    self.note(format!("view of {}", ids(products)));
    let view = i32::try_from(cx.context().view).unwrap();
    Ok(products.map(|_| view))
  }
}

fn ids(products: Level<'_, Product>) -> String {
  let ids: Vec<&str> = products.iter().map(|product| &*product.id).collect();
  match ids.len() {
    0..=6 => ids.join(", "),
    many => many.to_string(),
  }
}

pub(crate) fn product(id: &str) -> Product {
  Product {
    id: Utf8Bytes::copy_from_str(id),
    price: Money { cents: 250 },
  }
}

pub(crate) fn answers() -> [ObjectAnswers<Shop, K>; 7] {
  [
    object(
      "Query",
      [
        (
          "product",
          root(|shop: &Shop, args: &ById, cx| pin(shop.product(args, cx))),
        ),
        (
          "products",
          root(|shop: &Shop, args: &ByIds, _| pin(shop.products(args))),
        ),
        (
          "whole",
          root(|shop: &Shop, args: &ByIds, _| pin(shop.whole(args))),
        ),
        ("slow", root(|shop: &Shop, _: &(), _| pin(shop.slow()))),
        (
          "relic",
          root(|_: &Shop, _: &(), _| pin(async { Ok::<_, Failure>(Some(Relic)) })),
        ),
      ],
    ),
    object("Relic", [("id", read(|_: &Relic| 1))]),
    object(
      "Part",
      [
        (
          "safe",
          now(|_: &Shop, part: &Part, _: &(), _| match &*part.0 {
            "torn" => Err(Failure::new("it is not safe")),
            _ => Ok(1),
          }),
        ),
        (
          "stock",
          level(|shop: &Shop, parts, _: &(), _| pin(shop.stock_of_parts(parts))),
        ),
      ],
    ),
    object(
      "Mutation",
      [
        (
          "add",
          root(|shop: &Shop, args: &ById, cx| pin(shop.add(args, cx))),
        ),
        (
          "bump",
          now(|shop: &Shop, _: &Root, args: &ById, cx: Cx<'_, Shop>| {
            Ok::<_, Failure>(Some(shop.bump(&args.id, cx.context())))
          }),
        ),
        ("slow", root(|shop: &Shop, _: &(), _| pin(shop.slow()))),
      ],
    ),
    object(
      "Product",
      [
        ("id", read(|product: &Product| product.id.clone())),
        ("price", lend(|product: &Product| &product.price)),
        (
          "picture",
          now(|shop: &Shop, product: &Product, args: &Size, _| shop.picture(product, args)),
        ),
        (
          "stock",
          level(|shop: &Shop, products, _: &(), _| pin(shop.stock(products))),
        ),
        (
          "must",
          level(|shop: &Shop, products, _: &(), _| pin(shop.must(products))),
        ),
        (
          "part",
          level(|shop: &Shop, products, _: &(), _| pin(shop.part(products))),
        ),
        (
          "among",
          level(|shop: &Shop, products, args: &ByIds, _| pin(shop.among(products, args))),
        ),
        (
          "fuse",
          level(|shop: &Shop, products, _: &(), _| pin(shop.fuse(products))),
        ),
        (
          "reviews",
          level(|shop: &Shop, products, args: &First, _| pin(shop.reviews(products, args))),
        ),
        (
          "total",
          level(|shop: &Shop, products, _: &(), cx| pin(shop.total_of(products, cx))),
        ),
        (
          "view",
          level(|shop: &Shop, products, _: &(), cx| pin(shop.view_of(products, cx))),
        ),
      ],
    ),
    object("Money", [("cents", read(|money: &Money| money.cents))]),
    object(
      "Review",
      [
        ("stars", read(|review: &Review| review.stars)),
        ("product", read(|review: &Review| review.product.clone())),
        (
          "author",
          level(|shop: &Shop, reviews, _: &(), _| pin(shop.author(reviews))),
        ),
      ],
    ),
  ]
}

pub(crate) fn schema(sdl: &str) -> Arc<Schema> {
  let parsed = Syntactic::new().type_system_document(sdl, &mut ());
  let schema = Schema::build(parsed.expect("the schema parses").document());
  Arc::new(schema.expect("the schema is one"))
}

/// The shop, and the program over it.
pub(crate) fn open() -> (Shop, Program<Shop, K>) {
  let shop = Shop::default();
  let table = answers().into_iter().collect::<Answers<_, _>>();
  let table = table.check(&schema(SDL)).unwrap();
  (shop.clone(), Program::new(table, shop))
}

/// Counts how often it was woken.
#[derive(Default)]
pub(crate) struct Bell(AtomicUsize);

impl Bell {
  /// Whether it was rung since this was asked last.
  pub(crate) fn rung(&self) -> bool {
    self.0.swap(0, Ordering::Relaxed) > 0
  }
}

impl Wake for Bell {
  fn wake(self: Arc<Self>) {
    self.0.fetch_add(1, Ordering::Relaxed);
  }
}

/// An operation that is polled by hand.
pub(crate) struct Running {
  operation: Operation<Shop, K>,
  bell: Arc<Bell>,
  heard: usize,
}

impl Running {
  pub(crate) fn new(operation: Operation<Shop, K>) -> Self {
    Self {
      operation,
      bell: Arc::default(),
      heard: 0,
    }
  }

  /// Polls it until it waits for something else than itself.
  pub(crate) fn poll(&mut self) -> Poll<Response> {
    loop {
      if let Poll::Ready(response) = self.once() {
        return Poll::Ready(response);
      }
      if !self.was_woken() {
        return Poll::Pending;
      }
    }
  }

  #[allow(dead_code, reason = "the rows of one kind of program take it")]
  pub(crate) fn into_operation(self) -> Operation<Shop, K> {
    self.operation
  }

  /// Polls it once.
  pub(crate) fn once(&mut self) -> Poll<Response> {
    let waker = Waker::from(Arc::clone(&self.bell));
    Pin::new(&mut self.operation).poll(&mut Context::from_waker(&waker))
  }

  /// Whether it was woken since this was asked last.
  pub(crate) fn was_woken(&mut self) -> bool {
    let rung = self.bell.0.load(Ordering::Relaxed);
    core::mem::replace(&mut self.heard, rung) != rung
  }
}

/// The operation in which ann asks `query`.
pub(crate) fn asked(program: &Program<Shop, K>, query: &str) -> Operation<Shop, K> {
  let document = program.prepare(query).expect("the query is valid");
  document.call(Visitor::named("ann"))
}

/// The response to `query`, where nothing waits for the test.
pub(crate) fn told(program: &Program<Shop, K>, query: &str) -> String {
  told_by(asked(program, query))
}

pub(crate) fn told_by(operation: Operation<Shop, K>) -> String {
  match Running::new(operation).poll() {
    Poll::Ready(response) => response.into_string(),
    Poll::Pending => panic!("it waits for something"),
  }
}
