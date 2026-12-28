//! Takes in what a build wrote.

/// Takes in the file that `morandi_codegen::resolver::graphql` wrote for a schema, as a module that has
/// its types, its traits and `answers`: `morandi_resolver::schema!(mod shop = "shop.rs");`. The file
/// stands in `OUT_DIR`.
///
/// The module allows the lints that names of a schema, and methods that nobody calls, would trip.
#[macro_export]
macro_rules! schema {
  ($(#[$meta:meta])* $vis:vis mod $name:ident = $file:literal) => {
    $(#[$meta])*
    #[allow(
      dead_code,
      missing_docs,
      unused_qualifications,
      clippy::style,
      clippy::complexity,
      clippy::perf,
      clippy::pedantic,
      clippy::nursery
    )]
    $vis mod $name {
      ::core::include!(::core::concat!(::core::env!("OUT_DIR"), "/", $file));
      // The build keeps the types in a module of their package's name.
      pub use self::schema::*;
    }
  };
}
