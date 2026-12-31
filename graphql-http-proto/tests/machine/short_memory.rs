//! What a client is owed where memory is short.

use core::{num::NonZeroU32, time::Duration};

use graphql_http_proto::{EndReason, LimitKind, Options, TransportState};

use crate::{
  app::{Class, TestValue},
  harness::{Ack, Event, Harness, Purse, closes, done, next, subscribe, who, ws_frame, ws_text},
  reply::{asks_for, post, request, upgrade},
};

const FIRST: usize = 16_384;
const HELLO: &str = "GET /graphql?query=%7Bhello%7D";

fn with(purse: Purse) -> Harness {
  let mut harness = Harness::new(Options::new());
  harness.set_purse(4 * FIRST, purse);
  harness
}

/// What stands behind the last request is nobody's, and has no answer.
#[test]
fn octets_behind_the_last_request() {
  let (get, last) = (request(HELLO, &["Connection: close"]), "Connection: close");
  for (text, behind) in [
    (get.clone(), "\r\n".to_owned()),
    (get.clone(), get.clone()),
    (request("GET /nowhere", &[last]), "\r\n".to_owned()),
  ] {
    let mut harness = with(Purse::new(0));
    harness.feed((text + &behind).as_bytes());
    if harness.questions() > 0 {
      harness.authenticate(who(Class::Operator));
    }
    let output = harness.take_output();
    assert_eq!(output.matches("HTTP/1.1 ").count(), 1, "{output}");
    assert!(harness.finished());
  }
}

/// The time for memory is over while a mutation runs. Its client hears its result before the Close,
/// or it would send it again.
#[test]
fn a_mutation_on_a_socket_that_waits() {
  for shuts_down in [false, true] {
    let mut harness = Harness::acked(Options::new().with_ws_keepalive(None));
    harness.set_purse(4 * FIRST, Purse::new(0));
    harness.subscribe("m", "mutation { write(v: 1) }");
    let message = ws_text(&subscribe("s", "subscription { ticks }"));
    harness.feed(&message[..20]);
    assert!(harness.connection_waits());
    if shuts_down {
      harness.shutdown(60_000);
    }
    harness.advance(31_000);
    assert_eq!(harness.ws_frames(), []);
    harness.answer("write", TestValue::Int(1));
    let code = if shuts_down { 1_001 } else { 1_013 };
    assert_eq!(
      harness.ws_frames(),
      [
        next("m", r#"{"data":{"write":1}}"#),
        done("m"),
        closes(code)
      ]
    );
  }
}

/// A mutation that does not finish is cut, and its client is told that nobody knows what it did.
#[test]
fn a_mutation_that_outlasts_the_wait_for_memory() {
  let options = || {
    Options::new()
      .with_ws_keepalive(None)
      .with_drain_timeout(Duration::from_secs(5))
  };
  let mut harness = Harness::acked(options());
  harness.set_purse(4 * FIRST, Purse::new(0));
  harness.subscribe("m", "mutation { write(v: 1) }");
  harness.feed(&ws_text(&subscribe("s", "subscription { ticks }"))[..20]);
  harness.advance(34_999);
  assert_eq!(harness.ws_frames(), []);
  harness.advance(1);
  let why = r#"{"data":null,"errors":[{"message":"operation cut: the server is out of memory, and what became of it is not known"}]}"#;
  assert_eq!(why.len(), 117);
  assert_eq!(
    harness.ws_frames(),
    [next("m", why), done("m"), closes(1_013)]
  );

  // At 117 bytes the memory-cut execution payload fits; at 116 bytes (one below) it is withheld
  // with `LimitKind::ResponseBytes` and the socket keeps its 1013 close code.
  for (limit, fits) in [(117, true), (116, false)] {
    let mut harness =
      Harness::acked(options().with_response_bytes_max(NonZeroU32::new(limit).unwrap()));
    harness.set_purse(4 * FIRST, Purse::new(0));
    harness.subscribe("m", "mutation { write(v: 1) }");
    harness.feed(&ws_text(&subscribe("s", "subscription { ticks }"))[..20]);
    harness.advance(35_000);
    if fits {
      assert_eq!(
        harness.ws_frames(),
        [next("m", why), done("m"), closes(1_013)]
      );
      assert_eq!(
        harness.raised(Event::LimitHit {
          limit: LimitKind::ResponseBytes,
        }),
        0
      );
    } else {
      assert_eq!(harness.ws_frames(), [closes(1_013)]);
      assert_eq!(
        harness.raised(Event::LimitHit {
          limit: LimitKind::ResponseBytes,
        }),
        1
      );
    }
  }

  // Its principal is withdrawn meanwhile. That is the reason then, and gives it no other time.
  let mut harness = Harness::acked(options());
  harness.set_purse(4 * FIRST, Purse::new(0));
  harness.subscribe("m", "mutation { write(v: 1) }");
  harness.feed(&ws_text(&subscribe("s", "subscription { ticks }"))[..20]);
  harness.advance(33_000);
  harness.revoke(harness.tickets()[0], "withdrawn");
  harness.advance(1_999);
  assert_eq!(harness.ws_frames(), []);
  harness.advance(1);
  let revoked =
    r#"{"data":null,"errors":[{"message":"operation cut: credential revoked or expired"}]}"#;
  assert_eq!(
    harness.ws_frames(),
    [next("m", revoked), done("m"), closes(4_403)]
  );
}

/// It came whole, and waits for nothing of its client's.
#[test]
fn a_whole_request_behind_an_answer_that_is_written() {
  let mut harness = with(Purse::new(0));
  harness.authenticate_at_once(Class::Operator);
  harness.set_ack(Ack::Hold);
  harness.feed(post(&asks_for("{ big(n: 600000) }")).as_bytes());
  harness.feed(request(HELLO, &[]).as_bytes());
  assert!(harness.connection_waits());
  harness.set_ack(Ack::Whole);
  harness.tick();
  let output = harness.take_output();
  assert_eq!(output.matches("HTTP/1.1 200 OK").count(), 2);
  assert_eq!(output.matches("HTTP/1.1 503").count(), 0);
}

/// A run is one allocation. It is held until its last octet is written.
#[test]
fn an_answer_that_is_read_slowly_is_held_whole() {
  let mut harness = with(Purse::new(usize::MAX));
  harness.authenticate_at_once(Class::Operator);
  harness.set_ack(Ack::Hold);
  harness.feed(post(&asks_for("{ big(n: 600000) }")).as_bytes());
  harness.ack(harness.queued() - 1);
  assert!(harness.purse().out > 600_000, "{}", harness.purse().out);
  harness.ack(1);
  assert_eq!(harness.purse().out, 0);
}

/// A message that has begun takes memory from all, and has the time of a request's content.
#[test]
fn a_message_that_does_not_end() {
  let quiet = || Options::new().with_ws_keepalive(None);
  let mut harness = Harness::acked(quiet());
  harness.set_purse(4 * FIRST, Purse::new(usize::MAX));
  harness.feed(&ws_frame(false, 1, &[b' '; 9_000]));
  assert!(harness.purse().out > 9_000);
  harness.advance(29_999);
  assert_eq!(harness.transport(), TransportState::Open);
  harness.advance(1);
  assert_eq!(harness.transport(), TransportState::Closed);
  assert_eq!(harness.purse().out, 0);

  // One octet in time is not enough: it has the least rate too.
  let mut harness = Harness::acked(quiet());
  harness.set_purse(4 * FIRST, Purse::new(usize::MAX));
  let message = ws_frame(true, 1, &[b' '; 9_000]);
  for octet in message[..70].chunks(1) {
    harness.feed(octet);
    harness.advance(1_000);
  }
  assert_eq!(harness.transport(), TransportState::Closed);

  // All of it has come, and this side has not taken the rest, since its client is slow to read what
  // stands in front.
  let small = NonZeroU32::new(1_000).unwrap();
  let options = quiet()
    .with_transmit_high_water(small)
    .with_ws_feed_chunk(small)
    .with_write_stall_timeout(Duration::ZERO)
    .with_rate_window(Duration::ZERO);
  let mut harness = Harness::acked(options);
  harness.set_purse(4 * FIRST, Purse::new(usize::MAX));
  harness.set_ack(Ack::Hold);
  let long = format!(
    r#"{{ hello # {}
}}"#,
    "x".repeat(700)
  )
  .replace('\n', "\\n");
  harness.feed(&ws_text(&subscribe("1", "{ big(n: 3000) }")));
  harness.feed(
    &[
      ws_text(&subscribe("2", &long)),
      ws_text(&subscribe("3", &long)),
    ]
    .concat(),
  );
  harness.advance(60_000);
  assert_eq!(harness.transport(), TransportState::Open);
  harness.set_ack(Ack::Whole);
  harness.tick();
  assert!(harness.ws_frames().ends_with(&[done("3")]));

  // One that has not begun can wait as long as it likes.
  let mut harness = Harness::acked(quiet());
  harness.subscribe("1", "subscription { ticks }");
  harness.advance(600_000);
  assert_eq!(harness.transport(), TransportState::Open);
  let ended: Vec<EndReason> = harness.ended().iter().map(|(_, why)| *why).collect();
  assert_eq!(ended, []);
}

/// What a control frame was let in for is not a message's, neither one that comes behind it nor one
/// whose first octets stand behind it in the same buffer.
#[test]
fn a_control_frame_asks_for_itself() {
  let message = ws_text(&subscribe("2", "{ hello }"));
  let blocked = || {
    let options = Options::new().with_transmit_high_water(NonZeroU32::MIN);
    let mut harness = Harness::acked(options);
    harness.set_purse(4 * FIRST, Purse::new(usize::MAX));
    harness.set_ack(Ack::Hold);
    harness.feed(&ws_text(r#"{"type":"ping"}"#));
    // It waits for room behind the pong, and so does all that comes behind it.
    harness.subscribe("1", "{ hello }");
    let whole = harness.purse().out;
    harness.feed(&ws_frame(true, 0xa, b"unasked"));
    assert!(harness.purse().out >= whole + FIRST);
    harness
  };

  let mut harness = blocked();
  harness.set_ack(Ack::Whole);
  harness.tick();
  assert_eq!(harness.purse().out, 0);
  harness.purse().limit = 0;
  harness.feed(&message[..9]);
  assert!(harness.connection_waits());

  let mut harness = blocked();
  harness.purse().limit = 0;
  harness.feed(&message[..9]);
  assert!(!harness.connection_waits(), "the control frame was let in");
  harness.set_ack(Ack::Whole);
  harness.tick();
  assert!(harness.connection_waits());
  harness.purse().limit = usize::MAX;
  harness.feed(&message[9..]);
  harness.tick();
  assert!(harness.ws_frames().ends_with(&[done("2")]));
}

/// The octets of a request that is refused are nobody's. They are not asked about once more, which
/// would cut the connection with its 503, and with the answer in front of that.
#[test]
fn a_refusal_without_linger_is_written() {
  let mut harness = Harness::new(Options::new().with_linger_timeout(Duration::ZERO));
  harness.set_purse(4 * FIRST, Purse::new(0));
  harness.set_ack(Ack::Hold);
  harness.feed(request(HELLO, &[]).as_bytes());
  harness.authenticate(who(Class::Operator));
  // It is whole, and has to wait for the answer to the question who asks.
  harness.feed(post(&asks_for("{ hello }")).as_bytes());
  harness.set_ack(Ack::Whole);
  harness.tick();
  let output = harness.take_output();
  assert_eq!(output.matches("HTTP/1.1 200 OK").count(), 1, "{output}");
  assert_eq!(output.matches("HTTP/1.1 503 ").count(), 1, "{output}");
  assert!(harness.finished());
}

/// Each message has a window of its own for the least rate, and so has each request.
#[test]
fn the_second_one_is_not_judged_by_the_first_ones_time() {
  let message = ws_text(&subscribe("1", "{ hello }"));
  let mut harness = Harness::acked(Options::new().with_ws_keepalive(None));
  let (some, rest) = message.split_at(9);
  harness.feed(some);
  harness.advance(29_000);
  harness.feed(&[rest, &message[..1]].concat());
  harness.advance(2_000);
  assert_eq!(harness.transport(), TransportState::Open);

  let text = post(&asks_for("{ hello }"));
  let cut = text.len() - 5;
  let mut harness = Harness::new(Options::new());
  harness.authenticate_at_once(Class::Operator);
  harness.feed(&text.as_bytes()[..cut]);
  harness.advance(29_000);
  harness.feed((text[cut..].to_owned() + &text[..cut]).as_bytes());
  harness.advance(2_000);
  let output = harness.take_output();
  assert_eq!(output.matches("HTTP/1.1 ").count(), 1, "{output}");
  harness.feed(&text.as_bytes()[cut..]);
  assert!(harness.take_output().starts_with("HTTP/1.1 200 OK"));
}

/// The window of a request ends with the upgrade behind it, though the first message has the same
/// number.
#[test]
fn a_message_is_not_judged_by_a_requests_time() {
  let mut harness = Harness::new(Options::new().with_ws_keepalive(None));
  harness.feed(request("POST /nowhere", &["Content-Length: 1"]).as_bytes());
  assert!(harness.take_output().starts_with("HTTP/1.1 404 "));
  harness.advance(29_000);
  let message = ws_text(r#"{"type":"connection_init"}"#);
  let mut octets = (" ".to_owned() + &upgrade()).into_bytes();
  octets.extend(ws_text(r#"{"type":"pong"}"#));
  octets.extend(&message[..1]);
  harness.feed(&octets);
  assert!(harness.take_output().starts_with("HTTP/1.1 101 "));
  harness.advance(2_000);
  assert_eq!(harness.transport(), TransportState::Open);
}

/// A query runs while content that nobody asked for still comes. Its leave is good to the end of
/// that, though nothing is held between two reads, and nobody else's need takes it back.
#[test]
fn a_query_whose_content_is_dropped() {
  let mut harness = with(Purse::new(FIRST));
  harness.authenticate_at_once(Class::Operator);
  let head = request(
    "GET /graphql?query=%7Bslow%7D",
    &["Transfer-Encoding: chunked"],
  );
  harness.feed(&head.as_bytes()[..9]);
  harness.feed(&head.as_bytes()[9..]);
  assert_eq!(harness.purse().out, 0);
  harness.purse().limit = 0;
  harness.feed(b"1");
  harness.feed(b"\r\nx\r\n0\r\n");
  assert_eq!(harness.take_output(), "");
  harness.answer("slow", TestValue::Text("done".into()));
  harness.feed(b"\r\n");
  assert!(harness.take_output().starts_with("HTTP/1.1 200 OK"));

  // One whose head came at once has asked with it, and not later, when it runs.
  let mut harness = with(Purse::new(0));
  harness.authenticate_at_once(Class::Operator);
  harness.feed(head.as_bytes());
  assert!(harness.take_output().starts_with("HTTP/1.1 503 "));
}
