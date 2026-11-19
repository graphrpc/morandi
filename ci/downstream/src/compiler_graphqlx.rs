//! `morandi/analysis` claims to gate the GraphQLx analyzer.
//!
//! Its twin is not a namesake: `morandi-compiler/graphqlx` is the analyzer, and `morandi`'s own
//! `graphqlx` is the dialect, which turns on no compiler.
pub use morandi::analysis::graphqlx::analyze as gated;
