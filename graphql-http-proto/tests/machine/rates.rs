//! Clients that are too slow, and clients that are slow enough.

use core::{num::NonZeroU32, time::Duration};

use graphql_http_proto::{LimitKind, Now, Options, TransportState};

use crate::{
  app::Class,
  forms,
  harness::{Ack, Event, Harness, assert_output, check, who},
  reply::{
    ACCEPT_G, CLOSE, G, JSON, NO_BODY, VARY, asks_for, hello, json, post, post_head, reply,
    request, statuses, unsupported,
  },
};

const REQUEST_RATE: Event = Event::LimitHit {
  limit: LimitKind::RequestRate,
};
const RESPONSE_RATE: Event = Event::LimitHit {
  limit: LimitKind::ResponseRate,
};

fn timed_out() -> String {
  reply("408 Request Timeout", &[NO_BODY, VARY, CLOSE], "")
}

#[test]
fn slow_content_is_408() {
  check(
    Options::new,
    |harness| {
      harness.feed(post_head(100_000, &[]).as_bytes());
      harness.authenticate(who(Class::Operator));
      for _ in 0..29 {
        harness.feed(&[b' '; 512]);
        harness.advance(1_000);
      }
      harness.feed(&[b' '; 512]);
      harness.advance(999);
      assert_eq!(harness.transport(), TransportState::Open);
      harness.advance(1);
      assert_eq!(harness.transport(), TransportState::Lingering);
      assert_eq!(harness.raised(REQUEST_RATE), 1);
    },
    &timed_out(),
  );
}

#[test]
fn content_at_the_rate_goes_on() {
  let mut body = asks_for("{ hello }").into_bytes();
  body.resize(90 * 2_048 + 1, b' ');
  check(
    Options::new,
    |harness| {
      harness.feed(post_head(body.len(), &[]).as_bytes());
      harness.authenticate(who(Class::Operator));
      for octets in body.as_chunks::<2_048>().0 {
        harness.feed(octets);
        harness.advance(1_000);
      }
      harness.feed(b" ");
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(REQUEST_RATE), 0);
    },
    &hello(G),
  );
}

#[test]
fn content_that_stops_is_answered_once() {
  check(
    Options::new,
    |harness| {
      harness.feed(post_head(21, &[]).as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.feed(b"{\"query\":\"");
      harness.advance(30_000);
      assert_eq!(harness.transport(), TransportState::Lingering);
      assert_eq!(statuses(harness), [408]);
      assert_eq!(harness.raised(REQUEST_RATE), 0);
    },
    &timed_out(),
  );
}

#[test]
fn a_rest_that_drips_is_cut() {
  let fields = ["Content-Type: text/plain", "Content-Length: 100"];
  let head = request("POST /graphql", &fields);
  check(
    Options::new,
    |harness| {
      harness.feed(head.as_bytes());
      for _ in 0..2 {
        harness.advance(10_000);
        harness.feed(b"a");
      }
      harness.advance(9_999);
      assert_eq!(harness.transport(), TransportState::Open);
      harness.advance(1);
      assert_eq!(harness.transport(), TransportState::Closed);
      assert_eq!(harness.raised(REQUEST_RATE), 1);
    },
    &unsupported(),
  );
}

/// A new connection that has the answer to `{ big(n: 200000) }` for a client at `bytes_per_sec`.
fn read_at(bytes_per_sec: u32) -> Harness {
  let mut harness = Harness::new(Options::new());
  harness.set_ack(Ack::Paced { bytes_per_sec });
  harness.feed(post(&asks_for("{ big(n: 200000) }")).as_bytes());
  harness.authenticate(who(Class::Operator));
  harness
}

#[test]
fn a_slow_reader_is_closed() {
  let mut harness = read_at(512);
  harness.advance(29_999);
  assert_eq!(harness.transport(), TransportState::Open);
  harness.advance(1);
  assert_eq!(harness.transport(), TransportState::Closed);
  assert_eq!(harness.queued(), 0);
  assert_eq!(harness.raised(RESPONSE_RATE), 1);
}

#[test]
fn a_reader_at_the_rate_is_served() {
  let mut harness = read_at(2_048);
  harness.advance(100_000);
  assert_eq!(harness.transport(), TransportState::Open);
  assert_eq!(harness.raised(RESPONSE_RATE), 0);
  let body = format!(r#"{{"data":{{"big":"{}"}}}}"#, "x".repeat(200_000));
  assert_output(&harness, &json("200 OK", G, &body), "the whole reply");
}

#[test]
fn a_wait_of_the_machines_own_is_not_measured() {
  check(
    Options::new,
    |harness| {
      harness.feed(post_head(21, &[]).as_bytes());
      harness.feed(b"{\"query\":\"");
      harness.advance(100_000);
      assert_eq!(harness.transport(), TransportState::Open);
      assert!(harness.events().is_empty());
    },
    "",
  );
}

#[test]
fn a_zero_window_measures_nothing() {
  check(
    || Options::new().with_rate_window(Duration::ZERO),
    |harness| {
      harness.feed(post_head(21, &[]).as_bytes());
      harness.authenticate(who(Class::Operator));
      for _ in 0..10 {
        harness.feed(b" ");
        harness.advance(20_000);
      }
      assert_eq!(harness.transport(), TransportState::Open);
      assert!(harness.events().is_empty());
    },
    "",
  );
}

#[test]
fn a_sub_millisecond_rate_window_is_enforced() {
  let half_ms = Duration::from_micros(500);
  let rate = NonZeroU32::new(1_024).unwrap();

  // Request rate with a 500us window and 0 body bytes fires RequestRate and answers 408.
  let options = Options::new()
    .with_rate_window(half_ms)
    .with_min_request_rate(rate)
    .with_body_idle_timeout(Duration::ZERO);
  let mut harness = Harness::new(options);
  harness.feed(post_head(100, &[]).as_bytes());
  harness.authenticate(who(Class::Operator));
  harness.call(|connection, now| {
    let at = connection.poll_timeout().expect("request rate armed");
    assert_eq!(at.as_duration(), half_ms);
    connection.handle_timeout(Now {
      mono: at,
      unix: now.unix,
    });
  });
  // Written at once: the window of the response is as short.
  harness.tick();
  assert_eq!(harness.raised(REQUEST_RATE), 1);
  assert_eq!(harness.transport(), TransportState::Lingering);
  assert_output(&harness, &timed_out(), "sub-millisecond request rate");

  // Response rate with a 500us window and 0 written bytes fires ResponseRate and cuts.
  let options = Options::new()
    .with_rate_window(half_ms)
    .with_min_response_rate(rate)
    .with_write_stall_timeout(Duration::ZERO);
  let mut harness = Harness::new(options);
  harness.set_ack(Ack::Hold);
  harness.feed(post(&asks_for("{ hello }")).as_bytes());
  harness.authenticate(who(Class::Operator));
  harness.call(|connection, now| {
    let at = connection.poll_timeout().expect("response rate armed");
    assert_eq!(at.as_duration(), half_ms);
    connection.handle_timeout(Now {
      mono: at,
      unix: now.unix,
    });
  });
  harness.sleep(1);
  harness.tick();
  assert_eq!(harness.raised(RESPONSE_RATE), 1);
  assert_eq!(harness.transport(), TransportState::Closed);
}

#[test]
fn a_late_loop_full_read_renews_the_request_rate_window() {
  let mut body = asks_for("{ hello }").into_bytes();
  body.resize(40_960, b' ');
  check(
    Options::new,
    |harness| {
      harness.feed(post_head(body.len(), &[]).as_bytes());
      harness.authenticate(who(Class::Operator));
      // The body waited in the socket while the loop woke past the 30 s window.
      harness.sleep(30_500);
      harness.feed(&body);
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(REQUEST_RATE), 0);
    },
    &hello(G),
  );

  // The renewed window begins at that read's instant and mark and still enforces the rate.
  let mut harness = Harness::new(Options::new());
  harness.feed(post_head(100_000, &[]).as_bytes());
  harness.authenticate(who(Class::Operator));
  harness.sleep(30_500);
  harness.feed(&[b' '; 16_384]);
  assert_eq!(harness.transport(), TransportState::Open);
  assert_eq!(harness.raised(REQUEST_RATE), 0);
  // One byte midway resets BodyIdle so RequestRate alone decides the renewed window.
  harness.advance(15_000);
  harness.feed(b" ");
  harness.advance(14_999);
  assert_eq!(harness.transport(), TransportState::Open);
  harness.advance(1);
  assert_eq!(harness.transport(), TransportState::Lingering);
  assert_eq!(harness.raised(REQUEST_RATE), 1);
  assert_output(&harness, &timed_out(), "renewed window still enforces rate");
}

#[test]
fn a_half_rate_burst_at_window_end_is_408() {
  check(
    Options::new,
    |harness| {
      harness.feed(post_head(40_960, &[]).as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.sleep(30_000);
      harness.feed(&[b' '; 15_360]);
      assert_eq!(harness.transport(), TransportState::Lingering);
      assert_eq!(harness.raised(REQUEST_RATE), 1);
    },
    &timed_out(),
  );
}

#[test]
fn a_small_lent_buffer_does_not_renew_the_request_rate_window() {
  let small = || Options::new().with_input_buffer_max(NonZeroU32::new(16_384).unwrap());
  let head = request(
    "POST /graphql",
    &[JSON, ACCEPT_G, "Transfer-Encoding: chunked"],
  );
  let chunk = b"15\r\n{\"query\":\"{ hello }\"}\r\n0\r\n";
  let mut trailer = b"X-Pad: ".to_vec();
  trailer.resize(9_000, b'a');
  // Fills the remaining 7,384 bytes (< 8,192) of the 16 KiB buffer while keeping the trailer
  // section within `MAX_HEAD_BYTES` (10,002 + 6,382 = 16,384).
  let mut fill = vec![b'a'; 1_000];
  fill.extend_from_slice(b"\r\nX-More: ");
  fill.resize(7_384, b'b');

  check(
    small,
    |harness| {
      harness.feed(head.as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.feed(chunk);
      harness.feed(&trailer);
      harness.sleep(30_000);
      harness.call(|connection, _| {
        assert_eq!(connection.read_buffer().unwrap().len(), 7_384);
      });
      harness.feed(&fill);
      assert_eq!(harness.transport(), TransportState::Lingering);
      assert_eq!(harness.raised(REQUEST_RATE), 1);
    },
    &timed_out(),
  );
}

#[test]
fn a_chunk_frame_over_the_edge_renews_the_rate_window() {
  let head = request(
    "POST /graphql",
    &[JSON, ACCEPT_G, "Transfer-Encoding: chunked"],
  );
  let mut first = format!("{:x}\r\n", 15_900).into_bytes();
  first.resize(first.len() + 15_900, b' ');
  first.extend_from_slice(b"\r\na000");

  let mut payload = asks_for("{ hello }").into_bytes();
  payload.resize(40_960, b' ');
  let mut rest = b"\r\n".to_vec();
  rest.extend_from_slice(&payload);
  rest.extend_from_slice(b"\r\n0\r\n\r\n");

  check(
    Options::new,
    |harness| {
      harness.feed(head.as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.feed(&first);
      harness.sleep(30_000);
      harness.call(|connection, _| {
        assert_eq!(connection.read_buffer().unwrap().len(), 16_384 - 4);
      });
      harness.feed(&rest);
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(REQUEST_RATE), 0);
    },
    &hello(G),
  );
}

#[test]
fn a_multipart_body_with_a_kept_tail_renews_the_rate_window() {
  let mut content = "x".repeat(15_500);
  content.push_str("\r\n--");
  content.push_str(&"y".repeat(40_496));
  assert_eq!(content.len(), 56_000);

  let file_part = forms::part("name=\"0\"; filename=\"a.txt\"", &[], &content);
  let form_body = forms::body(
    &forms::operations(forms::QUERY, r#"{"f":null}"#),
    forms::MAP,
    &file_part,
  );
  let full = forms::post(&form_body);
  let head_end = full.find("\r\n\r\n").unwrap() + 4;
  let split = form_body.find("\r\n--y").unwrap() + 4;
  assert!(split < 16_384 && 16_384 - split < 8_192);

  check(
    Options::new,
    |harness| {
      harness.feed(&full.as_bytes()[..head_end]);
      harness.authenticate(who(Class::Operator));
      harness.feed(&form_body.as_bytes()[..split]);
      harness.sleep(30_000);
      harness.call(|connection, _| {
        assert!(connection.read_buffer().unwrap().len() >= 8_192);
      });
      harness.feed(&form_body.as_bytes()[split..]);
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(REQUEST_RATE), 0);
    },
    &forms::uploaded("a.txt:56000"),
  );

  // Chunked multipart with both a kept boundary-prefix tail and a partial next chunk size line.
  let (part1, part2) = form_body.split_at(split);
  let size2 = format!("{:x}", part2.len());
  let wire_first = format!("{:x}\r\n{part1}\r\n{size2}", part1.len());
  let wire_rest = format!("\r\n{part2}\r\n0\r\n\r\n");
  assert!(wire_first.len() < 16_384 && 16_384 - wire_first.len() < 8_192);
  let chunked_head = forms::chunked(&[]);
  check(
    Options::new,
    |harness| {
      harness.feed(chunked_head.as_bytes());
      harness.authenticate(who(Class::Operator));
      harness.feed(wire_first.as_bytes());
      harness.sleep(30_000);
      harness.call(|connection, _| {
        assert_eq!(
          connection.read_buffer().unwrap().len(),
          16_384 - size2.len()
        );
      });
      harness.feed(wire_rest.as_bytes());
      assert_eq!(harness.transport(), TransportState::Open);
      assert_eq!(harness.raised(REQUEST_RATE), 0);
    },
    &forms::uploaded("a.txt:56000"),
  );
}
