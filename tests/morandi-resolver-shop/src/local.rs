//! A shop whose calls stay on their thread. Its signatures are those of the shared one, but for a source's.
//! What it holds differs: an `Rc`, and no lock.

use std::{cell::RefCell, rc::Rc};

use futures_util::{StreamExt as _, stream};
use morandi_resolver::{
  Cx, Each, Failure, Level, Local, Presence, Resolver, Source, Utf8Bytes, graphql::Program,
};

use crate::db::{Db, DbError, Row};

morandi_resolver::schema!(pub mod shop = "local.rs");
use shop::*;

pub use shop::SDL;

/// Who asks.
#[derive(Clone, Debug)]
pub struct Visitor {
  /// Its name.
  pub name: Rc<str>,
}

/// The shop. A clone is the same one.
#[derive(Clone, Debug, Default)]
pub struct Shop {
  db: Rc<Db>,
  calls: Rc<RefCell<Vec<String>>>,
}

/// What goes wrong here.
#[derive(Debug)]
pub enum Problem {
  /// The database.
  Db(String),
  /// Nobody knows this product.
  NoSuchProduct,
}

impl From<DbError<'_>> for Problem {
  fn from(error: DbError<'_>) -> Self {
    Self::Db(format!("the table `{}` is torn", error.table))
  }
}

impl From<Problem> for Failure {
  fn from(problem: Problem) -> Self {
    match problem {
      Problem::Db(error) => Self::internal(error),
      Problem::NoSuchProduct => Self::new("there is no such product").with_code("NOT_FOUND"),
    }
  }
}

fn product(row: &Row) -> Product {
  let price = Money::new(row.cents, Currency::Eur);
  Product::new(&row.id, &row.name, price, row.added)
}

impl Shop {
  /// The calls so far, which it forgets.
  pub fn calls(&self) -> Vec<String> {
    self.calls.take()
  }

  fn note(&self, call: String) {
    self.calls.borrow_mut().push(call);
  }
}

impl Resolver for Shop {
  type Context = Visitor;
  type Error = Problem;

  fn report(&self, _: &Visitor, field: &str, error: &(dyn core::error::Error + 'static)) {
    self.note(format!("{field}: {error}"));
  }
}

impl QueryResolver for Shop {
  // The error borrows from the database, and lives while something else is awaited.
  async fn product(
    &self,
    args: &QueryProductArgs,
    _: ProductCx<'_, Self>,
  ) -> Result<Option<Product>, Problem> {
    match self.db.product(args.id()).await {
      Ok(row) => Ok(row.map(product)),
      Err(error) => {
        self.db.log(&error).await;
        Err(error.into())
      }
    }
  }

  async fn search(
    &self,
    args: &QuerySearchArgs,
    cx: FoundCx<'_, Self>,
  ) -> Result<Vec<Found>, Problem> {
    let rows = self.db.search(args.words(), args.first()).await?;
    let found = rows.into_iter().map(product).map(Found::Product);
    let who = &*cx.context().name;
    let visitor = who
      .contains(args.words())
      .then(|| Found::Customer(Customer::new("0", who)));
    Ok(found.chain(visitor).collect())
  }

  async fn find(
    &self,
    args: &QueryFindArgs,
    _: ProductCx<'_, Self>,
  ) -> Result<Option<Product>, Problem> {
    Ok(match args.by() {
      ProductBy::Id(id) => self.db.product(id).await?.map(product),
      ProductBy::Name(name) => self
        .db
        .search(name, 1)
        .await?
        .first()
        .map(|row| product(row)),
    })
  }

  async fn node(
    &self,
    args: &QueryNodeArgs,
    _: NodeCx<'_, Self>,
  ) -> Result<Option<NodeValue>, Problem> {
    Ok(
      self
        .db
        .product(args.id())
        .await?
        .map(product)
        .map(NodeValue::Product),
    )
  }

  fn products(&self, args: &QueryProductsArgs, _: Cx<'_, Self>) -> Result<i32, Problem> {
    Ok(self.db.count(args.since().copied()))
  }
}

impl MutationResolver for Shop {
  async fn add_review(
    &self,
    args: &MutationAddReviewArgs,
    _: ReviewCx<'_, Self>,
  ) -> Result<Review, Problem> {
    let new = args.review();
    self
      .db
      .product(new.product())
      .await?
      .ok_or(Problem::NoSuchProduct)?;
    let mut review = Review::new("1-9", new.stars(), "0");
    if let Some(said) = new.text() {
      review.set_text(said);
    }
    Ok(review)
  }

  async fn change(
    &self,
    args: &MutationChangeArgs,
    _: ProductCx<'_, Self>,
  ) -> Result<Option<Product>, Problem> {
    let note = match args.to().note() {
      Presence::Absent => "absent",
      Presence::Null => "null",
      Presence::Value(note) => note,
    };
    self.note(format!("note {note}"));
    let row = self.db.product(args.id()).await?;
    Ok(row.map(|row| {
      let mut product = product(row);
      if let Some(name) = args.to().name() {
        product.set_name(name);
      }
      product
    }))
  }
}

impl SubscriptionResolver for Shop {
  async fn prices(
    &self,
    args: &SubscriptionPricesArgs,
    _: ProductCx<'_, Self>,
  ) -> Result<Source<Product, Problem, Local>, Problem> {
    let row = self
      .db
      .product(args.product())
      .await?
      .ok_or(Problem::NoSuchProduct)?;
    let product = product(row);
    let prices = (1..=args.to()).map(move |cents| {
      let price = Money::new(cents, Currency::Nzd);
      let (id, name) = (product.id(), product.name());
      Ok(Product::new(id, name, price, *product.added()))
    });
    Ok(stream::iter(prices).boxed_local())
  }

  fn count(
    &self,
    args: &SubscriptionCountArgs,
    _: Cx<'_, Self>,
  ) -> Result<Source<i32, Problem, Local>, Problem> {
    let count = (1..=args.to()).map(|at| match at {
      3 => Err(Problem::NoSuchProduct),
      at => Ok(at),
    });
    Ok(stream::iter(count).boxed_local())
  }
}

impl ProductResolver for Shop {
  fn picture(
    &self,
    product: &Product,
    args: &ProductPictureArgs,
    _: Cx<'_, Self>,
  ) -> Result<Utf8Bytes, Problem> {
    Ok(format!("/{}/{}.png", product.id(), args.size()).into())
  }

  // The keys are borrowed from the parents, and the rows from the database.
  async fn reviews(
    &self,
    products: Level<'_, Product>,
    args: &ProductReviewsArgs,
    _: ReviewCx<'_, Self>,
  ) -> Result<Each<Vec<Review>>, Problem> {
    self.note(format!("reviews of {}", products.len()));
    let found = self
      .db
      .reviews(products.iter().map(Product::id), args.first())
      .await?;
    Ok(products.map(|product| {
      let own = found.iter().filter(|one| one.product == product.id());
      own
        .map(|one| {
          let id = format!("{}-{}", one.product, one.number);
          Review::new(id, one.stars, "0")
        })
        .collect()
    }))
  }
}

impl ReviewResolver for Shop {
  async fn author(
    &self,
    reviews: Level<'_, Review>,
    cx: CustomerCx<'_, Self>,
  ) -> Result<Each<Option<Customer>>, Problem> {
    self.note(format!("author of {}", reviews.len()));
    // It is no `Send`, and lives while the level is awaited.
    let who = Rc::clone(&cx.context().name);
    let who = &*who;
    let one = async |review: &Review| {
      crate::db::turn().await;
      Ok::<_, Problem>((review.author_id() == "0").then(|| Customer::new("0", who)))
    };
    Ok(reviews.map(one).join().await)
  }
}

/// A [`Shop`], and the program that it answers.
pub fn program() -> (Shop, Program<Shop, Local>) {
  let shop = Shop::default();
  let program = shop::graphql(shop.clone()).expect("the build wrote all of it");
  (shop, program)
}
