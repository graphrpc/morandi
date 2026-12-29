//! What a request accepts as its answer: a JSON media type following the GraphQL-over-HTTP draft
//! (`graphql/graphql-over-http`, `spec/GraphQLOverHTTP.md`, commit
//! `c64a8063c9e33219c94b99893d98270e677d63b3`), or an event stream.

use ::fulmar::proto::http_semantics::{
  grammar::{QuotedScan, scan_quoted, scan_quoted_after_join, trim_ows},
  media::{self, MediaRange, Weight},
};

use crate::{RequestHead, ResponseMedia};

/// What a request is answered in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Media {
  /// One result, as this JSON media type.
  Json(ResponseMedia),
  /// Server-sent events, carrying the JSON media type the client also accepts, if any
  /// (`application/json` when accepted, otherwise `application/graphql-response+json` when
  /// accepted, or `None`).
  EventStream(Option<ResponseMedia>),
}

/// The three representations this endpoint can write, all in UTF-8.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Offered {
  GraphqlResponseJson,
  Json,
  EventStream,
}

impl Offered {
  /// Returns `(shape_rank, matched_params)` if `range` matches this representation under
  /// RFC 9110 §12.5.1, where higher `(shape_rank, matched_params)` is more specific.
  fn match_specificity(self, range: &MediaRange<'_>) -> Option<(u8, usize)> {
    let shape = match (range.ty(), range.subtype()) {
      (None, None) => match self {
        Self::GraphqlResponseJson | Self::Json => 0,
        // Only its own name picks the stream: a client that takes anything reads one result, and
        // may know nothing of events.
        Self::EventStream => return None,
      },
      (Some(ty), None) => match self {
        Self::GraphqlResponseJson | Self::Json if ty.eq_ignore_ascii_case("application") => 1,
        _ => return None,
      },
      (Some(ty), Some(subtype)) => {
        let matched = match self {
          Self::GraphqlResponseJson => {
            ty.eq_ignore_ascii_case("application")
              && subtype.eq_ignore_ascii_case("graphql-response+json")
          }
          Self::Json => {
            ty.eq_ignore_ascii_case("application") && subtype.eq_ignore_ascii_case("json")
          }
          Self::EventStream => {
            ty.eq_ignore_ascii_case("text") && subtype.eq_ignore_ascii_case("event-stream")
          }
        };
        if matched { 2 } else { return None }
      }
      (None, Some(_)) => return None,
    };

    let mut matched_charset = false;
    let accepts_utf8_alias = matches!(self, Self::Json);
    for param in range.params() {
      let (name, value) = param.ok()?;
      if !name.eq_ignore_ascii_case(b"charset") {
        return None;
      }
      let ok = value.eq_unescaped_ignore_ascii_case("utf-8")
        || (accepts_utf8_alias && value.eq_unescaped_ignore_ascii_case("utf8"));
      if !ok {
        return None;
      }
      matched_charset = true;
    }
    Some((shape, usize::from(matched_charset)))
  }
}

/// The most specific matching element of `Accept` for one offered representation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Match {
  /// `(shape_rank, matched_params)` per RFC 9110 §12.5.1.
  specificity: (u8, usize),
  weight: Weight,
  /// Its place among all the elements, over all the field's lines.
  position: usize,
}

impl Match {
  /// Whether this match came from an explicit `type/subtype` range rather than a wildcard.
  const fn is_explicit(self) -> bool {
    self.specificity.0 == 2
  }
}

/// Best RFC 9110 §12.5.1 match for each offered representation.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct Preferences {
  graphql_response_json: Option<Match>,
  json: Option<Match>,
  event_stream: Option<Match>,
}

/// The JSON media type that is preferred, and how much it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Picked {
  media: ResponseMedia,
  weight: Weight,
}

impl Preferences {
  fn note(&mut self, range: &MediaRange<'_>, position: usize) {
    let weight = range.weight();
    for (offered, slot) in [
      (
        Offered::GraphqlResponseJson,
        &mut self.graphql_response_json,
      ),
      (Offered::Json, &mut self.json),
      (Offered::EventStream, &mut self.event_stream),
    ] {
      let Some(specificity) = offered.match_specificity(range) else {
        continue;
      };
      let candidate = Match {
        specificity,
        weight,
        position,
      };
      // RFC 9110 §12.5.1: the most specific matching range sets the weight for an offered media
      // type, even when its weight is zero; on equal specificity, the earlier range wins.
      if slot.is_none_or(|kept| candidate.specificity > kept.specificity) {
        *slot = Some(candidate);
      }
    }
  }

  fn pick(&self) -> Option<Media> {
    let json = self.pick_json();
    if let Some(stream) = self.event_stream
      && stream.weight > Weight::ZERO
      && json.is_none_or(|json| stream.weight >= json.weight)
    {
      let beside = if self.json.is_some_and(|m| m.weight > Weight::ZERO) {
        Some(ResponseMedia::Json)
      } else if self
        .graphql_response_json
        .is_some_and(|m| m.weight > Weight::ZERO)
      {
        Some(ResponseMedia::GraphqlResponseJson)
      } else {
        None
      };
      return Some(Media::EventStream(beside));
    }
    json.map(|json| Media::Json(json.media))
  }

  fn pick_json(&self) -> Option<Picked> {
    let json = self.json.filter(|m| m.weight > Weight::ZERO);
    let graphql = self
      .graphql_response_json
      .filter(|m| m.weight > Weight::ZERO);
    if let Some(graphql) = graphql
      && json.is_none_or(|json| {
        graphql.weight > json.weight
          || (graphql.weight == json.weight
            && graphql.is_explicit()
            && graphql.position < json.position)
      })
    {
      return Some(Picked {
        media: ResponseMedia::GraphqlResponseJson,
        weight: graphql.weight,
      });
    }
    json.map(|json| Picked {
      media: ResponseMedia::Json,
      weight: json.weight,
    })
  }
}

/// Visits every non-empty comma-delimited element across `lines` without splitting commas inside
/// RFC 9110 §5.6.4 quoted strings (including quotes that span a field-line join).
fn for_each_accept_element<'a>(
  lines: impl Iterator<Item = &'a [u8]>,
  mut visit: impl FnMut(&'a [u8]),
) {
  let mut open_quote: Option<bool> = None;
  for line in lines {
    let mut index = 0_usize;
    let mut start = 0_usize;
    if let Some(escape) = open_quote {
      match scan_quoted_after_join(line, escape) {
        QuotedScan::Closed(end) => {
          open_quote = None;
          // The element spanned a field-line join inside quotes; skip to the next comma outside
          // quotes so trailing ranges on this line are still visible.
          index = end;
          while let Some(&byte) = line.get(index) {
            match byte {
              b',' => {
                start = index.saturating_add(1);
                index = start;
                break;
              }
              b'"' => match scan_quoted(line, index.saturating_add(1), false) {
                QuotedScan::Closed(after) => index = after,
                QuotedScan::Open { escape } => {
                  open_quote = Some(escape);
                  index = line.len();
                  start = line.len();
                  break;
                }
                QuotedScan::Invalid => {
                  index = line.len();
                  start = line.len();
                  break;
                }
              },
              _ => index = index.saturating_add(1),
            }
          }
          if index >= line.len() {
            continue;
          }
        }
        QuotedScan::Open { escape } => {
          open_quote = Some(escape);
          continue;
        }
        QuotedScan::Invalid => {
          open_quote = None;
          continue;
        }
      }
    }
    let mut malformed = false;
    while let Some(&byte) = line.get(index) {
      match byte {
        b',' => {
          let element = trim_ows(line.get(start..index).unwrap_or(&[]));
          if !element.is_empty() {
            visit(element);
          }
          start = index.saturating_add(1);
          index = start;
        }
        b'"' => match scan_quoted(line, index.saturating_add(1), false) {
          QuotedScan::Closed(after) => index = after,
          QuotedScan::Open { escape } => {
            open_quote = Some(escape);
            malformed = true;
            break;
          }
          QuotedScan::Invalid => {
            malformed = true;
            break;
          }
        },
        _ => index = index.saturating_add(1),
      }
    }
    if !malformed {
      let element = trim_ows(line.get(start..).unwrap_or(&[]));
      if !element.is_empty() {
        visit(element);
      }
    } else if !trim_ows(line.get(start..).unwrap_or(&[])).is_empty() {
      // Preserve that the header named at least one element even when its trailing quote is
      // malformed, so an invalid `Accept` is not mistaken for an absent one.
      visit(b"\"");
    }
  }
}

/// What to answer the request of `head` in, or `None` when it accepts nothing this server writes. A
/// request that names no media type at all gets `absent`.
pub(crate) fn negotiate(head: &RequestHead, absent: ResponseMedia) -> Option<Media> {
  let mut preferences = Preferences::default();
  let mut names_any = false;
  let mut position = 0_usize;
  for_each_accept_element(head.headers("Accept"), |element| {
    names_any = true;
    let current = position;
    position = position.saturating_add(1);
    let Some(Ok(range)) = media::accept([element]).next() else {
      return;
    };
    preferences.note(&range, current);
  });
  if names_any {
    preferences.pick()
  } else {
    Some(Media::Json(absent))
  }
}

#[cfg(all(test, feature = "std"))]
mod tests;
