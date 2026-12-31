//! What one request and one result may cost.

use core::{num::NonZeroU32, time::Duration};

use graphql_http_proto::{EndReason, LimitKind, Options, TransportState};

use crate::{
  app::{Class, SourceStep, TestValue},
  harness::{Event, Harness, assert_output, check, closes, done, failed, next, who},
  reply::{
    ACCEPT_G, CLOSE, G, JSON, NO_BODY, NO_STORE, VARY, asks_for, hello, one_error, post, reply,
    request, statuses,
  },
};

#[test]
fn a_document_has_a_limit() {
  for (length, admitted) in [(131_073, false), (131_072, true)] {
    let query = format!("{{ hello }}{}", " ".repeat(length - "{ hello }".len()));
    let mut harness = Harness::new(Options::new());
    harness.feed(post(&asks_for(&query)).as_bytes());
    harness.authenticate(who(Class::Operator));
    if admitted {
      assert_eq!(harness.take_output(), hello(G));
    } else {
      one_error(&harness.take_output(), "400 Bad Request", G);
    }
  }
}

fn hit(harness: &Harness, limit: LimitKind) -> bool {
  harness.events().contains(&Event::LimitHit { limit })
}

#[test]
fn a_result_has_a_limit() {
  let result = |n: usize| {
    let mut harness = Harness::new(Options::new());
    harness.feed(post(&asks_for(&format!("{{ big(n: {n}) }}"))).as_bytes());
    harness.authenticate(who(Class::Operator));
    harness
  };

  let mut harness = result(16_777_197);
  let output = harness.take_output();
  let (head, body) = output.split_once("\r\n\r\n").unwrap();
  assert!(head.contains("\r\nContent-Length: 16777216\r\n"), "{head}");
  assert_eq!(body.len(), 16_777_216);
  assert_eq!(statuses(&harness), [200]);

  let harness = result(16_777_198);
  assert_output(
    &harness,
    &reply("500 Internal Server Error", &[NO_STORE, NO_BODY, VARY], ""),
    "one octet too many",
  );
  assert_eq!(harness.ended()[0].1, EndReason::Failed);
  assert!(hit(&harness, LimitKind::ResponseBytes));
  assert_eq!(harness.transport(), TransportState::Open);
}

/// The head of a chunked POST.
fn chunked() -> String {
  request(
    "POST /graphql",
    &[JSON, ACCEPT_G, "Transfer-Encoding: chunked"],
  )
}

#[test]
fn chunked_content_over_the_limit_is_413() {
  let chunk = format!("10000\r\n{}\r\n", "a".repeat(65_536));
  check(
    Options::new,
    |harness| {
      harness.feed(chunked().as_bytes());
      harness.authenticate(who(Class::Operator));
      for _ in 0..16 {
        harness.feed(chunk.as_bytes());
        assert_eq!(harness.transport(), TransportState::Open);
      }
      harness.feed(b"1\r\na\r\n");
      assert_eq!(harness.transport(), TransportState::Lingering);
      assert!(hit(harness, LimitKind::RequestBody));
    },
    &reply("413 Content Too Large", &[NO_BODY, VARY, CLOSE], ""),
  );
}

#[test]
fn chunk_framing_has_a_budget() {
  check(
    || Options::new().with_max_chunk_framing_bytes(64),
    |harness| {
      harness.feed(chunked().as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.feed(format!("1;x={}\r\na\r\n", "a".repeat(100)).as_bytes());
      assert!(hit(harness, LimitKind::ChunkFraming));
    },
    &reply("400 Bad Request", &[NO_BODY, VARY, CLOSE], ""),
  );
}

#[test]
fn generated_error_bodies_respect_response_bytes_max() {
  let small = NonZeroU32::new(16).unwrap();
  let options = || Options::new().with_response_bytes_max(small);

  let mut malformed = Harness::new(options());
  malformed.feed(post("{}").as_bytes());
  malformed.authenticate(who(Class::Operator));
  let output = malformed.take_output();
  let (_, body) = output.split_once("\r\n\r\n").expect("a reply has a head");
  assert!(
    body.len() <= 16,
    "malformed POST body exceeded response_bytes_max: {} bytes ({body})",
    body.len()
  );

  let mut get_mutation = Harness::new(options());
  get_mutation.feed(request("GET /graphql?query=mutation%7Bwrite%7D", &[]).as_bytes());
  get_mutation.authenticate(who(Class::Operator));
  let output = get_mutation.take_output();
  let (_, body) = output.split_once("\r\n\r\n").expect("a reply has a head");
  assert!(
    body.len() <= 16,
    "refused GET mutation body exceeded response_bytes_max: {} bytes ({body})",
    body.len()
  );

  let mut sse = Harness::new(options());
  let body = asks_for("{ big(n: 100) }");
  let length = format!("Content-Length: {}", body.len());
  let req = request(
    "POST /graphql",
    &[JSON, &length, "Accept: text/event-stream"],
  ) + &body;
  sse.feed(req.as_bytes());
  sse.authenticate(who(Class::Operator));
  let output = sse.take_output();
  for line in output.lines() {
    if let Some(payload) = line.strip_prefix("data: ") {
      assert!(
        payload.len() <= 16,
        "SSE fallback payload exceeded response_bytes_max: {} bytes ({payload})",
        payload.len()
      );
    }
  }
}

#[test]
fn websocket_generated_error_frames_respect_response_bytes_max() {
  let small = NonZeroU32::new(16).unwrap();
  let options = || Options::new().with_response_bytes_max(small);
  let limit_hit = Event::LimitHit {
    limit: LimitKind::ResponseBytes,
  };

  // Fallback for an oversized result exceeds `response_bytes_max`: closes 4500 without sending it.
  let mut oversized = Harness::acked(options());
  oversized.subscribe("1", "{ big(n: 100) }");
  assert_eq!(oversized.ws_frames(), [closes(4_500)]);
  assert_eq!(oversized.raised(limit_hit), 1);

  // Per-socket operation limit error exceeds `response_bytes_max`: closes 4500 without sending it.
  let mut full = Harness::acked(options());
  for id in 0..32 {
    full.subscribe(&id.to_string(), "subscription { ticks }");
  }
  full.subscribe("32", "subscription { ticks }");
  assert_eq!(full.ws_frames(), [closes(4_500)]);
  assert_eq!(
    full.raised(Event::LimitHit {
      limit: LimitKind::Operations,
    }),
    1
  );
  assert_eq!(full.raised(limit_hit), 1);

  // Drain cut error exceeds `response_bytes_max`: closes with the drain code without sending it.
  let mut drained = Harness::acked(options().with_drain_timeout(Duration::from_secs(1)));
  drained.subscribe("m", "mutation { write(v: 1) }");
  let ticket = drained.last_ticket();
  drained.revoke(ticket, "withdrawn");
  drained.advance(1_000);
  assert_eq!(drained.ws_frames(), [closes(4_403)]);
  assert_eq!(drained.raised(limit_hit), 1);
}

#[test]
fn a_mutation_over_each_transport_with_small_response_bytes_max() {
  const ALIAS: &str = "long_alias_that_pushes_the_mutation_result_over_fifty_seven_bytes";
  let mutation = format!("mutation {{ {ALIAS}: write(v: 1) }}");
  let limit_hit = Event::LimitHit {
    limit: LimitKind::ResponseBytes,
  };

  // 1. Single HTTP JSON response: oversized mutation answers 500 with empty body (no data-less JSON).
  let mut http = Harness::new(Options::new().with_response_bytes_max(NonZeroU32::new(57).unwrap()));
  http.feed(post(&asks_for(&mutation)).as_bytes());
  http.authenticate(who(Class::Operator));
  http.answer(ALIAS, TestValue::Int(1));
  assert_output(
    &http,
    &reply("500 Internal Server Error", &[NO_STORE, NO_BODY, VARY], ""),
    "single HTTP mutation over response_bytes_max",
  );
  assert_eq!(http.ended()[0].1, EndReason::Failed);
  assert_eq!(http.raised(limit_hit), 1);

  // Pre-execution refusal over HTTP stays without `data`.
  let mut get_mutation =
    Harness::new(Options::new().with_response_bytes_max(NonZeroU32::new(128).unwrap()));
  get_mutation.feed(request("GET /graphql?query=mutation%7Bwrite%7D", &[]).as_bytes());
  get_mutation.authenticate(who(Class::Operator));
  let output = get_mutation.take_output();
  let (_, body) = output.split_once("\r\n\r\n").expect("a reply has a head");
  assert_eq!(
    body,
    r#"{"errors":[{"message":"Cannot perform mutations over GET"}]}"#
  );

  // 2. HTTP event stream (SSE): oversized mutation writes `data: null` when 57 bytes fit,
  // and ends the stream unannounced at 56 bytes.
  let body = asks_for(&mutation);
  let length = format!("Content-Length: {}", body.len());
  let req = request(
    "POST /graphql",
    &[JSON, &length, "Accept: text/event-stream"],
  ) + &body;
  let mut sse_fits =
    Harness::new(Options::new().with_response_bytes_max(NonZeroU32::new(57).unwrap()));
  sse_fits.feed(req.as_bytes());
  sse_fits.authenticate(who(Class::Operator));
  sse_fits.answer(ALIAS, TestValue::Int(1));
  let output = sse_fits.take_output();
  assert!(
    output.contains(r#"data: {"data":null,"errors":[{"message":"response too large"}]}"#),
    "{output}"
  );
  assert!(output.contains("event: complete\ndata:\n\n"), "{output}");
  assert_eq!(sse_fits.raised(limit_hit), 1);

  let mut sse_tight =
    Harness::new(Options::new().with_response_bytes_max(NonZeroU32::new(56).unwrap()));
  sse_tight.feed(req.as_bytes());
  sse_tight.authenticate(who(Class::Operator));
  sse_tight.answer(ALIAS, TestValue::Int(1));
  let output = sse_tight.take_output();
  assert!(!output.contains("event: next"), "{output}");
  assert!(!output.contains("event: complete"), "{output}");
  assert_eq!(sse_tight.transport(), TransportState::CloseAfterFlush);
  assert_eq!(sse_tight.raised(limit_hit), 1);

  // Pre-execution refusal over SSE stays without `data`.
  let bad = asks_for("{ nope }");
  let bad_len = format!("Content-Length: {}", bad.len());
  let bad_req = request(
    "POST /graphql",
    &[JSON, &bad_len, "Accept: text/event-stream"],
  ) + &bad;
  let mut sse_refused =
    Harness::new(Options::new().with_response_bytes_max(NonZeroU32::new(256).unwrap()));
  sse_refused.feed(bad_req.as_bytes());
  sse_refused.authenticate(who(Class::Operator));
  let output = sse_refused.take_output();
  assert!(output.contains(r#"data: {"errors":[{"#), "{output}");
  assert!(!output.contains(r#""data":"#), "{output}");

  // 3. WebSocket: oversized mutation writes `next` with `data: null` (57 bytes) followed by
  // `complete`, or closes 4500 at 56 bytes (where the 45-byte pre-execution message would fit).
  let ws_fallback = r#"{"data":null,"errors":[{"message":"response too large"}]}"#;
  assert_eq!(ws_fallback.len(), 57);
  let mut ws_fits =
    Harness::acked(Options::new().with_response_bytes_max(NonZeroU32::new(57).unwrap()));
  ws_fits.subscribe("m", &mutation);
  ws_fits.answer(ALIAS, TestValue::Int(1));
  assert_eq!(ws_fits.ws_frames(), [next("m", ws_fallback), done("m")]);
  assert_eq!(ws_fits.raised(limit_hit), 1);

  let mut ws_tight =
    Harness::acked(Options::new().with_response_bytes_max(NonZeroU32::new(56).unwrap()));
  ws_tight.subscribe("m", &mutation);
  ws_tight.answer(ALIAS, TestValue::Int(1));
  assert_eq!(ws_tight.ws_frames(), [closes(4_500)]);
  assert_eq!(ws_tight.raised(limit_hit), 1);
}

#[test]
fn websocket_fallbacks_distinguish_before_begun_and_subscription_at_limit() {
  const ALIAS: &str = "long_alias_that_pushes_the_mutation_result_over_fifty_seven_bytes";
  let limit_hit = Event::LimitHit {
    limit: LimitKind::ResponseBytes,
  };
  let too_large_exec = r#"{"data":null,"errors":[{"message":"response too large"}]}"#;
  assert_eq!(too_large_exec.len(), 57);
  let cut_exec =
    r#"{"data":null,"errors":[{"message":"operation cut: credential revoked or expired"}]}"#;
  assert_eq!(cut_exec.len(), 83);
  let too_many = r#"{"errors":[{"message":"too many operations on this socket"}]}"#;
  assert_eq!(too_many.len(), 61);
  let pre_exec_too_large = r#"{"errors":[{"message":"response too large"}]}"#;
  assert_eq!(pre_exec_too_large.len(), 45);

  // 1a. Before execution (`ReserveRefusal::Full`): `error` at 61 bytes, Close 4500 at 60 bytes.
  for (limit, fits) in [(61_u32, true), (60_u32, false)] {
    let mut harness =
      Harness::acked(Options::new().with_response_bytes_max(NonZeroU32::new(limit).unwrap()));
    for id in 0..32 {
      harness.subscribe(&id.to_string(), "subscription { ticks }");
    }
    harness.subscribe("32", "subscription { ticks }");
    if fits {
      assert_eq!(
        harness.ws_frames(),
        [failed("32", "too many operations on this socket")]
      );
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(limit_hit), 0);
    } else {
      assert_eq!(harness.ws_frames(), [closes(4_500)]);
      assert_eq!(harness.raised(limit_hit), 1);
    }
  }

  // 1b. Before execution (subscription source refused before opening): `error` at 45 bytes,
  // Close 4500 at 44 bytes.
  for (limit, fits) in [(45_u32, true), (44_u32, false)] {
    let mut harness =
      Harness::acked(Options::new().with_response_bytes_max(NonZeroU32::new(limit).unwrap()));
    harness.no_source(
      "ticks",
      "source failed before opening with a message longer than forty-five bytes",
    );
    harness.subscribe("s", "subscription { ticks }");
    if fits {
      assert_eq!(harness.ws_frames(), [failed("s", "response too large")]);
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(limit_hit), 1);
    } else {
      assert_eq!(harness.ws_frames(), [closes(4_500)]);
      assert_eq!(harness.raised(limit_hit), 1);
    }
  }

  // 2a. Begun query (`Offer::Next(TooLarge)`): `next` (`data: null`) + `complete` at 57 bytes,
  // Close 4500 at 56 bytes.
  for (limit, fits) in [(57_u32, true), (56_u32, false)] {
    let mut harness =
      Harness::acked(Options::new().with_response_bytes_max(NonZeroU32::new(limit).unwrap()));
    harness.subscribe("q", "{ big(n: 100) }");
    if fits {
      assert_eq!(harness.ws_frames(), [next("q", too_large_exec), done("q")]);
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(limit_hit), 1);
    } else {
      assert_eq!(harness.ws_frames(), [closes(4_500)]);
      assert_eq!(harness.raised(limit_hit), 1);
    }
  }

  // 2b. Deferred mutation resolved via `handle_resolved` and revoked before `poll_resolve` collects
  // its ready result (`drain_timeout = 0`): `next` (`data: null`) + `complete` + Close 4403 at
  // 83 bytes, Close 4403 alone with `LimitKind::ResponseBytes` at 82 bytes.
  for (limit, fits) in [(83_u32, true), (82_u32, false)] {
    let options = Options::new()
      .with_ws_keepalive(None)
      .with_drain_timeout(Duration::ZERO)
      .with_response_bytes_max(NonZeroU32::new(limit).unwrap());
    let mut harness = Harness::acked(options);
    harness.subscribe("m", "mutation { write(v: 1) }");
    let token = harness.waiting("write");
    let ticket = harness.last_ticket();
    // Deliver the resolved value, then revoke before `poll_resolve` runs.
    harness.call(|connection, now| {
      connection.handle_resolved(now, token, TestValue::Int(1));
      connection.handle_revoke(now, ticket, "withdrawn");
    });
    harness.tick();
    if fits {
      assert_eq!(
        harness.ws_frames(),
        [next("m", cut_exec), done("m"), closes(4_403)]
      );
      assert_eq!(harness.raised(limit_hit), 0);
    } else {
      assert_eq!(harness.ws_frames(), [closes(4_403)]);
      assert_eq!(harness.raised(limit_hit), 1);
    }
  }

  // 3a. Begun subscription whose open source fails with an oversized error (no event replaced):
  // `error` at 45 bytes, Close 4500 at 44 bytes.
  for (limit, fits) in [(45_u32, true), (44_u32, false)] {
    let mut harness =
      Harness::acked(Options::new().with_response_bytes_max(NonZeroU32::new(limit).unwrap()));
    harness.source(
      "ticks",
      [SourceStep::Fail(
        "source failed after opening with a message longer than forty-five bytes",
      )],
    );
    harness.subscribe("s", "subscription { ticks }");
    if fits {
      assert_eq!(harness.ws_frames(), [failed("s", "response too large")]);
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(limit_hit), 1);
    } else {
      assert_eq!(harness.ws_frames(), [closes(4_500)]);
      assert_eq!(harness.raised(limit_hit), 1);
    }
  }

  // 3b. Begun subscription whose yielded event exceeds `response_bytes_max` (`Offer::Next`):
  // `next` (`data: null`) + `complete` at 57 bytes, Close 4500 at 56 bytes.
  let sub = format!("subscription {{ {ALIAS}: ticks }}");
  for (limit, fits) in [(57_u32, true), (56_u32, false)] {
    let mut harness =
      Harness::acked(Options::new().with_response_bytes_max(NonZeroU32::new(limit).unwrap()));
    harness.source("ticks", [SourceStep::Value(TestValue::Int(1))]);
    harness.subscribe("s", &sub);
    if fits {
      assert_eq!(harness.ws_frames(), [next("s", too_large_exec), done("s")]);
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(limit_hit), 1);
    } else {
      assert_eq!(harness.ws_frames(), [closes(4_500)]);
      assert_eq!(harness.raised(limit_hit), 1);
    }
  }
}
