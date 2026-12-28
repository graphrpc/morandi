//! What the shops read: rows that are lent out, and errors that borrow from the database.

// No released compiler takes `impl Iterator<Item = &str>` without a name for its lifetime.
#![allow(single_use_lifetimes)]

use std::{future::poll_fn, task::Poll};

use morandi_resolver::{Failure, Input, Kind, Lent, Output, Type, Value, Written};

/// The number of a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day(pub i32);

impl<K: Kind> Input<K> for Day {
  fn describe() -> Type {
    Type::Named("Day")
  }

  fn read(written: &Written<K>) -> Result<Self, Failure> {
    i32::read(written).map(Self)
  }
}

impl<K: Kind> Output<K> for Day {
  fn describe() -> Type {
    Type::Named("Day")
  }

  fn view(day: Lent<'_, Self, K>) -> Value<K> {
    day.get().into_value()
  }

  fn into_value(self) -> Value<K> {
    Value::Int(self.0.into())
  }
}

/// A product as it is stored.
#[derive(Clone, Debug)]
pub struct Row {
  /// Its key.
  pub id: String,
  /// Its name.
  pub name: String,
  /// Its price in cents.
  pub cents: i32,
  /// Since when it is sold.
  pub added: Day,
}

/// A review as it is stored: of which product, its number, and how many stars.
#[derive(Clone, Copy, Debug)]
pub struct Stars<'d> {
  /// The product.
  pub product: &'d str,
  /// Its number.
  pub number: i32,
  /// The stars.
  pub stars: i32,
}

/// What goes wrong in the database. It borrows the name of the table from it.
#[derive(Debug)]
pub struct DbError<'d> {
  /// The table.
  pub table: &'d str,
}

/// A database whose every answer comes at the second poll.
#[derive(Debug)]
pub struct Db {
  products: Vec<Row>,
  table: String,
}

impl Default for Db {
  fn default() -> Self {
    let row = |id: &str, name: &str, cents, added| Row {
      id: id.to_owned(),
      name: name.to_owned(),
      cents,
      added: Day(added),
    };
    Self {
      products: vec![row("1", "tea", 250, 3), row("2", "teapot", 1900, 7)],
      table: String::from("products"),
    }
  }
}

/// Is not ready the first time.
pub async fn turn() {
  let mut is_first = true;
  poll_fn(|cx| {
    if core::mem::take(&mut is_first) {
      cx.waker().wake_by_ref();
      return Poll::Pending;
    }
    Poll::Ready(())
  })
  .await;
}

impl Db {
  /// How many products are sold since `day`, or at all.
  pub fn count(&self, since: Option<Day>) -> i32 {
    let new = self
      .products
      .iter()
      .filter(|row| since.is_none_or(|day| row.added >= day));
    i32::try_from(new.count()).unwrap_or(i32::MAX)
  }

  /// The product of this key, at once. The key `torn` cannot be read.
  pub fn row<'d>(&'d self, id: &str) -> Result<Option<&'d Row>, DbError<'d>> {
    if id == "torn" {
      return Err(DbError { table: &self.table });
    }
    Ok(self.products.iter().find(|row| row.id == id))
  }

  /// The product of this key.
  pub async fn product<'d>(&'d self, id: &str) -> Result<Option<&'d Row>, DbError<'d>> {
    turn().await;
    self.row(id)
  }

  /// The products whose name has these words in it.
  pub async fn search<'d>(&'d self, words: &str, first: i32) -> Result<Vec<&'d Row>, DbError<'d>> {
    turn().await;
    Ok(self.found(words, first))
  }

  /// The same, at once.
  pub fn found(&self, words: &str, first: i32) -> Vec<&Row> {
    let found = self.products.iter().filter(|row| row.name.contains(words));
    found.take(usize::try_from(first).unwrap_or(0)).collect()
  }

  /// The reviews of all these products: as many of each as its key says, and `first` at most.
  pub async fn reviews<'d, 'k>(
    &'d self,
    ids: impl Iterator<Item = &'k str>,
    first: i32,
  ) -> Result<Vec<Stars<'d>>, DbError<'d>> {
    turn().await;
    self.reviews_of(ids, first)
  }

  /// The same, at once.
  pub fn reviews_of<'d, 'k>(
    &'d self,
    ids: impl Iterator<Item = &'k str>,
    first: i32,
  ) -> Result<Vec<Stars<'d>>, DbError<'d>> {
    let mut found = Vec::new();
    for id in ids {
      if let Some(row) = self.row(id)? {
        let count = row.id.parse().unwrap_or(0).min(first);
        found.extend((0..count).map(|number| Stars {
          product: &row.id,
          number,
          stars: 5 - number,
        }));
      }
    }
    Ok(found)
  }

  /// Writes an error down.
  pub async fn log(&self, error: &DbError<'_>) {
    turn().await;
    assert!(!error.table.is_empty());
  }
}
