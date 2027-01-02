#![doc = include_str!("../README.md")]
#![doc(
  html_logo_url = "https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo.webp",
  html_favicon_url = "https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo_72x72.png"
)]
#![deny(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
// All of the crate's `unsafe` is in `held`, which is the one module that allows it.
#![deny(unsafe_code)]
#![cfg_attr(
  not(test),
  deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::string_slice
  )
)]

mod caught;
mod failure;
#[cfg(feature = "graphql")]
#[cfg_attr(docsrs, doc(cfg(feature = "graphql")))]
pub mod graphql;
#[allow(unsafe_code)]
mod held;
mod input;
mod kind;
mod level;
#[cfg(doctest)]
mod refusals;
mod resolver;
mod schema;
#[cfg_attr(
  not(any(test, feature = "graphql")),
  expect(dead_code, reason = "whoever serves a schema calls a table")
)]
mod table;
#[cfg(test)]
mod testing;
mod text;
mod value;

pub use failure::Failure;
pub use held::{Held, Holds, Lent};
#[doc(hidden)]
pub use input::__has_unique_names;
pub use input::{Arguments, Fields, Input, Items, Member, Own, Shape, Written};
pub use kind::{Boxed, Boxes, Kind, Local, Shared, Source, pin};
pub use level::{Each, Level};
pub use packvec_0_3::Utf8Bytes;
pub use resolver::{Cx, Resolver, Want};
#[cfg(feature = "graphql")]
#[cfg_attr(docsrs, doc(cfg(feature = "graphql")))]
pub use table::check::Mismatches;
pub use table::{
  Answer, Answers, ObjectAnswers, Root, blocking, blocking_source, lend, lend_option, level, now,
  object, read, root, source, try_lend, try_read,
};
pub use text::IntoText;
pub use value::{List, Object, ObjectType, Output, Type, Value};
#[doc(hidden)]
pub use value::{OutputKind, Rows};
/// Whether a client wrote a value, wrote `null`, or wrote nothing, for a member of an input object or an
/// argument that may be left out.
pub use vitrina::Presence;

/// What a file that `morandi-codegen` writes reaches through this crate.
#[doc(hidden)]
pub mod __private {
  pub use packvec_0_3 as packvec;
  pub use vitrina;
}
