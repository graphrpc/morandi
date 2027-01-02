//! Protocol conformance checks for GraphQL over HTTP, `graphql-transport-ws`, and distinct-mode
//! GraphQL over SSE.

use graphql_http_proto::{EndReason, Options, TransportState};

use crate::{
  app::{Class, SourceStep, TestValue},
  harness::{Event, Frame, Harness, Seen, closes, done, next, tick, ticks, who},
  reply::{
    ACCEPT, ACCEPT_G, CLOSE, G, GET_J, J, JSON, NO_BODY, NO_STORE, SWITCHED, VARY, asks_for, hello,
    one_error, post, post_head, reply, request, statuses, unsupported, upgrade_with,
  },
};

const INIT: &str = r#"{"type":"connection_init"}"#;
const ACK: &str = r#"{"type":"connection_ack"}"#;
const SSE_EXACT: &str = "Accept: text/event-stream";
const SSE_KEEPALIVE: &str = ":\n\n";
const SSE_COMPLETE: &str = "event: complete\ndata:\n\n";

fn post_with(body: &[u8], fields: &[&str]) -> Vec<u8> {
  let length = format!("Content-Length: {}", body.len());
  let mut all = Vec::with_capacity(fields.len() + 1);
  all.extend_from_slice(fields);
  all.push(&length);
  let mut octets = request("POST /graphql", &all).into_bytes();
  octets.extend_from_slice(body);
  octets
}

fn sse_head() -> String {
  reply(
    "200 OK",
    &[
      "Cache-Control: no-cache",
      "Content-Type: text/event-stream; charset=utf-8",
      "Transfer-Encoding: chunked",
      VARY,
    ],
    "",
  )
}

fn decode_chunks(mut body: &str) -> Vec<&str> {
  let mut out = Vec::new();
  while let Some((size, rest)) = body.split_once("\r\n") {
    let size = usize::from_str_radix(size, 16).expect("hex chunk size");
    let (chunk, rest) = rest.split_at(size);
    out.push(chunk);
    body = rest.strip_prefix("\r\n").expect("chunk trailing CRLF");
    if size == 0 {
      assert!(
        body.is_empty(),
        "trailing bytes after final chunk: {body:?}"
      );
      break;
    }
  }
  out
}

#[test]
fn utf8_requests_and_responses_with_and_without_charset() {
  // Multi-byte UTF-8 inside the query document, both with explicit `charset=utf-8` and with
  // charset omitted (UTF-8 assumed).
  let body = r#"{"query":"#.to_owned() + r##""# 🏃🏊 café\n{ hello }""## + "}";
  for content_type in [JSON, "Content-Type: application/json; charset=utf-8"] {
    for (accept, media) in [(ACCEPT_G, G), ("Accept: application/json", J)] {
      let mut harness = Harness::new(Options::new());
      harness.feed(&post_with(body.as_bytes(), &[content_type, accept]));
      harness.authenticate(who(Class::Operator));
      let output = harness.take_output();
      assert_eq!(output, hello(media), "{content_type} / {accept}");
      assert_eq!(harness.transport(), TransportState::Open);
    }
  }
}

#[test]
fn get_extensions_and_literal_second_question_mark() {
  // Valid JSON object `extensions` over GET succeeds.
  let mut harness = Harness::new(Options::new());
  harness.feed(
    request(
      "GET /graphql?query=%7B%20hello%20%7D&extensions=%7B%22trace%22%3Atrue%7D",
      &[ACCEPT_G],
    )
    .as_bytes(),
  );
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.take_output(), hello(&format!("{NO_STORE}\r\n{G}")));

  // A literal second `?` inside the query component is preserved rather than truncating the query.
  let mut harness = Harness::new(Options::new());
  harness.feed(
    request(
      "GET /graphql?query=%23why?still-comment%0A%7B%20hello%20%7D",
      &[],
    )
    .as_bytes(),
  );
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.take_output(), hello(GET_J));

  // Invalid `extensions` over GET: non-object JSON is 422, unparseable JSON is 400.
  for (target, status) in [
    (
      "GET /graphql?query=%7B%20hello%20%7D&extensions=1",
      "422 Unprocessable Content",
    ),
    (
      "GET /graphql?query=%7B%20hello%20%7D&extensions=%7B",
      "400 Bad Request",
    ),
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(request(target, &[]).as_bytes());
    harness.authenticate(who(Class::Operator));
    one_error(&harness.take_output(), status, GET_J);
  }
}

#[test]
fn get_selects_named_mutation_vs_named_query() {
  let doc = "query%20Q%7Bhello%7D%20mutation%20M%7Bwrite(v%3A1)%7D";

  // Selecting the query operation over GET succeeds.
  let mut ok = Harness::new(Options::new());
  ok.feed(request(&format!("GET /graphql?query={doc}&operationName=Q"), &[]).as_bytes());
  ok.authenticate(who(Class::Operator));
  assert_eq!(ok.take_output(), hello(GET_J));

  // Selecting the mutation operation over GET is rejected with 405 and `Allow: POST` without
  // invoking any resolver.
  let mut refused = Harness::new(Options::new());
  refused.feed(request(&format!("GET /graphql?query={doc}&operationName=M"), &[]).as_bytes());
  refused.authenticate(who(Class::Operator));
  let body = r#"{"errors":[{"message":"Cannot perform mutations over GET"}]}"#;
  let length = format!("Content-Length: {}", body.len());
  assert_eq!(
    refused.take_output(),
    reply(
      "405 Method Not Allowed",
      &["Allow: POST", GET_J, &length, VARY],
      body
    )
  );
  assert_eq!(refused.asked(), 0);
}

#[test]
fn content_type_parameter_reordering_quoting_and_trailing_charset() {
  let body = asks_for("{ hello }");
  for content_type in [
    "Content-Type: application/json; charset=utf-8; v=1",
    "Content-Type: application/json; v=1; charset=utf-8",
    "Content-Type: application/json; v=1",
    r#"Content-Type: application/json; charset="utf-8""#,
    r#"Content-Type: application/json; v=1; charset="UTF-8""#,
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(&post_with(body.as_bytes(), &[content_type, ACCEPT_G]));
    harness.authenticate(who(Class::Operator));
    assert_eq!(harness.take_output(), hello(G), "{content_type}");
  }

  for bad in [
    r#"Content-Type: application/json; v=1; charset="iso-8859-1""#,
    "Content-Type: application/json; v=1; charset='utf-8'",
    "Content-Type: application/json; charset=utf-16",
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(&post_with(body.as_bytes(), &[bad, ACCEPT_G]));
    assert_eq!(harness.take_output(), unsupported(), "{bad}");
    assert_eq!(harness.questions(), 0, "{bad}");
  }
}

#[test]
fn post_object_extensions_accepted_for_both_json_media_types() {
  let body = r#"{"query":"{ hello }","extensions":{"trace":true,"nested":[1,2]}}"#;
  for (accept, media) in [(ACCEPT_G, G), ("Accept: application/json", J)] {
    let mut harness = Harness::new(Options::new());
    harness.feed(&post_with(body.as_bytes(), &[JSON, accept]));
    harness.authenticate(who(Class::Operator));
    assert_eq!(harness.take_output(), hello(media), "{accept}");
  }
}

#[test]
fn accept_wildcard_zero_quoted_charset_and_preference_order() {
  let body = asks_for("{ hello }");

  // Unacceptable `Accept` headers return 406 before authenticating or starting the operation.
  for accept in [
    "*/*;q=0",
    "application/*;q=0, */*;q=1",
    "application/xml, application/graphql-response+json;q=0",
    r#"application/json; v=1; charset="iso-8859-1""#,
    "application/json; v=1; charset='utf-8'",
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(
      request(
        "GET /graphql?query=%7Bhello%7D",
        &[&format!("Accept: {accept}")],
      )
      .as_bytes(),
    );
    assert_eq!(
      harness.take_output(),
      reply("406 Not Acceptable", &[ACCEPT, NO_BODY, VARY], ""),
      "{accept}"
    );
    assert_eq!(harness.questions(), 0, "{accept}");
  }

  // Quoted UTF-8 charset and explicit q-weight/specificity preference ordering.
  let negotiated = [
    (r#"application/json; charset="utf-8""#, J),
    (
      "application/graphql-response+json, application/json;q=0.9",
      G,
    ),
    (
      "application/graphql-response+json;q=0.1, application/json",
      J,
    ),
    ("application/json;q=0, */*;q=1", G),
    (
      "application/graphql-response+json;q=0.2, application/*;q=0.8",
      J,
    ),
    ("*/*;q=0.2, application/graphql-response+json;q=0.8", G),
  ];
  for (accept, media) in negotiated {
    let mut harness = Harness::new(Options::new());
    harness.feed(&post_with(
      body.as_bytes(),
      &[JSON, &format!("Accept: {accept}")],
    ));
    harness.authenticate(who(Class::Operator));
    assert_eq!(harness.take_output(), hello(media), "{accept}");
  }
}

#[test]
fn non_graphql_errors_never_use_graphql_response_media_type() {
  // 415 (unsupported Content-Type) with Accept: application/graphql-response+json.
  let mut h415 = Harness::new(Options::new());
  h415.feed(
    request(
      "POST /graphql",
      &["Content-Type: text/plain", ACCEPT_G, NO_BODY],
    )
    .as_bytes(),
  );
  let out415 = h415.take_output();
  assert!(out415.starts_with("HTTP/1.1 415 "), "{out415}");
  assert!(
    !out415.contains("application/graphql-response+json"),
    "{out415}"
  );

  // 413 (body over declared limit) with Accept: application/graphql-response+json.
  let mut h413 = Harness::new(Options::new());
  h413.feed(
    request(
      "POST /graphql",
      &[JSON, ACCEPT_G, "Content-Length: 1048577"],
    )
    .as_bytes(),
  );
  let out413 = h413.take_output();
  assert!(out413.starts_with("HTTP/1.1 413 "), "{out413}");
  assert!(
    !out413.contains("application/graphql-response+json"),
    "{out413}"
  );

  // 408 (stalled request body) with Accept: application/graphql-response+json.
  let mut h408 = Harness::new(Options::new());
  h408.feed(post_head(10, &[]).as_bytes());
  h408.authenticate(who(Class::Operator));
  h408.advance(30_000);
  let out408 = h408.take_output();
  assert!(out408.starts_with("HTTP/1.1 408 "), "{out408}");
  assert!(
    !out408.contains("application/graphql-response+json"),
    "{out408}"
  );

  // 431 (oversized header) with Accept: application/graphql-response+json.
  let long = format!("X-Pad: {}", "a".repeat(17_000));
  let mut h431 = Harness::new(Options::new());
  h431.feed(request("GET /graphql?query=%7Bhello%7D", &[ACCEPT_G, &long]).as_bytes());
  let out431 = h431.take_output();
  assert!(out431.starts_with("HTTP/1.1 431 "), "{out431}");
  assert!(
    !out431.contains("application/graphql-response+json"),
    "{out431}"
  );

  // 500 (unanswerable foreign class) with Accept: application/graphql-response+json.
  let mut h500 = Harness::new(Options::new());
  h500.feed(post(&asks_for("{ hello }")).as_bytes());
  h500.authenticate(who(Class::Foreign));
  let out500 = h500.take_output();
  assert!(out500.starts_with("HTTP/1.1 500 "), "{out500}");
  assert!(
    !out500.contains("application/graphql-response+json"),
    "{out500}"
  );

  // 503 (refusing connection) with Accept: application/graphql-response+json.
  let mut h503 = Harness::refusing(Options::new());
  h503.feed(request("GET /graphql?query=%7Bhello%7D", &[ACCEPT_G]).as_bytes());
  let out503 = h503.take_output();
  assert!(out503.starts_with("HTTP/1.1 503 "), "{out503}");
  assert!(
    !out503.contains("application/graphql-response+json"),
    "{out503}"
  );
}

#[test]
fn post_wrong_type_parameters_return_422_for_all_invalid_shapes() {
  let invalid_bodies = [
    // Missing or wrong-typed `query`
    r#"{"qeury":"{ hello }"}"#,
    r#"{"query":{"a":1}}"#,
    r#"{"query":0}"#,
    r#"{"query":false}"#,
    r#"{"query":["array"]}"#,
    r#"{"query":null}"#,
    // Wrong-typed `operationName`
    r#"{"query":"{ hello }","operationName":{"a":1}}"#,
    r#"{"query":"{ hello }","operationName":0}"#,
    r#"{"query":"{ hello }","operationName":false}"#,
    r#"{"query":"{ hello }","operationName":["array"]}"#,
    // Wrong-typed `variables`
    r#"{"query":"{ hello }","variables":"str"}"#,
    r#"{"query":"{ hello }","variables":0}"#,
    r#"{"query":"{ hello }","variables":false}"#,
    r#"{"query":"{ hello }","variables":["array"]}"#,
    // Wrong-typed `extensions`
    r#"{"query":"{ hello }","extensions":"str"}"#,
    r#"{"query":"{ hello }","extensions":0}"#,
    r#"{"query":"{ hello }","extensions":false}"#,
    r#"{"query":"{ hello }","extensions":["array"]}"#,
  ];

  for body in invalid_bodies {
    for (accept, media) in [(ACCEPT_G, G), ("Accept: application/json", J)] {
      let mut harness = Harness::new(Options::new());
      harness.feed(&post_with(body.as_bytes(), &[JSON, accept]));
      harness.authenticate(who(Class::Operator));
      one_error(&harness.take_output(), "422 Unprocessable Content", media);
      assert_eq!(harness.begun(), 0, "{body}");
    }
  }
}

#[test]
fn oversized_get_uri_is_rejected_with_414() {
  let long_uri = format!("GET /graphql?query={}", "a".repeat(17_000));
  let mut harness = Harness::new(Options::new());
  harness.feed(request(&long_uri, &[ACCEPT_G]).as_bytes());
  let out = harness.take_output();
  assert!(
    out.starts_with("HTTP/1.1 414 URI Too Long\r\n"),
    "expected 414 URI Too Long for oversized URI, got: {out}"
  );
  assert!(!out.contains("application/graphql-response+json"), "{out}");
  assert_eq!(harness.questions(), 0);
  assert_eq!(harness.transport(), TransportState::Lingering);
}

#[test]
fn ws_subprotocol_matching_is_case_sensitive() {
  // Exact match amid whitespace and other tokens succeeds.
  let mut ok = Harness::new(Options::new());
  ok.feed(
    upgrade_with(&[
      "Connection: Upgrade",
      "Sec-WebSocket-Protocol: other,  graphql-transport-ws , another",
    ])
    .as_bytes(),
  );
  assert_eq!(ok.take_output(), SWITCHED);
  assert_eq!(statuses(&ok), [101]);

  // Uppercase or prefix-matching subprotocol tokens are NOT accepted and close 4406.
  for offer in [
    "Sec-WebSocket-Protocol: GRAPHQL-TRANSPORT-WS",
    "Sec-WebSocket-Protocol: graphql-transport-ws-extra",
    "Sec-WebSocket-Protocol: other, GRAPHQL-TRANSPORT-WS",
  ] {
    let mut harness = Harness::new(Options::new());
    harness.feed(upgrade_with(&["Connection: Upgrade", offer]).as_bytes());
    let output = harness.output();
    assert!(
      !output
        .windows(b"Sec-WebSocket-Protocol".len())
        .any(|w| w.eq_ignore_ascii_case(b"Sec-WebSocket-Protocol")),
      "must not negotiate unsupported subprotocol for {offer}"
    );
    assert_eq!(
      harness.raised(Event::WsClosed { code: 4_406 }),
      1,
      "{offer}"
    );
  }
}

#[test]
fn ws_multiplexes_concurrent_subscriptions_and_query_interleaved() {
  let mut harness = Harness::acked(Options::new());
  harness.subscribe("sub-a", "subscription { ticks }");
  harness.subscribe("sub-b", "subscription { ticks }");
  harness.subscribe("q-1", "{ slow }");
  let sources = harness.asked_sources();
  assert_eq!(sources.len(), 2);
  let (sub_a, sub_b) = (sources[0], sources[1]);

  harness.give(sub_b, TestValue::Int(10));
  harness.give(sub_a, TestValue::Int(1));
  harness.answer("slow", TestValue::Text("done".to_owned()));
  harness.give(sub_a, TestValue::Int(2));
  harness.give(sub_b, TestValue::Int(20));

  assert_eq!(
    harness.ws_frames(),
    [
      tick("sub-b", 10),
      tick("sub-a", 1),
      next("q-1", r#"{"data":{"slow":"done"}}"#),
      done("q-1"),
      tick("sub-a", 2),
      tick("sub-b", 20),
    ]
  );
  harness.complete("sub-a");
  harness.complete("sub-b");
  assert!(harness.ws_frames().is_empty());
  assert_eq!(harness.transport(), TransportState::Open);
}

#[test]
fn ws_init_timeout_does_not_fire_while_authentication_is_pending() {
  let mut harness = Harness::up(Options::new());
  harness.send(INIT);
  assert!(matches!(harness.actions(), [Seen::Init { .. }]));

  // Advance well past the default 3,000 ms connection_init wait timeout while auth is still in
  // flight: the socket must NOT close with 4408.
  harness.advance(10_000);
  assert!(harness.ws_frames().is_empty());
  assert_eq!(harness.raised(Event::WsClosed { code: 4_408 }), 0);
  assert_eq!(harness.transport(), TransportState::Open);

  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.ws_frames(), [Frame::Text(ACK.to_owned())]);

  harness.subscribe("1", "{ hello }");
  assert_eq!(
    harness.ws_frames(),
    [next("1", r#"{"data":{"hello":"world"}}"#), done("1")]
  );
}

#[test]
fn ws_unsolicited_pong_with_payload_ignored_in_every_state() {
  let pong = r#"{"type":"pong","payload":{"hb":1,"nested":["x"]}}"#;

  // Before connection_init, while authenticating, and after connection_ack.
  let mut harness = Harness::up(Options::new());
  harness.send(pong);
  assert!(harness.ws_frames().is_empty());
  assert_eq!(harness.transport(), TransportState::Open);

  harness.send(INIT);
  harness.send(pong);
  assert!(harness.ws_frames().is_empty());

  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.ws_frames(), [Frame::Text(ACK.to_owned())]);

  harness.send(pong);
  assert!(harness.ws_frames().is_empty());
  assert_eq!(harness.transport(), TransportState::Open);
}

#[test]
fn ws_duplicate_id_closes_4409_for_inflight_query_and_mutation() {
  // Duplicate ID while a single-result query is still in flight.
  let mut query_h = Harness::acked(Options::new());
  query_h.subscribe("q1", "{ slow }");
  query_h.subscribe("q1", "{ hello }");
  assert_eq!(
    query_h.ws_frames(),
    [Frame::Close(
      4_409,
      "Subscriber for q1 already exists".to_owned()
    )]
  );
  assert_eq!(query_h.begun(), 1);

  // Duplicate ID while a mutation is still in flight.
  let mut mut_h = Harness::acked(Options::new());
  mut_h.subscribe("m1", "mutation { write(v: 1) }");
  mut_h.subscribe("m1", "{ hello }");
  assert_eq!(
    mut_h.ws_frames(),
    [Frame::Close(
      4_409,
      "Subscriber for m1 already exists".to_owned()
    )]
  );
  assert_eq!(mut_h.begun(), 1);
}

#[test]
fn ws_subscribe_honors_operation_name_variables_extensions_and_nulls() {
  let mut harness = Harness::acked(Options::new());
  let doc = "query A($n: Int!) { big(n: $n) } query B { hello }";

  harness.send(&format!(
    r#"{{"id":"a","type":"subscribe","payload":{{"query":"{doc}","operationName":"A","variables":{{"n":3}},"extensions":{{"trace":true}}}}}}"#
  ));
  assert_eq!(
    harness.ws_frames(),
    [next("a", r#"{"data":{"big":"xxx"}}"#), done("a")]
  );

  harness.send(&format!(
    r#"{{"id":"b","type":"subscribe","payload":{{"query":"{doc}","operationName":"B","variables":null,"extensions":null}}}}"#
  ));
  assert_eq!(
    harness.ws_frames(),
    [next("b", r#"{"data":{"hello":"world"}}"#), done("b")]
  );

  harness.send(
    r#"{"id":"c","type":"subscribe","payload":{"query":"{ hello }","operationName":null,"variables":null,"extensions":null}}"#,
  );
  assert_eq!(
    harness.ws_frames(),
    [next("c", r#"{"data":{"hello":"world"}}"#), done("c")]
  );
}

#[test]
fn ws_client_complete_cancels_pending_single_result_query_without_echo() {
  let mut harness = Harness::acked(Options::new());
  harness.subscribe("q1", "{ slow }");
  assert_eq!(harness.asked(), 1);
  harness.complete("q1");
  assert_eq!(harness.ended().len(), 1);
  assert_eq!(harness.ended()[0].1, EndReason::Cancelled);
  assert!(harness.ws_frames().is_empty());

  // A late answer after client cancellation produces neither `next` nor `complete`.
  harness.answer("slow", TestValue::Text("late".to_owned()));
  assert!(harness.ws_frames().is_empty());

  // Reusing the completed ID works on the same open socket.
  harness.subscribe("q1", "{ hello }");
  assert_eq!(
    harness.ws_frames(),
    [next("q1", r#"{"data":{"hello":"world"}}"#), done("q1")]
  );
}

#[test]
fn ws_complete_before_connection_ack_is_ignored() {
  let mut harness = Harness::up(Options::new());
  harness.complete("ghost-1");
  assert!(harness.ws_frames().is_empty());
  assert_eq!(harness.transport(), TransportState::Open);

  harness.send(INIT);
  harness.complete("ghost-2");
  assert!(harness.ws_frames().is_empty());

  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.ws_frames(), [Frame::Text(ACK.to_owned())]);
}

#[test]
fn ws_client_sending_server_only_message_types_closes_4400() {
  for bad in [
    r#"{"type":"connection_ack"}"#,
    r#"{"id":"1","type":"error","payload":[]}"#,
    r#"{"id":"1","type":"next","payload":{}}"#,
    r#"{"type":"ping","payload":123}"#,
    r#"{"type":"pong","payload":[]}"#,
    r#"{"type":"connection_init","payload":"bad"}"#,
  ] {
    let mut harness = Harness::acked(Options::new());
    harness.send(bad);
    assert_eq!(harness.ws_frames(), [closes(4_400)], "{bad}");
  }
}

#[test]
fn sse_get_query_with_variables_and_partial_field_error_stream() {
  // GET query with variables and operationName over distinct-mode SSE.
  let mut get_h = Harness::new(Options::new());
  get_h.feed(
    request(
      "GET /graphql?query=query%20Q(%24n%3AInt!)%7Bbig(n%3A%24n)%7D&operationName=Q&variables=%7B%22n%22%3A2%7D",
      &[SSE_EXACT],
    )
    .as_bytes(),
  );
  get_h.authenticate(who(Class::Operator));
  let out = get_h.take_output();
  let body = out.strip_prefix(&sse_head()).expect("SSE 200 response");
  assert_eq!(
    decode_chunks(body),
    [
      SSE_KEEPALIVE,
      "event: next\ndata: {\"data\":{\"big\":\"xx\"}}\n\n",
      SSE_COMPLETE,
      ""
    ]
  );

  // Partial execution error over distinct-mode SSE emits `event: next` with both `errors` and
  // `data`, followed by `event: complete` carrying an empty `data:` line.
  let mut err_h = Harness::new(Options::new());
  let req_body = asks_for("{ slow }");
  err_h.feed(&post_with(req_body.as_bytes(), &[JSON, SSE_EXACT]));
  err_h.authenticate(who(Class::Operator));
  err_h.fail("slow", "boom");
  let out = err_h.take_output();
  let body = out.strip_prefix(&sse_head()).expect("SSE 200 response");
  let chunks = decode_chunks(body);
  assert_eq!(chunks.len(), 4, "{chunks:?}");
  assert_eq!(chunks[0], SSE_KEEPALIVE);
  assert!(
    chunks[1].starts_with("event: next\ndata: "),
    "{}",
    chunks[1]
  );
  assert!(chunks[1].contains(r#""message":"boom""#), "{}", chunks[1]);
  assert!(
    chunks[1].contains(r#""data":{"slow":null}"#),
    "{}",
    chunks[1]
  );
  assert_eq!(chunks[2], SSE_COMPLETE);
  assert_eq!(chunks[3], "");
}

#[test]
fn sse_subscription_and_http_get_with_close_header() {
  // Sanity check that an SSE subscription over GET with `Connection: close` still terminates
  // cleanly with `event: complete` carrying empty `data:`.
  let mut harness = Harness::new(Options::new());
  harness.source("ticks", ticks(&[7]).chain([SourceStep::End]));
  harness.feed(
    request(
      "GET /graphql?query=subscription%7Bticks%7D",
      &[SSE_EXACT, CLOSE],
    )
    .as_bytes(),
  );
  harness.authenticate(who(Class::Operator));
  let out = harness.take_output();
  let expected_head = reply(
    "200 OK",
    &[
      "Cache-Control: no-cache",
      "Content-Type: text/event-stream; charset=utf-8",
      "Transfer-Encoding: chunked",
      VARY,
      CLOSE,
    ],
    "",
  );
  let body = out
    .strip_prefix(&expected_head)
    .unwrap_or_else(|| panic!("unexpected SSE close head: {out}"));
  assert_eq!(
    decode_chunks(body),
    [
      SSE_KEEPALIVE,
      "event: next\ndata: {\"data\":{\"ticks\":7}}\n\n",
      SSE_COMPLETE,
      ""
    ]
  );
  assert_eq!(harness.transport(), TransportState::CloseAfterFlush);
}
