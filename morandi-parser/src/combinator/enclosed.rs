//! What stands between two marks: the lists of both dialects.

use core::alloc::Allocator;
use std::{alloc::Global, vec::Vec};

use tokora::{
  Context, Failure, Input, KindOf, Lexer, PResult, SimpleSpan, Source,
  error::{TokenHint, Unclosed, UnexpectedEot, UnexpectedToken},
  problem::{UnclosedOf, UnexpectedEndOf, UnexpectedTokenOf},
  punct::{Pair, Punct},
  utils::Expected,
};

use super::memory::{list, make_room, make_room_short};

type Token<'inp, C> = <<C as Context<'inp>>::Lexer as Lexer<'inp>>::Token;
type Kind<'inp, C> = KindOf<'inp, <C as Context<'inp>>::Lexer>;

/// What a list between two marks gave.
#[derive(Debug)]
pub(crate) struct Enclosed<T, A: Allocator = Global> {
  /// From the opening mark to the closing one, or to the last element where that is not there.
  pub(crate) span: SimpleSpan,
  /// The elements in their order.
  pub(crate) elements: Vec<T, A>,
  /// The closing mark, where both are there.
  pub(crate) closer: Option<SimpleSpan>,
}

/// Elements between the marks of pair `D`, one behind the other.
///
/// The closing mark is looked for first. At any other token `element` is told its kind and puts what
/// begins there into the list, or takes nothing and answers `false`: no element begins there. One
/// that does takes a token at least, so the list comes to its end.
///
/// An element puts itself into the list because a node is large: handed on, it would be copied once
/// more. There is room for one when it is asked.
///
/// What is wrong with the marks is told through the emitter, and where that goes on, so does the
/// list:
///
/// - Another token stands where the opening mark is wanted: it is told, and may begin an element.
///   The source ends there: that is an error, whatever the emitter does.
/// - No element begins and the closing mark is not there: the token that stands there is told, or
///   at the end of the source the opening mark, which nothing closes. The list ends behind its last
///   element, and the token stays. A token that was told once, for the opening mark, is not told
///   again.
///
/// It is the loop of tokora's `repeated_while(..).delimited_by::<D>().collect::<Vec<_, _>>()`, written
/// out for the lists that a document is made of.
#[cfg(feature = "graphql")]
#[inline(always)]
pub(crate) fn enclosed<'inp, C, D, T>(
  inp: &mut Input<'inp, C>,
  element: impl FnMut(
    &mut Input<'inp, C>,
    Kind<'inp, C>,
    &mut Vec<T, C::Alloc>,
  ) -> PResult<'inp, bool, C>,
) -> PResult<'inp, Enclosed<T, C::Alloc>, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error:
    From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Token<'inp, C>>,
{
  enclosed_with::<C, D, T, false, false>(inp, element)
}

/// As [`enclosed`], reserving room for one element alone on the first allocation.
#[cfg(feature = "graphql")]
#[inline(always)]
pub(crate) fn enclosed_short<'inp, C, D, T>(
  inp: &mut Input<'inp, C>,
  element: impl FnMut(
    &mut Input<'inp, C>,
    Kind<'inp, C>,
    &mut Vec<T, C::Alloc>,
  ) -> PResult<'inp, bool, C>,
) -> PResult<'inp, Enclosed<T, C::Alloc>, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error:
    From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Token<'inp, C>>,
{
  enclosed_with::<C, D, T, false, true>(inp, element)
}

/// As [`enclosed`], placing a missing opening mark at end of input at the end of the source text
/// rather than the last token's end.
#[cfg(feature = "graphqlx")]
#[inline(always)]
pub(crate) fn enclosed_to_source_end<'inp, C, D, T>(
  inp: &mut Input<'inp, C>,
  element: impl FnMut(
    &mut Input<'inp, C>,
    Kind<'inp, C>,
    &mut Vec<T, C::Alloc>,
  ) -> PResult<'inp, bool, C>,
) -> PResult<'inp, Enclosed<T, C::Alloc>, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error:
    From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Token<'inp, C>>,
{
  enclosed_with::<C, D, T, true, false>(inp, element)
}

/// As [`enclosed_to_source_end`], reserving room for one element alone on the first allocation.
#[cfg(feature = "graphqlx")]
#[inline(always)]
pub(crate) fn enclosed_short_to_source_end<'inp, C, D, T>(
  inp: &mut Input<'inp, C>,
  element: impl FnMut(
    &mut Input<'inp, C>,
    Kind<'inp, C>,
    &mut Vec<T, C::Alloc>,
  ) -> PResult<'inp, bool, C>,
) -> PResult<'inp, Enclosed<T, C::Alloc>, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error:
    From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Token<'inp, C>>,
{
  enclosed_with::<C, D, T, true, true>(inp, element)
}

#[inline(always)]
fn enclosed_with<'inp, C, D, T, const END_OF_SOURCE: bool, const SHORT: bool>(
  inp: &mut Input<'inp, C>,
  mut element: impl FnMut(
    &mut Input<'inp, C>,
    Kind<'inp, C>,
    &mut Vec<T, C::Alloc>,
  ) -> PResult<'inp, bool, C>,
) -> PResult<'inp, Enclosed<T, C::Alloc>, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error:
    From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Token<'inp, C>>,
{
  let opener = match inp.eat(D::Open::kind())? {
    Some(span) => span,
    // It stands for a mark that is not there, and has no width.
    None => not_opened::<C, D, END_OF_SOURCE>(inp)?,
  };
  let start = opener.start();
  let mut elements = list(inp);
  loop {
    let Some(kind) = inp.peek()? else { break };
    if kind == D::Close::kind() {
      let close = inp.take();
      return Ok(Enclosed {
        span: SimpleSpan::new(start, close.end()),
        elements,
        closer: (opener.end() > start).then_some(close),
      });
    }
    if SHORT {
      make_room_short(inp, &mut elements)?;
    } else {
      make_room(inp, &mut elements)?;
    }
    if !element(inp, kind, &mut elements)? {
      break;
    }
  }
  not_closed::<C, D>(inp, opener)?;
  Ok(Enclosed {
    span: inp.since(start),
    elements,
    closer: None,
  })
}

/// Tells that the opening mark of `D` is not there, and gives the empty span in front of what is.
#[cold]
#[inline(never)]
fn not_opened<'inp, C, D, const END_OF_SOURCE: bool>(
  inp: &mut Input<'inp, C>,
) -> PResult<'inp, SimpleSpan, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnexpectedEndOf<'inp, C>>,
  D: Pair<'inp, Token<'inp, C>>,
{
  let Some(problem) = unexpected_head(inp, D::Open::kind())? else {
    let offset = if END_OF_SOURCE {
      inp.source().len()
    } else {
      inp.offset()
    };
    let end: UnexpectedEndOf<'inp, C> =
      UnexpectedEot::maybe_expected_of(offset, None, TokenHint, None);
    return Err(Failure::new(end));
  };
  let span = *problem.span_ref();
  inp.problem(span, problem)?;
  Ok(SimpleSpan::new(span.start(), span.start()))
}

/// Tells that what `opener` opened is not closed where `inp` stands: see [`enclosed`].
#[cold]
#[inline(never)]
pub(crate) fn not_closed<'inp, C, D>(
  inp: &mut Input<'inp, C>,
  opener: SimpleSpan,
) -> PResult<'inp, (), C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Offset = usize, Span = SimpleSpan>>,
  C::Error: From<UnexpectedTokenOf<'inp, C>> + From<UnclosedOf<'inp, C>>,
  D: Pair<'inp, Token<'inp, C>>,
{
  let is_opened = opener.end() > opener.start();
  match unexpected_head(inp, D::Close::kind())? {
    Some(problem) => {
      let span = *problem.span_ref();
      if !is_opened && span.start() == opener.start() {
        // The token that was told for the opening mark is still the next one.
        return Ok(());
      }
      inp.problem(span, problem)
    }
    None if is_opened => {
      let problem: UnclosedOf<'inp, C> = Unclosed::of(opener, D::KIND, D::name());
      inp.problem(opener, problem)
    }
    None => Ok(()),
  }
}

/// The next token as the wrong one where `wanted` is. `None` is the end of the source.
fn unexpected_head<'inp, C>(
  inp: &mut Input<'inp, C>,
  wanted: Kind<'inp, C>,
) -> PResult<'inp, Option<UnexpectedTokenOf<'inp, C>>, C>
where
  C: Context<'inp, Lexer: Lexer<'inp, Span = SimpleSpan>>,
{
  inp.peek_head_map(|token| {
    UnexpectedToken::with_expected_of(*token.span, Expected::one(wanted))
      .with_found(token.data.clone())
  })
}
