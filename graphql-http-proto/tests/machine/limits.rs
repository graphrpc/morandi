//! What one request and one result may cost.

use core::{num::NonZeroU32, time::Duration};

use graphql_http_proto::{EndReason, LimitKind, Options, TransportState};

use crate::{
  app::Class,
  harness::{Event, Harness, assert_output, check, closes, who},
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
