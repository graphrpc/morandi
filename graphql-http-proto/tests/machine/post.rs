//! Requests in a POST.

use graphql_http_proto::{EndReason, Options, TransportState};

use crate::{
  app::Class,
  harness::{Harness, Seen, check, who},
  reply::{
    G, J, JSON, NO_BODY, NO_STORE, OFFER, SWITCHED, VARY, asks_for, hello, one_error, post,
    post_head, post_hello, reply, request, statuses, upgrade_with,
  },
};

#[test]
fn a_query_is_answered() {
  assert_eq!(asks_for("{ hello }").len(), 21);
  check(
    Options::new,
    |harness| {
      harness.feed(post_hello().as_bytes());
      harness.authenticate(who(Class::Operator));
      assert_eq!(harness.transport(), TransportState::Open);
      assert!(matches!(
        harness.actions(),
        [
          Seen::Authenticate { .. },
          Seen::OpEnded {
            reason: EndReason::Complete,
            ..
          },
        ]
      ));
      assert_eq!(statuses(harness), [200]);
    },
    &reply(
      "200 OK",
      &[G, "Content-Length: 26", VARY],
      r#"{"data":{"hello":"world"}}"#,
    ),
  );
}

#[test]
fn null_parameters_are_absent() {
  let nulls = r#"{"query":"{ hello }","variables":null,"operationName":null,"extensions":null}"#;
  let unknown = r#"{"query":"{ hello }","id":7}"#;
  check(
    Options::new,
    |harness| {
      for body in [nulls, unknown] {
        harness.feed(post(body).as_bytes());
        harness.authenticate(who(Class::Operator));
      }
    },
    &hello(G).repeat(2),
  );
}

#[test]
fn a_request_that_is_not_well_formed_is_400() {
  let deep = format!(
    r#"{{"query":"{{ hello }}","x":{}{}}}"#,
    "[".repeat(65),
    "]".repeat(65)
  );
  let bodies: [(&[u8], &str); 12] = [
    (b"", "400 Bad Request"),
    (b"{", "400 Bad Request"),
    (b"[]", "422 Unprocessable Content"),
    (b"{}", "422 Unprocessable Content"),
    (br#"{"query":null}"#, "422 Unprocessable Content"),
    (br#"{"query":1}"#, "422 Unprocessable Content"),
    (
      br#"{"query":"{ hello }","variables":[]}"#,
      "422 Unprocessable Content",
    ),
    (
      br#"{"query":"{ hello }","operationName":1}"#,
      "422 Unprocessable Content",
    ),
    (
      br#"{"query":"{ hello }","extensions":1}"#,
      "422 Unprocessable Content",
    ),
    (b"{\"query\":\"\xff\"}", "400 Bad Request"),
    (
      br#"{"query":"{ hello }","query":"{ hello }"}"#,
      "400 Bad Request",
    ),
    (deep.as_bytes(), "400 Bad Request"),
  ];
  for (body, status) in bodies {
    for (accept, media) in [
      ("Accept: application/json", J),
      ("Accept: application/graphql-response+json", G),
    ] {
      let length = format!("Content-Length: {}", body.len());
      let mut octets = request("POST /graphql", &[JSON, accept, &length]).into_bytes();
      octets.extend_from_slice(body);
      let mut harness = Harness::new(Options::new());
      harness.feed(&octets);
      harness.authenticate(who(Class::Operator));
      one_error(&harness.take_output(), status, media);
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.begun(), 0);
    }
  }
}

/// `query` in a POST, answered in `media` with `status`.
fn refused(query: &str, accept: &str, status: &str, media: &str) -> String {
  let body = asks_for(query);
  let length = format!("Content-Length: {}", body.len());
  let head = request("POST /graphql", &[JSON, accept, &length]);
  let mut harness = Harness::new(Options::new());
  harness.feed((head + &body).as_bytes());
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.transport(), TransportState::Open);
  one_error(&harness.take_output(), status, media)
}

/// Each `Accept`, and what a refused document is answered with under it.
const MEDIA: [(&str, &str, &str); 2] = [
  (
    "Accept: application/graphql-response+json",
    "422 Unprocessable Content",
    G,
  ),
  ("Accept: application/json", "422 Unprocessable Content", J),
];

#[test]
fn a_refused_document_follows_the_media() {
  for (accept, status, media) in MEDIA {
    let body = refused("{ nope }", accept, status, media);
    let place = r#""locations":[{"line":1,"column":3}]"#;
    assert!(body.contains(place), "{body}");
  }
}

#[test]
fn a_subscription_needs_a_stream() {
  for (accept, status, media) in MEDIA {
    assert_eq!(
      refused("subscription { ticks }", accept, status, media),
      r#"{"errors":[{"message":"a subscription needs an event stream or a WebSocket"}]}"#
    );
  }
}

#[test]
fn a_field_that_fails_is_a_result() {
  let body = concat!(
    r#"{"errors":[{"message":"no","locations":[{"line":1,"column":3}],"path":["slow"]}],"#,
    r#""data":{"slow":null}}"#
  );
  let length = format!("Content-Length: {}", body.len());
  check(
    Options::new,
    |harness| {
      harness.feed(post(&asks_for("{ slow }")).as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.fail("slow", "no");
    },
    &reply("294 Partial Success", &[NO_STORE, G, &length, VARY], body),
  );
}

#[test]
fn a_foreign_class_is_500() {
  check(
    Options::new,
    |harness| {
      harness.feed(post_hello().as_bytes());
      harness.authenticate(who(Class::Foreign));
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.begun(), 0);
    },
    &reply("500 Internal Server Error", &[NO_STORE, NO_BODY, VARY], ""),
  );
}

#[test]
fn draft_request_and_execution_statuses_for_both_json_media_types() {
  let run = |accept: &str, body: &[u8], fail_field: Option<&str>| -> (u16, String) {
    let length = format!("Content-Length: {}", body.len());
    let mut octets = request("POST /graphql", &[JSON, accept, &length]).into_bytes();
    octets.extend_from_slice(body);
    let mut harness = Harness::new(Options::new());
    harness.feed(&octets);
    harness.authenticate(who(Class::Operator));
    if let Some(field) = fail_field {
      harness.fail(field, "no");
    }
    assert_eq!(harness.transport(), TransportState::Open);
    let status = statuses(&harness)[0];
    let output = harness.take_output();
    let (_, response_body) = output.split_once("\r\n\r\n").expect("a reply has a head");
    (status, response_body.to_owned())
  };

  for accept in [
    "Accept: application/graphql-response+json",
    "Accept: application/json",
  ] {
    let (status, body) = run(accept, b"{", None);
    assert_eq!(status, 400, "{accept} invalid JSON: {body}");
    assert!(!body.contains("\"data\""), "{body}");

    for not_well_formed in [
      br#"{"qeury":"{ hello }"}"#.as_slice(),
      br#"{"query":"{ hello }","variables":[]}"#.as_slice(),
    ] {
      let (status, body) = run(accept, not_well_formed, None);
      assert_eq!(status, 422, "{accept} not well-formed: {body}");
      assert!(!body.contains("\"data\""), "{body}");
    }

    let (status, body) = run(accept, br#"{"query":"{"}"#, None);
    assert_eq!(status, 400, "{accept} document syntax error: {body}");
    assert!(!body.contains("\"data\""), "{body}");

    let (status, body) = run(accept, br#"{"query":"{ nope }"}"#, None);
    assert_eq!(status, 422, "{accept} validation error: {body}");
    assert!(!body.contains("\"data\""), "{body}");

    let (status, body) = run(
      accept,
      br#"{"query":"query A { hello } query B { hello }"}"#,
      None,
    );
    assert_eq!(status, 422, "{accept} ambiguous operation: {body}");
    assert!(!body.contains("\"data\""), "{body}");

    let (status, body) = run(
      accept,
      br#"{"query":"query ($n: Int!) { big(n: $n) }","variables":{"n":null}}"#,
      None,
    );
    assert_eq!(status, 422, "{accept} variable coercion failure: {body}");
    assert!(!body.contains("\"data\""), "{body}");

    let (status, body) = run(accept, br#"{"query":"{ hello }"}"#, None);
    assert_eq!(status, 200, "{accept} ok execution: {body}");
    assert_eq!(body, r#"{"data":{"hello":"world"}}"#);

    let (status, body) = run(accept, br#"{"query":"{ slow }"}"#, Some("slow"));
    assert_eq!(status, 294, "{accept} partial data with errors: {body}");
    assert!(body.contains(r#""data":{"slow":null}"#), "{body}");
    assert!(body.contains(r#""errors":["#), "{body}");

    let (status, body) = run(accept, br#"{"query":"{ strict }"}"#, Some("strict"));
    assert_eq!(status, 294, "{accept} null data with errors: {body}");
    assert!(body.contains(r#""data":null"#), "{body}");
    assert!(body.contains(r#""errors":["#), "{body}");
  }
}

#[test]
fn post_preconditions_block_execution_and_follow_method_rules() {
  let post_with = |body: &str, fields: &[&str]| post_head(body.len(), fields) + body;
  let date = "Wed, 21 Oct 2015 07:28:00 GMT";
  let failed_reply = reply("412 Precondition Failed", &[NO_BODY, VARY], "");

  // 1. A mutation POST with `If-Match: "x"` does not run the resolver and returns 412 with no
  // headers from `Handler::begin`.
  let mut mutation = Harness::new(Options::new());
  mutation.adds("begin", "X-Trace-Id", "7");
  mutation.adds("begin", "Vary", "Accept-Language");
  mutation.adds("begin", "Cache-Control", "public, max-age=60");
  mutation.adds("begin", "Expires", date);
  let body = asks_for("mutation { write(v: 1) }");
  mutation.feed(post_with(&body, &[r#"If-Match: "x""#]).as_bytes());
  mutation.authenticate(who(Class::Operator));
  assert_eq!(mutation.asked(), 0);
  assert_eq!(mutation.ended().len(), 1);
  assert_eq!(mutation.ended()[0].1, EndReason::Closed);
  assert_eq!(mutation.transport(), TransportState::Open);
  assert_eq!(mutation.take_output(), failed_reply);

  // 2. All four tag-precondition cases on POST plus ignored dates, and GET `If-None-Match: *`
  // still gives 304.
  let hello_body = asks_for("{ hello }");
  for header in [
    r#"If-Match: "x""#,
    r#"If-Match: W/"stale""#,
    "If-None-Match: *",
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(post_with(&hello_body, &[header]).as_bytes());
    harness.authenticate(who(Class::Operator));
    assert_eq!(harness.asked(), 0, "{header}");
    assert_eq!(harness.take_output(), failed_reply, "{header}");
  }
  for header in [
    "If-Match: *",
    r#"If-None-Match: "x""#,
    r#"If-None-Match: W/"x""#,
    &format!("If-Modified-Since: {date}"),
    &format!("If-Unmodified-Since: {date}"),
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(post_with(&hello_body, &[header]).as_bytes());
    harness.authenticate(who(Class::Operator));
    assert_eq!(harness.take_output(), hello(G), "{header}");
  }
  let mut get_star = Harness::new(Options::new());
  get_star.feed(
    request(
      "GET /graphql?query=%7B%20hello%20%7D",
      &["If-None-Match: *"],
    )
    .as_bytes(),
  );
  get_star.authenticate(who(Class::Operator));
  assert_eq!(
    get_star.take_output(),
    reply("304 Not Modified", &[NO_STORE, VARY], "")
  );

  // 3. Requests refused without preconditions ignore preconditions (RFC 9110 §13.2.1).
  let refused_posts = [
    (asks_for("{ nope }"), Class::Operator),
    (
      asks_for("query A { hello } query B { hello }"),
      Class::Operator,
    ),
    (
      r#"{"query":"query($n:Int!){big(n:$n)}","variables":{"n":null}}"#.to_owned(),
      Class::Operator,
    ),
    (asks_for("{__schema{queryType{name}}}"), Class::Incurious),
  ];
  for (req_body, class) in refused_posts {
    let mut without = Harness::new(Options::new());
    without.feed(post_with(&req_body, &[]).as_bytes());
    without.authenticate(who(class));
    let mut with = Harness::new(Options::new());
    with.feed(post_with(&req_body, &[r#"If-Match: "x""#]).as_bytes());
    with.authenticate(who(class));
    assert_eq!(with.take_output(), without.take_output(), "{req_body}");
  }

  // 4. Streaming POST (`Accept: text/event-stream`) returns 412 without opening a source,
  // running a resolver, or beginning an SSE stream (including 200 error streams).
  let stream_post = |req_body: &str, header: &str| {
    let length = format!("Content-Length: {}", req_body.len());
    request(
      "POST /graphql",
      &[JSON, "Accept: text/event-stream", &length, header],
    ) + req_body
  };
  for header in [r#"If-Match: "x""#, "If-None-Match: *"] {
    let sub_body = asks_for("subscription { ticks }");
    let mut sub = Harness::new(Options::new());
    sub.feed(stream_post(&sub_body, header).as_bytes());
    sub.authenticate(who(Class::Operator));
    assert!(sub.asked_sources().is_empty(), "sub {header}");
    assert_eq!(sub.ended().len(), 1, "sub {header}");
    assert_eq!(sub.ended()[0].1, EndReason::Closed, "sub {header}");
    assert_eq!(sub.take_output(), failed_reply, "sub {header}");

    let mut mut_stream = Harness::new(Options::new());
    mut_stream.feed(stream_post(&body, header).as_bytes());
    mut_stream.authenticate(who(Class::Operator));
    assert_eq!(mut_stream.asked(), 0, "mut {header}");
    assert_eq!(mut_stream.take_output(), failed_reply, "mut {header}");

    let err_body = asks_for("{ nope }");
    let mut err_stream = Harness::new(Options::new());
    err_stream.feed(stream_post(&err_body, header).as_bytes());
    err_stream.authenticate(who(Class::Operator));
    assert_eq!(err_stream.asked(), 0, "err {header}");
    assert_eq!(err_stream.take_output(), failed_reply, "err {header}");
  }

  // 5. WebSocket upgrade is unaffected by conditional headers.
  let mut ws = Harness::new(Options::new());
  ws.feed(
    upgrade_with(&[
      "Connection: Upgrade",
      OFFER,
      r#"If-Match: "x""#,
      "If-None-Match: *",
    ])
    .as_bytes(),
  );
  assert_eq!(ws.take_output(), SWITCHED);
}
