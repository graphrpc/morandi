//! Requests in a query string.

use graphql_http_proto::{EndReason, Options, TransportState};

use crate::{
  app::Class,
  harness::{Harness, check, who},
  reply::{
    ACCEPT_G, G, GET_J, NO_BODY, NO_STORE, VARY, hello, json, one_error, post_hello, reply, request,
  },
};

/// Sends `GET /graphql{query}` to a new connection as the operator, and hands out the harness.
fn asked(query: &str) -> Harness {
  let mut harness = Harness::new(Options::new());
  harness.feed(request(&format!("GET /graphql{query}"), &[]).as_bytes());
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.transport(), TransportState::Open, "{query}");
  harness
}

#[test]
fn a_query_string_is_decoded() {
  for query in [
    "?query=%7B%20hello%20%7D",
    "?query=%7B+hello+%7D",
    "?query=%7B%20hello%20%7D&variables=&operationName=&extensions=",
    "?query=%7B%20hello%20%7D&variables=null&extensions=null",
    "?query=%7B%20hello%20%7D&x=1",
  ] {
    assert_eq!(asked(query).take_output(), hello(GET_J), "{query}");
  }
}

#[test]
fn a_get_takes_variables_and_a_name() {
  let query = "?query=query%20Q(%24n%3AInt!)%7Bbig(n%3A%24n)%7D&variables=%7B%22n%22%3A3%7D";
  assert_eq!(
    asked(&format!("{query}&operationName=Q")).take_output(),
    json("200 OK", GET_J, r#"{"data":{"big":"xxx"}}"#)
  );
  let mut harness = asked(&format!("{query}&operationName=null"));
  one_error(&harness.take_output(), "422 Unprocessable Content", GET_J);
}

#[test]
fn a_query_string_that_is_not_well_formed_is_400() {
  for (query, status) in [
    ("", "422 Unprocessable Content"),
    (
      "?query=%7Bhello%7D&query=%7Bhello%7D",
      "422 Unprocessable Content",
    ),
    ("?query=%FF", "400 Bad Request"),
    (
      "?query=%7Bhello%7D&variables=1",
      "422 Unprocessable Content",
    ),
    ("?query=%7Bhello%7D&variables=%7B", "400 Bad Request"),
  ] {
    one_error(&asked(query).take_output(), status, GET_J);
  }
  // A bare NUL outside a comment reaches the GraphQL lexer and fails parsing.
  one_error(&asked("?query=%00").take_output(), "400 Bad Request", GET_J);
}

#[test]
fn a_mutation_over_get_is_405() {
  let mut harness = asked("?query=mutation%7Bwrite%7D");
  let body = r#"{"errors":[{"message":"Cannot perform mutations over GET"}]}"#;
  let length = format!("Content-Length: {}", body.len());
  assert_eq!(
    harness.take_output(),
    reply(
      "405 Method Not Allowed",
      &["Allow: POST", GET_J, &length, VARY],
      body
    )
  );
  assert_eq!(harness.asked(), 0);
}

#[test]
fn no_cache_may_keep_the_answer_to_a_get() {
  let got = request("GET /graphql?query=%7B%20hello%20%7D", &[ACCEPT_G]);
  check(
    Options::new,
    |harness| {
      harness.feed((got.clone() + &post_hello()).as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.authenticate(who(Class::Operator));
    },
    // No cache keeps the answer to a POST unless that answer asks for it.
    &[hello(&format!("Cache-Control: no-store\r\n{G}")), hello(G)].concat(),
  );
}

#[test]
fn a_gets_content_is_dropped() {
  let line = "GET /graphql?query=%7B%20hello%20%7D";
  let input = [
    request(line, &["Content-Length: 5"]),
    "hello".to_owned(),
    post_hello(),
  ]
  .concat();
  check(
    Options::new,
    |harness| {
      harness.feed(input.as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.authenticate(who(Class::Operator));
    },
    &[hello(GET_J), hello(G)].concat(),
  );
}

#[test]
fn a_get_with_unmatched_if_match_is_412_before_execution() {
  let mut harness = Harness::new(Options::new());
  let req = request(
    "GET /graphql?query=%7B%20hello%20%7D",
    &[r#"If-Match: "v1""#],
  );
  harness.feed(req.as_bytes());
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.asked(), 0);
  assert_eq!(harness.ended().len(), 1);
  assert_eq!(harness.ended()[0].1, EndReason::Closed);
  assert_eq!(harness.transport(), TransportState::Open);
  assert_eq!(
    harness.take_output(),
    reply("412 Precondition Failed", &[NO_BODY, VARY], "")
  );
}

#[test]
fn a_mutation_over_get_uses_the_negotiated_json_media() {
  let mut harness = Harness::new(Options::new());
  let req = request("GET /graphql?query=mutation%7Bwrite%7D", &[ACCEPT_G]);
  harness.feed(req.as_bytes());
  harness.authenticate(who(Class::Operator));
  let body = r#"{"errors":[{"message":"Cannot perform mutations over GET"}]}"#;
  let length = format!("Content-Length: {}", body.len());
  let get_g = format!("Cache-Control: no-store\r\n{G}");
  assert_eq!(
    harness.take_output(),
    reply(
      "405 Method Not Allowed",
      &["Allow: POST", &get_g, &length, VARY],
      body
    )
  );
  assert_eq!(harness.asked(), 0);
}

#[test]
fn a_get_allows_nul_inside_a_comment() {
  let mut harness = asked("?query=%23%00%0A%7B%20hello%20%7D");
  assert_eq!(harness.take_output(), hello(GET_J));
}

#[test]
fn get_preconditions_follow_request_checks_and_304_omits_length() {
  // Requests that fail before execution answer identically with or without `If-None-Match: *`
  // (RFC 9110 §13.2.1): missing query, mutation over GET, bad variables, and cost refusal.
  let refused = [
    ("GET /graphql", Class::Operator),
    ("GET /graphql?query=mutation%7Bwrite%7D", Class::Operator),
    (
      "GET /graphql?query=query(%24n%3AInt!)%7Bbig(n%3A%24n)%7D&variables=%7B%22n%22%3Anull%7D",
      Class::Operator,
    ),
    (
      "GET /graphql?query=%7B__schema%7BqueryType%7Bname%7D%7D%7D",
      Class::Incurious,
    ),
  ];
  for (line, class) in refused {
    let mut without = Harness::new(Options::new());
    without.feed(request(line, &[]).as_bytes());
    without.authenticate(who(class));

    let mut with = Harness::new(Options::new());
    with.feed(request(line, &["If-None-Match: *"]).as_bytes());
    with.authenticate(who(class));
    assert_eq!(with.take_output(), without.take_output(), "{line}");
    assert_eq!(with.asked(), 0, "{line}");
  }

  // Valid GET with `If-None-Match: *`: returns 304 without `Content-Length`, preserves RFC 9110
  // §15.4.5 cache-updating headers (`Vary`, `Expires`, `Content-Location`) from `Handler::begin`
  // while withholding non-cache headers (`X-Trace-Id`), keeps `Cache-Control: no-store` when
  // `Handler::begin` added no `Cache-Control`, asks no resolver, and ends the begun operation once.
  let expires = "Wed, 21 Oct 2015 07:28:00 GMT";
  let mut not_modified = Harness::new(Options::new());
  not_modified.adds("begin", "X-Trace-Id", "7");
  not_modified.adds("begin", "Vary", "Accept-Language");
  not_modified.adds("begin", "Expires", expires);
  not_modified.adds("begin", "Content-Location", "/graphql/v1");
  not_modified.feed(
    request(
      "GET /graphql?query=%7B%20hello%20%7D",
      &["If-None-Match: *"],
    )
    .as_bytes(),
  );
  not_modified.authenticate(who(Class::Operator));
  assert_eq!(not_modified.told(), [Ok(()), Ok(()), Ok(()), Ok(())]);
  assert_eq!(not_modified.asked(), 0);
  assert_eq!(not_modified.ended().len(), 1);
  assert_eq!(not_modified.ended()[0].1, EndReason::Closed);
  assert_eq!(
    not_modified.take_output(),
    reply(
      "304 Not Modified",
      &[
        &format!("Expires: {expires}"),
        "Content-Location: /graphql/v1",
        NO_STORE,
        "Vary: Origin, Accept, Accept-Language",
      ],
      ""
    )
  );

  // When `Handler::begin` sets `Cache-Control` (without `Set-Cookie`), that `Cache-Control` stands
  // on 304 instead of `no-store`.
  let mut cached = Harness::new(Options::new());
  cached.adds("begin", "X-Trace-Id", "7");
  cached.adds("begin", "Cache-Control", "public, max-age=60");
  cached.adds("begin", "Vary", "Accept-Language");
  cached.feed(
    request(
      "GET /graphql?query=%7B%20hello%20%7D",
      &["If-None-Match: *"],
    )
    .as_bytes(),
  );
  cached.authenticate(who(Class::Operator));
  assert_eq!(cached.told(), [Ok(()), Ok(()), Ok(())]);
  assert_eq!(cached.asked(), 0);
  assert_eq!(cached.ended().len(), 1);
  assert_eq!(cached.ended()[0].1, EndReason::Closed);
  assert_eq!(
    cached.take_output(),
    reply(
      "304 Not Modified",
      &[
        "Cache-Control: public, max-age=60",
        "Vary: Origin, Accept, Accept-Language",
      ],
      ""
    )
  );

  // When `Handler::begin` sets both `Cache-Control` and `Set-Cookie`, `Set-Cookie` is withheld and
  // `Cache-Control: no-store` stands as it would on the 200.
  let mut cookied = Harness::new(Options::new());
  cookied.adds("begin", "Cache-Control", "public, max-age=60");
  cookied.adds("begin", "Set-Cookie", "sid=1");
  cookied.feed(
    request(
      "GET /graphql?query=%7B%20hello%20%7D",
      &["If-None-Match: *"],
    )
    .as_bytes(),
  );
  cookied.authenticate(who(Class::Operator));
  assert_eq!(cookied.told(), [Ok(()), Ok(())]);
  assert_eq!(cookied.asked(), 0);
  assert_eq!(cookied.ended().len(), 1);
  assert_eq!(cookied.ended()[0].1, EndReason::Closed);
  assert_eq!(
    cookied.take_output(),
    reply("304 Not Modified", &[NO_STORE, VARY], "")
  );

  // Unmatched `If-Match` (412) withholds all headers added by `Handler::begin`, including
  // cache-updating headers (`Vary`, `Expires`, `Cache-Control`).
  let mut failed = Harness::new(Options::new());
  failed.adds("begin", "X-Trace-Id", "7");
  failed.adds("begin", "Vary", "Accept-Language");
  failed.adds("begin", "Expires", expires);
  failed.adds("begin", "Cache-Control", "public, max-age=60");
  failed.feed(
    request(
      "GET /graphql?query=%7B%20hello%20%7D",
      &[r#"If-Match: "v1""#],
    )
    .as_bytes(),
  );
  failed.authenticate(who(Class::Operator));
  assert_eq!(failed.told(), [Ok(()), Ok(()), Ok(()), Ok(())]);
  assert_eq!(failed.asked(), 0);
  assert_eq!(failed.ended().len(), 1);
  assert_eq!(failed.ended()[0].1, EndReason::Closed);
  assert_eq!(
    failed.take_output(),
    reply("412 Precondition Failed", &[NO_BODY, VARY], "")
  );

  // A subscription over GET with a failing precondition opens no source and emits no SSE stream.
  for (header, expected) in [
    (
      r#"If-Match: "v1""#,
      reply("412 Precondition Failed", &[NO_BODY, VARY], ""),
    ),
    (
      "If-None-Match: *",
      reply("304 Not Modified", &["Cache-Control: no-cache", VARY], ""),
    ),
  ] {
    let mut sub = Harness::new(Options::new());
    sub.feed(
      request(
        "GET /graphql?query=subscription%7Bticks%7D",
        &["Accept: text/event-stream", header],
      )
      .as_bytes(),
    );
    sub.authenticate(who(Class::Operator));
    assert!(sub.asked_sources().is_empty(), "{header}");
    assert_eq!(sub.ended().len(), 1, "{header}");
    assert_eq!(sub.ended()[0].1, EndReason::Closed, "{header}");
    assert_eq!(sub.take_output(), expected, "{header}");
  }
}

#[test]
fn a_conditional_sse_get_304_keeps_no_cache() {
  let mut harness = Harness::new(Options::new());
  harness.feed(
    request(
      "GET /graphql?query=%7B%20hello%20%7D",
      &["Accept: text/event-stream", "If-None-Match: *"],
    )
    .as_bytes(),
  );
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.asked(), 0);
  assert_eq!(harness.ended().len(), 1);
  assert_eq!(harness.ended()[0].1, EndReason::Closed);
  assert_eq!(
    harness.take_output(),
    reply("304 Not Modified", &["Cache-Control: no-cache", VARY], "")
  );
}

#[test]
fn get_stream_errors_evaluate_preconditions_while_json_stays_4xx() {
  let stream_cases = [
    ("validation", "GET /graphql?query=%7B%20nope%20%7D"),
    (
      "no_operation",
      "GET /graphql?query=query%20A%20%7B%20hello%20%7D%20query%20B%20%7B%20hello%20%7D",
    ),
    (
      "bad_variables",
      "GET /graphql?query=query(%24n%3AInt!)%7Bbig(n%3A%24n)%7D&variables=%7B%22n%22%3Anull%7D",
    ),
  ];

  for (label, line) in stream_cases {
    // Under exact `Accept: text/event-stream`, all three error classes stream as 200 without
    // preconditions, so RFC 9110 §13.2.1 evaluates GET preconditions.
    for (precond, expected) in [
      (
        "If-None-Match: *",
        reply("304 Not Modified", &["Cache-Control: no-cache", VARY], ""),
      ),
      (
        r#"If-Match: "v1""#,
        reply("412 Precondition Failed", &[NO_BODY, VARY], ""),
      ),
    ] {
      let mut harness = Harness::new(Options::new());
      harness.feed(request(line, &["Accept: text/event-stream", precond]).as_bytes());
      harness.authenticate(who(Class::Operator));
      assert_eq!(harness.asked(), 0, "{label} {precond}");
      assert_eq!(harness.take_output(), expected, "{label} {precond}");
    }

    // Under JSON, all three error classes are 422, so preconditions do not apply.
    for precond in ["If-None-Match: *", r#"If-Match: "v1""#] {
      let mut harness = Harness::new(Options::new());
      harness.feed(request(line, &[ACCEPT_G, precond]).as_bytes());
      harness.authenticate(who(Class::Operator));
      one_error(
        &harness.take_output(),
        "422 Unprocessable Content",
        &format!("Cache-Control: no-store\r\n{G}"),
      );
    }
  }

  // Bad variables still stream as 200 even when `application/json` is accepted beside SSE, so GET
  // preconditions apply there too.
  for (precond, expected) in [
    (
      "If-None-Match: *",
      reply("304 Not Modified", &["Cache-Control: no-cache", VARY], ""),
    ),
    (
      r#"If-Match: "v1""#,
      reply("412 Precondition Failed", &[NO_BODY, VARY], ""),
    ),
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(
      request(
        "GET /graphql?query=query(%24n%3AInt!)%7Bbig(n%3A%24n)%7D&variables=%7B%22n%22%3Anull%7D",
        &["Accept: text/event-stream, application/json", precond],
      )
      .as_bytes(),
    );
    harness.authenticate(who(Class::Operator));
    assert_eq!(harness.take_output(), expected, "loose vars {precond}");
  }

  // Parse errors over SSE and validation/NoOperation when JSON is accepted remain 400.
  for (line, accept) in [
    (
      "GET /graphql?query=%7B%20hello(",
      "Accept: text/event-stream",
    ),
    (
      "GET /graphql?query=%7B%20nope%20%7D",
      "Accept: text/event-stream, application/json",
    ),
    (
      "GET /graphql?query=query%20A%20%7B%20hello%20%7D%20query%20B%20%7B%20hello%20%7D",
      "Accept: text/event-stream, application/json",
    ),
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(request(line, &[accept, "If-None-Match: *"]).as_bytes());
    harness.authenticate(who(Class::Operator));
    one_error(&harness.take_output(), "400 Bad Request", GET_J);
  }
}
