//! What the code that `morandi-codegen` writes for a client stands on.
//!
//! - [`Operation`]: a query, a mutation or a subscription as a type, with its text and its variables.
//! - [`Request`] and [`Response`]: what goes to a GraphQL server and what comes back, as JSON has them.
//! - [`wire`]: the forms that the JSON of a lowered GraphQLx schema has for what GraphQL has no word
//!   for: an integer wider than a double holds, a byte string, and a map.
//!
//! It opens no connection: how a request travels is the program's.
//!
//! # Tiers
//!
//! `std` is on by default. Without it, `alloc` gives all of the crate over `BTreeMap` and `Vec`. With
//! neither, [`Operation`], [`Request`] and the parts of [`wire`] that hold nothing on the heap are
//! left.
#![doc(
  html_logo_url = "https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo.webp",
  html_favicon_url = "https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo_72x72.png"
)]
#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

// Both tier aliases carry an explicit allow for the workspace's `unused_extern_crates = "deny"`,
// matching the other members: `std` or `alloc` may go unused in feature rows where only `core`
// items are compiled.
#[cfg(all(not(feature = "std"), feature = "alloc"))]
#[allow(unused_extern_crates)]
extern crate alloc as std;

#[cfg(feature = "std")]
#[allow(unused_extern_crates)]
extern crate std;

mod operation;
mod request;
#[cfg(any(feature = "std", feature = "alloc"))]
mod response;
pub mod wire;

pub use operation::{Operation, OperationKind};
pub use request::Request;
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use response::{Error, Location, PathSegment, Response};

/// Reads a struct from a map alone, refusing a list that serde's derive would read by place.
pub(crate) fn object<'de, T, D>(from: D) -> Result<T, D::Error>
where
  T: serde::Deserialize<'de>,
  D: serde::Deserializer<'de>,
{
  struct Map<T>(core::marker::PhantomData<T>);

  impl<'de, T: serde::Deserialize<'de>> serde::de::Visitor<'de> for Map<T> {
    type Value = T;

    fn expecting(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
      f.write_str("an object")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
      T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
    }
  }

  from.deserialize_map(Map(core::marker::PhantomData))
}
