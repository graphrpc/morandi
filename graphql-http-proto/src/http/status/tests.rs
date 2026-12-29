use super::{Outcome, Status, of_outcome};
use crate::{ResponseMedia, http::negotiate::Media};

const JSON: Media = Media::Json(ResponseMedia::Json);
const GRAPHQL: Media = Media::Json(ResponseMedia::GraphqlResponseJson);
const EXACT: Media = Media::EventStream(None);
const LOOSE: Media = Media::EventStream(Some(ResponseMedia::Json));
const LOOSE_GRAPHQL: Media = Media::EventStream(Some(ResponseMedia::GraphqlResponseJson));

/// The code of each cell, and what its body is written as, under one media type.
fn cells(media: Media) -> [(u16, Option<Media>); 8] {
  [
    Outcome::NotWellFormed,
    Outcome::Unparsed,
    Outcome::Invalid,
    Outcome::NoOperation,
    Outcome::BadVariables,
    Outcome::Result { has_errors: false },
    Outcome::MutationOverGet,
    Outcome::Unanswerable,
  ]
  .map(|outcome| {
    let cell = of_outcome(outcome, media);
    (cell.status.code(), cell.media)
  })
}

#[test]
fn every_outcome_has_its_cell() {
  let bad = (400, Some(JSON));
  let method = (405, Some(JSON));
  let failed = (500, None);
  for media in [GRAPHQL, JSON] {
    let unparsed = (400, Some(media));
    let unprocessable = (422, Some(media));
    let result = (200, Some(media));
    let method = (405, Some(media));
    assert_eq!(
      cells(media),
      [
        unprocessable,
        unparsed,
        unprocessable,
        unprocessable,
        unprocessable,
        result,
        method,
        failed
      ]
    );
    let partial = of_outcome(Outcome::Result { has_errors: true }, media);
    assert_eq!((partial.status.code(), partial.media), (294, Some(media)));
  }
  let exact = (200, Some(EXACT));
  assert_eq!(
    cells(EXACT),
    [bad, bad, exact, exact, exact, exact, method, failed]
  );
  let loose = (200, Some(LOOSE));
  assert_eq!(
    cells(LOOSE),
    [bad, bad, bad, bad, loose, loose, method, failed]
  );
  let bad_graphql = (400, Some(GRAPHQL));
  let method_graphql = (405, Some(GRAPHQL));
  let loose_graphql = (200, Some(LOOSE_GRAPHQL));
  assert_eq!(
    cells(LOOSE_GRAPHQL),
    [
      bad_graphql,
      bad_graphql,
      bad_graphql,
      bad_graphql,
      loose_graphql,
      loose_graphql,
      method_graphql,
      failed
    ]
  );
}

#[test]
fn a_mutation_over_get_names_the_method_that_would_do() {
  for media in [JSON, GRAPHQL, EXACT, LOOSE, LOOSE_GRAPHQL] {
    let cell = of_outcome(Outcome::MutationOverGet, media);
    assert_eq!(cell.status, Status::METHOD_NOT_ALLOWED);
    let field = cell.field.unwrap();
    assert_eq!((field.name, field.value), ("Allow", &b"POST"[..]));
  }
}

#[test]
fn draft_status_codes_for_both_json_media_types() {
  for media in [GRAPHQL, JSON] {
    let cases = [
      (Outcome::Unparsed, 400),
      (Outcome::NotWellFormed, 422),
      (Outcome::Invalid, 422),
      (Outcome::NoOperation, 422),
      (Outcome::BadVariables, 422),
      (Outcome::Result { has_errors: false }, 200),
      (Outcome::Result { has_errors: true }, 294),
      (Outcome::MutationOverGet, 405),
      (Outcome::Unanswerable, 500),
    ];
    for (outcome, expected) in cases {
      let cell = of_outcome(outcome, media);
      assert_eq!(cell.status.code(), expected, "{media:?} {outcome:?}");
    }
  }
}
