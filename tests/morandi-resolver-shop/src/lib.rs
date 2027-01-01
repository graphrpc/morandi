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
