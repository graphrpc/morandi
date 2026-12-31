//! A shop whose resolvers are typed by its schema, in each kind of program.
//!
//! `schema/shop.graphql` is the schema for `shared` and `local`, and `blocking/shop.graphql` is
//! the same schema with `@blocking` in place of `@async` for `blocking` (which has no futures).
//! `build.rs` writes the types and the traits of each: for a program whose calls move between
//! threads, for one that stays on its thread, and for one that has no futures. Each module has the
//! shop that implements them.

pub mod blocking;
pub mod db;
pub mod local;
#[cfg(doctest)]
mod refusals;
pub mod shared;

use std::sync::Arc;

use morandi_parser::graphql::Syntactic;
use morandi_resolver::graphql::Schema;

/// The schema that `text` is.
///
/// # Panics
///
/// If `text` is no schema, which a text that the build wrote never is.
pub fn schema(text: &str) -> Arc<Schema> {
  let parsed = Syntactic::new()
    .type_system_document(text, &mut ())
    .expect("the build wrote GraphQL");
  Arc::new(Schema::build(parsed.document()).expect("the build checked it"))
}
