//! The combinator substrate: the generic vocabulary every parser atom is built from.
//!
//! # The Lego rule
//!
//! Atoms are Lego bricks. A brick knows the shape of its studs, never the colour
//! of the wall it ends up in. Concretely, code in this module and every atom
//! layered on top of it speaks only the *generic* vocabulary:
//!
//! - a context `C`, tokora's one name for a lexer, an error, an emitter and a language,
//! - the token *capability* traits that the lexer's tokens satisfy, and the marks that its kinds
//!   can be made of.
//!
//! It never names a concrete `SyntacticToken`, a concrete `SyntacticLexer`, or a
//! dialect error type. Those are studs the *consumer* plugs in when it picks a
//! context; keeping them out of the atoms is what lets one atom
//! serve GraphQL and GraphQL-like dialects over `str` and `[u8]` alike.
//!
//! [`SliceOf`] names the projection atoms reach for constantly, the source slice a lexer yields,
//! without spelling out the nested associated-type path each time.
//!
//! [`Equivalent`] is re-exported as the house
//! cross-flavor comparison trait, so a dispatch can byte-compare a source slice
//! against a spelling (`slice.equivalent("true")`) without an `AsRef<[u8]>`
//! detour that pins the source representation.
//!
//! A composite node takes the span from its first token's start to its last committed token's end:
//! `inp.here()` before the first, and `inp.since(start)` behind the last.

#[cfg(all(
  any(feature = "std", feature = "alloc"),
  any(feature = "graphql", feature = "graphqlx")
))]
mod enclosed;
#[cfg(all(
  any(feature = "std", feature = "alloc"),
  any(feature = "graphql", feature = "graphqlx")
))]
mod memory;
mod token;

#[cfg(all(any(feature = "std", feature = "alloc"), feature = "graphql"))]
pub(crate) use enclosed::enclosed;
#[cfg(all(any(feature = "std", feature = "alloc"), feature = "graphqlx"))]
pub(crate) use enclosed::enclosed_to_source_end;
#[cfg(all(
  any(feature = "std", feature = "alloc"),
  any(feature = "graphql", feature = "graphqlx")
))]
pub(crate) use enclosed::{Enclosed, not_closed};
#[cfg(all(any(feature = "std", feature = "alloc"), feature = "graphqlx"))]
pub(crate) use memory::list_of;
#[cfg(all(
  any(feature = "std", feature = "alloc"),
  any(feature = "graphql", feature = "graphqlx")
))]
pub(crate) use memory::{list, make_room, nest};
pub use token::*;
pub use tokora::{SliceOf, utils::Equivalent};

/// Peeks the kind of the token immediately behind the current head without passing over refused
/// text.
///
/// Unlike [`Input::kinds`](tokora::Input::kinds), which skips lexical errors behind the head,
/// this helper uses a rollback-capable look-ahead so any lexical error or stop reported by the
/// emitter is surfaced instead of skipped.
#[cfg(all(any(feature = "std", feature = "alloc"), feature = "graphqlx"))]
#[inline]
pub(crate) fn peek_second_kind<'inp, C>(
  inp: &mut tokora::Input<'inp, C>,
) -> tokora::PResult<'inp, Option<tokora::KindOf<'inp, C::Lexer>>, C>
where
  C: tokora::Context<'inp>,
{
  inp.look_ahead(|inp| {
    inp.take();
    inp.peek()
  })
}

/// Reports whether `inp` currently carries a pending stop without clearing it.
///
/// Probing `lift_stop` inside a transaction that immediately rolls back leaves any retained
/// `Halt::Lexer` intact for outer rollbacks and subsequent reads.
// Only GraphQLx's const-block guards call this; kept ungated so the lossless substrate can
// re-export it without naming a dialect.
#[allow(dead_code)]
#[inline]
pub(crate) fn has_stop<'inp, C>(inp: &mut tokora::Input<'inp, C>) -> bool
where
  C: tokora::Context<'inp>,
{
  let mut probe = inp.begin();
  probe.lift_stop().is_some()
}

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;
