//! `morandi/validator` claims to gate the schema builder — and, less visibly, the `Diagnose` impl on
//! the error it refuses with.
//!
//! A TRAIT IMPL, and the one that was omitted from the fence. `impl Diagnose for SchemaError` lives
//! behind `morandi-schema/build` (`morandi-schema/src/error.rs:1001`); `morandi::diagnostic::Diagnose` is
//! a public trait morandi publishes (tokora's, re-exported), and before this pair was asserted a
//! consumer with `morandi/validator` off could apply it to a build-only error. The type is named
//! through `morandi-schema` because that is what the leaking graph looks like: the consumer already
//! has the member as a direct dependency, which is how the feature got switched on behind `morandi`
//! in the first place.
pub fn render<D: morandi::diagnostic::Diagnose>(_d: &D) {}

pub fn gated(error: &morandi_schema::SchemaError) {
  render(error);
}
