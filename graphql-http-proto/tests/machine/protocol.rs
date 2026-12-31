//! graphql-transport-ws: what each message does, and what the server says.

use core::{num::NonZeroU32, time::Duration};

use graphql_http_proto::{
  AuthInput, Denial, DropReason, EndReason, LimitKind, Options, StaleKind, TransportState,
};
use morandi_proto::json::Value;

use crate::{
  app::{Class, SourceStep, TestValue},
  harness::{
    Ack, Event, Frame, Harness, Seen, closes, done, failed, next, subscribe, tick, ticks, who,
    ws_frame, ws_text,
  },
  reply::{G, SWITCHED, asks_for, hello, post, post_hello, upgrade, upgrade_with},
};

const INIT: &str = r#"{"type":"connection_init"}"#;
const TICKS: &str = "subscription { ticks }";

const STALE_TICKET: Event = Event::Stale {
  what: StaleKind::Ticket,
};
const REFUSED: Event = Event::OpDropped {
  reason: DropReason::Refused,
};

fn acked() -> Harness {
  Harness::acked(Options::new())
}

fn ack() -> Frame {
  Frame::Text(r#"{"type":"connection_ack"}"#.to_owned())
}

/// Why each operation ended.
fn reasons(harness: &Harness) -> Vec<EndReason> {
  harness.ended().iter().map(|(_, reason)| *reason).collect()
}

/// The text of a frame that is a message.
fn text(frame: &Frame) -> &str {
  let Frame::Text(text) = frame else {
    panic!("{frame:?} is no message");
  };
  text
}

#[test]
fn a_socket_is_acknowledged() {
  let mut harness = Harness::new(Options::new());
  let fields = [
    "Connection: Upgrade",
    "Sec-WebSocket-Protocol: graphql-transport-ws",
    "Authorization: Bearer a",
    "X-Tag: b",
  ];
  harness.feed(upgrade_with(&fields).as_bytes());
  assert_eq!(harness.take_output(), SWITCHED);
  harness.send(r#"{"type":"connection_init","payload":{"token":"c"}}"#);
  assert!(matches!(harness.actions(), [Seen::Init { .. }]));
  let [
    AuthInput::WsInit {
      credential,
      head,
      payload,
      ..
    },
  ] = harness.inits()
  else {
    panic!("one `connection_init` is asked about");
  };
  assert_eq!(credential.as_deref(), Some(&b"Bearer a"[..]));
  assert_eq!(head.header("X-Tag"), Some(&b"b"[..]));
  let Some(Value::Object(mut members)) = payload.get() else {
    panic!("the payload is an object");
  };
  assert!(matches!(
    members.next(),
    Some(("token", Value::String("c")))
  ));
  assert!(harness.ws_frames().is_empty());
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.ws_frames(), [ack()]);
}

#[test]
fn an_init_that_fails() {
  let asked = || {
    let mut harness = Harness::up(Options::new());
    harness.send(INIT);
    harness
  };
  let mut harness = asked();
  harness.authenticate(Err(Denial::Forbidden));
  assert_eq!(harness.ws_frames(), [closes(4_403)]);

  let mut harness = asked();
  harness.authenticate(who(Class::Foreign));
  assert_eq!(harness.ws_frames(), [closes(4_500)]);

  let mut harness = Harness::up(Options::new());
  harness.advance(2_999);
  assert!(harness.ws_frames().is_empty());
  harness.advance(1);
  assert_eq!(harness.ws_frames(), [closes(4_408)]);

  for mut harness in [asked(), acked()] {
    harness.send(INIT);
    assert_eq!(harness.ws_frames(), [closes(4_429)]);
  }
}

#[test]
fn a_late_loop_does_not_refuse_an_init_that_arrived() {
  let mut harness = Harness::up(Options::new());
  harness.sleep(3_500);
  harness.send(INIT);
  assert!(matches!(harness.actions(), [Seen::Init { .. }]));
  assert!(harness.ws_frames().is_empty());

  let mut harness = Harness::up(Options::new());
  harness.sleep(3_500);
  harness.tick();
  assert_eq!(harness.ws_frames(), [closes(4_408)]);
}

#[test]
fn a_revocation_before_the_ack_closes_4403() {
  let mut harness = Harness::up(Options::new());
  harness.send(INIT);
  let ticket = harness.last_ticket();
  harness.revoke(ticket, "withdrawn");
  assert_eq!(harness.ws_frames(), [closes(4_403)]);
  let revoked = Event::Revoked {
    reason: "withdrawn",
  };
  assert_eq!(harness.raised(revoked), 1);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_403 }), 1);
  assert_eq!(harness.raised(STALE_TICKET), 0);
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.raised(STALE_TICKET), 1);
  assert!(harness.ws_frames().is_empty());
}

#[test]
fn another_ticket_leaves_the_init_open() {
  let mut harness = Harness::new(Options::new());
  harness.feed(post_hello().as_bytes());
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.take_output(), hello(G));
  let earlier = harness.last_ticket();
  harness.feed(upgrade().as_bytes());
  assert_eq!(harness.take_output(), SWITCHED);
  harness.send(INIT);
  harness.revoke(earlier, "withdrawn");
  assert_eq!(harness.raised(STALE_TICKET), 1);
  assert!(harness.ws_frames().is_empty());
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.ws_frames(), [ack()]);
}

/// What ends a socket from the client's side.
type End = fn(&mut Harness);

#[test]
fn an_init_nobody_waits_for() {
  let ends: [(End, u16); 3] = [
    (
      |harness| harness.feed(&ws_frame(true, 8, &1_000_u16.to_be_bytes())),
      1_000,
    ),
    (Harness::eof, 1_006),
    (Harness::reset, 1_006),
  ];
  for (end, code) in ends {
    let mut harness = Harness::up(Options::new());
    harness.send(INIT);
    end(&mut harness);
    assert_eq!(harness.raised(Event::WsClosed { code }), 1);
    harness.take_output_octets();
    harness.authenticate(who(Class::Operator));
    assert_eq!(harness.raised(STALE_TICKET), 1);
    assert!(harness.ws_frames().is_empty());
  }
}

#[test]
fn a_subscribe_before_the_ack_is_4401() {
  for asks in [false, true] {
    let mut harness = Harness::up(Options::new());
    if asks {
      harness.send(INIT);
    }
    harness.subscribe("1", "{");
    assert_eq!(harness.ws_frames(), [closes(4_401)]);
    assert_eq!(harness.raised(REFUSED), 0);
  }
}

#[test]
fn a_ping_is_answered_in_every_state() {
  let up = || Harness::up(Options::new());
  let asked = || {
    let mut harness = up();
    harness.send(INIT);
    harness
  };
  let payload = r#","payload":{"a":[1.50,"é",null]}"#;
  for mut harness in [up(), asked(), acked()] {
    for (carried, given_back) in [("", ""), (payload, payload), (r#","payload":null"#, "")] {
      harness.send(&format!(r#"{{"type":"ping"{carried}}}"#));
      let pong = Frame::Text(format!(r#"{{"type":"pong"{given_back}}}"#));
      assert_eq!(harness.ws_frames(), [pong]);
      harness.send(r#"{"type":"pong"}"#);
      assert!(harness.ws_frames().is_empty());
    }
  }
}

#[test]
fn a_subscription() {
  let mut harness = acked();
  harness.source("ticks", ticks(&[1, 2]).chain([SourceStep::End]));
  harness.subscribe("1", TICKS);
  assert_eq!(harness.ws_frames(), [tick("1", 1), tick("1", 2), done("1")]);
  assert_eq!(reasons(&harness), [EndReason::Complete]);
}

#[test]
fn messages_that_are_invalid_are_4400() {
  for text in [
    "a",
    "[]",
    "{}",
    r#"{"id":"1","type":"next","payload":{}}"#,
    r#"{"type":"subscribe","payload":{"query":"{ hello }"}}"#,
    r#"{"id":"","type":"subscribe","payload":{"query":"{ hello }"}}"#,
    r#"{"id":"1","type":"subscribe"}"#,
    r#"{"id":"1","type":"subscribe","payload":{}}"#,
    r#"{"id":"1","type":"subscribe","payload":{"query":"{ hello }","variables":[]}}"#,
    r#"{"type":"complete"}"#,
    r#"{"type":"ping","payload":"a"}"#,
  ] {
    let mut harness = acked();
    harness.send(text);
    assert_eq!(harness.ws_frames(), [closes(4_400)], "{text}");
  }
  let mut harness = acked();
  harness.feed(&ws_frame(true, 2, b"{}"));
  assert_eq!(harness.ws_frames(), [closes(4_400)]);
}

#[test]
fn an_id_that_is_too_long_is_4400() {
  let longest = "x".repeat(256);
  let mut harness = acked();
  harness.subscribe(&longest, "{ hello }");
  let hello = next(&longest, r#"{"data":{"hello":"world"}}"#);
  assert_eq!(harness.ws_frames(), [hello, done(&longest)]);
  harness.subscribe(&"x".repeat(257), "{ hello }");
  assert_eq!(harness.ws_frames(), [closes(4_400)]);
  assert_eq!(harness.begun(), 1);
}

/// Checks that `frame` says errors of the operation `1`, as a `next` or as an `error`.
fn assert_errors(frame: &Frame, as_next: bool) {
  let begins = if as_next {
    r#"{"id":"1","type":"next","payload":{"errors":[{"message":""#
  } else {
    r#"{"id":"1","type":"error","payload":[{"message":""#
  };
  assert!(text(frame).starts_with(begins), "{frame:?}");
}

#[test]
fn what_open_refuses() {
  let mut harness = acked();
  harness.subscribe("1", "query A { hello } query B { hello }");
  let frames = harness.ws_frames();
  assert_eq!(frames.len(), 1);
  assert_errors(&frames[0], false);

  let query = "query ($n: Int!) { big(n: $n) }";
  harness.send(&format!(
    r#"{{"id":"1","type":"subscribe","payload":{{"query":"{query}","variables":{{"n":null}}}}}}"#
  ));
  let frames = harness.ws_frames();
  assert_eq!(frames.len(), 2);
  assert_errors(&frames[0], true);
  assert_eq!(frames[1], done("1"));

  let mut harness = Harness::acked_as(Options::new(), who(Class::Incurious));
  harness.subscribe("1", "{ __schema { queryType { name } } }");
  let frames = harness.ws_frames();
  assert_eq!(frames.len(), 1);
  assert_errors(&frames[0], false);
  assert!(harness.ended().is_empty());
}

#[test]
fn a_document_that_is_refused() {
  let mut harness = acked();
  for (dropped, query) in ["{", "{ nope }"].into_iter().enumerate() {
    harness.subscribe("1", query);
    let frames = harness.ws_frames();
    assert_eq!(frames.len(), 1, "{query}");
    assert_errors(&frames[0], false);
    assert_eq!(harness.raised(REFUSED), dropped + 1);
  }
  harness.subscribe("1", "{ hello }");
  let hello = next("1", r#"{"data":{"hello":"world"}}"#);
  assert_eq!(harness.ws_frames(), [hello, done("1")]);
}

#[test]
fn a_source_that_never_opens() {
  let mut harness = acked();
  harness.no_source("ticks", "no ticks today");
  harness.subscribe("1", TICKS);
  let frames = harness.ws_frames();
  assert_eq!(frames.len(), 2);
  assert_errors(&frames[0], true);
  assert!(text(&frames[0]).contains("no ticks today"));
  assert_eq!(frames[1], done("1"));
  assert_eq!(reasons(&harness), [EndReason::Failed]);
}

#[test]
fn a_source_that_breaks() {
  let mut harness = acked();
  harness.source("ticks", ticks(&[1]).chain([SourceStep::Fail("lost")]));
  harness.subscribe("1", TICKS);
  let frames = harness.ws_frames();
  assert_eq!(frames.len(), 2);
  assert_eq!(frames[0], tick("1", 1));
  assert_errors(&frames[1], false);
  assert_eq!(reasons(&harness), [EndReason::Failed]);
}

/// The Close over a second operation with the id `id`.
fn duplicate(id: &str) -> Frame {
  Frame::Close(4_409, format!("Subscriber for {id} already exists"))
}

#[test]
fn an_id_names_one_operation() {
  let mut harness = acked();
  harness.subscribe("1", TICKS);
  harness.subscribe("1", TICKS);
  assert_eq!(harness.ws_frames(), [duplicate("1")]);
  assert_eq!(harness.begun(), 1);

  let mut harness = acked();
  harness.subscribe("1", TICKS);
  harness.complete("1");
  harness.subscribe("1", "{ hello }");
  let hello = [next("1", r#"{"data":{"hello":"world"}}"#), done("1")];
  assert_eq!(harness.ws_frames(), hello);
  harness.subscribe("1", "{ hello }");
  assert_eq!(harness.ws_frames(), hello);
  assert_eq!(harness.begun(), 3);
}

#[test]
fn a_long_id_is_cut() {
  let long = "a".repeat(200);
  let split = "a".repeat(107) + "é" + &long[..100];
  for (id, kept) in [(long, 123), (split, 122)] {
    let mut harness = acked();
    harness.subscribe(&id, TICKS);
    harness.subscribe(&id, TICKS);
    let reason = format!("Subscriber for {id} already exists");
    let close = Frame::Close(4_409, reason[..kept].to_owned());
    assert_eq!(harness.ws_frames(), [close]);
  }
}

#[test]
fn a_socket_has_a_number_of_operations() {
  let mut harness = acked();
  for id in 0..33 {
    harness.subscribe(&id.to_string(), TICKS);
  }
  let full = failed("32", "too many operations on this socket");
  assert_eq!(harness.ws_frames(), [full]);
  let hit = Event::LimitHit {
    limit: LimitKind::Operations,
  };
  assert_eq!(harness.raised(hit), 1);
  assert_eq!(harness.begun(), 32);

  harness.complete("0");
  harness.subscribe("33", TICKS);
  assert_eq!(harness.begun(), 33);
  assert!(harness.ws_frames().is_empty());

  harness.subscribe("1", TICKS);
  assert_eq!(harness.ws_frames(), [duplicate("1")]);
}

#[test]
fn a_complete_ends_what_runs() {
  let mut harness = acked();
  harness.subscribe("1", TICKS);
  let op = harness.asked_sources()[0];
  harness.complete("1");
  assert_eq!(harness.ended(), [(op, EndReason::Cancelled)]);
  harness.give(op, TestValue::Int(1));
  assert!(harness.ws_frames().is_empty());
  let dropped = harness.events().iter();
  assert_eq!(
    dropped
      .filter(|event| matches!(event, Event::OpDropped { .. }))
      .count(),
    0
  );
}

#[test]
fn a_complete_for_nothing_is_nothing() {
  let mut harness = acked();
  harness.subscribe("1", TICKS);
  harness.complete("1");
  let events = harness.events().len();
  let actions = harness.actions().len();
  harness.complete("1");
  harness.complete("2");
  assert_eq!(harness.events().len(), events);
  assert_eq!(harness.actions().len(), actions);
  assert!(harness.ws_frames().is_empty());
  assert_eq!(harness.transport(), TransportState::Open);
}

#[test]
fn a_result_has_a_limit_on_a_socket() {
  let mut harness = acked();
  harness.subscribe("1", "{ big(n: 16777198) }");
  assert_eq!(
    harness.ws_frames(),
    [
      next(
        "1",
        r#"{"data":null,"errors":[{"message":"response too large"}]}"#,
      ),
      done("1"),
    ]
  );
  assert_eq!(reasons(&harness), [EndReason::Failed]);
  let hit = Event::LimitHit {
    limit: LimitKind::ResponseBytes,
  };
  assert_eq!(harness.raised(hit), 1);

  harness.subscribe("1", "{ big(n: 16777197) }");
  let frames = harness.ws_frames();
  assert_eq!(frames.len(), 2);
  let around = text(&next("1", "")).len();
  assert_eq!(text(&frames[0]).len(), around + 16_777_216);
  assert_eq!(frames[1], done("1"));
  assert_eq!(harness.raised(hit), 1);
  assert_eq!(harness.transport(), TransportState::Open);
}

#[test]
fn an_answer_to_a_request_before_the_upgrade() {
  let mut harness = Harness::new(Options::new());
  harness.feed(post(&asks_for("{ slow }")).as_bytes());
  harness.authenticate(who(Class::Operator));
  let token = harness.waiting("slow");
  let late = || TestValue::Text("late".to_owned());
  harness.call(|connection, now| connection.handle_resolved(now, token, late()));
  harness.tick();
  harness.take_output();

  harness.feed(upgrade().as_bytes());
  harness.send(INIT);
  harness.authenticate(who(Class::Operator));
  harness.take_output_octets();
  harness.send(&subscribe("1", "{ slow }"));
  assert_eq!(harness.asked(), 1);
  harness.call(|connection, now| connection.handle_resolved(now, token, late()));
  harness.tick();
  let stale = Event::Stale {
    what: StaleKind::Operation,
  };
  assert_eq!(harness.raised(stale), 1);
  assert!(harness.ws_frames().is_empty());
  harness.answer("slow", TestValue::Text("b".to_owned()));
  let slow = next("1", r#"{"data":{"slow":"b"}}"#);
  assert_eq!(harness.ws_frames(), [slow, done("1")]);
}

#[test]
fn a_subscribe_queued_before_ack_under_backpressure_closes_4401() {
  let options = Options::new().with_transmit_high_water(NonZeroU32::MIN);
  let mut harness = Harness::up(options);
  harness.set_ack(Ack::Hold);
  let mut input = ws_text(INIT);
  input.extend(ws_text(r#"{"type":"ping"}"#));
  input.extend(ws_text(&subscribe("1", "{ hello }")));
  harness.feed(&input);

  if harness.questions() > 0 {
    harness.authenticate(who(Class::Operator));
  }
  harness.set_ack(Ack::Whole);
  harness.tick();
  assert_eq!(harness.begun(), 0);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_401 }), 1);
  assert!(harness.ws_frames().contains(&closes(4_401)));
}

#[test]
fn init_timeout_starts_when_upgrade_response_is_written() {
  let options = Options::new()
    .with_init_timeout(Duration::from_secs(3))
    .with_write_stall_timeout(Duration::from_secs(30))
    .with_rate_window(Duration::ZERO);
  let mut harness = Harness::new(options);
  harness.set_ack(Ack::Hold);
  harness.feed(upgrade().as_bytes());
  harness.advance(3_000);

  harness.set_ack(Ack::Whole);
  harness.tick();
  assert_eq!(harness.raised(Event::WsClosed { code: 4_408 }), 0);
  assert_eq!(harness.take_output_octets(), SWITCHED.as_bytes());

  harness.advance(2_999);
  assert!(harness.ws_frames().is_empty());
  harness.advance(1);
  assert_eq!(harness.ws_frames(), [closes(4_408)]);
}

#[test]
fn an_init_behind_a_ping_under_backpressure_does_not_time_out_4408() {
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_init_timeout(Duration::from_secs(3))
    .with_write_stall_timeout(Duration::from_secs(30))
    .with_rate_window(Duration::ZERO);
  let mut harness = Harness::up(options);
  harness.set_ack(Ack::Hold);
  let mut input = ws_text(r#"{"type":"ping"}"#);
  input.extend(ws_text(INIT));
  harness.feed(&input);

  harness.advance(3_000);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_408 }), 0);
  assert_eq!(harness.questions(), 1);
}

#[test]
fn a_subscribe_while_connection_ack_is_unwritten_closes_4401() {
  let mut harness = Harness::up(Options::new());
  harness.send(INIT);
  harness.set_ack(Ack::Hold);
  harness.authenticate(who(Class::Operator));
  assert!(harness.queued() > 0);

  // `connection_ack` is queued in `tx` but has not been transmitted yet.
  harness.subscribe("1", "{ hello }");
  harness.set_ack(Ack::Whole);
  harness.tick();
  assert_eq!(harness.begun(), 0);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_401 }), 1);
  assert!(harness.ws_frames().contains(&closes(4_401)));
}

#[test]
fn an_empty_pre_ack_fragment_followed_by_post_ack_subscribe_closes_4401() {
  let mut harness = Harness::up(Options::new());
  harness.send(INIT);
  // Empty non-final text frame starts a fragmented message before `connection_ack`.
  harness.feed(&ws_frame(false, 1, b""));
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.ws_frames(), [ack()]);

  // Continuation completes the `subscribe` after `connection_ack` was transmitted.
  let payload = subscribe("1", "{ hello }");
  harness.feed(&ws_frame(true, 0, payload.as_bytes()));
  assert_eq!(harness.begun(), 0);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_401 }), 1);
  assert_eq!(harness.ws_frames(), [closes(4_401)]);
}

#[test]
fn an_init_in_a_later_read_behind_queued_pings_under_backpressure_succeeds() {
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_init_timeout(Duration::from_secs(3))
    .with_write_stall_timeout(Duration::from_secs(30))
    .with_rate_window(Duration::ZERO);
  let mut harness = Harness::up(options);
  harness.set_ack(Ack::Hold);
  // First ping fills `tx` above high-water; second ping waits while `tx` stays full.
  let mut pings = ws_text(r#"{"type":"ping"}"#);
  pings.extend(ws_text(r#"{"type":"ping"}"#));
  harness.feed(&pings);
  assert_eq!(harness.questions(), 0);

  // `connection_init` arrives in a separate read while output is still blocked.
  harness.feed(&ws_text(INIT));
  assert_eq!(harness.questions(), 1);
  harness.advance(3_000);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_408 }), 0);

  harness.authenticate(who(Class::Operator));
  harness.set_ack(Ack::Whole);
  harness.tick();
  let frames = harness.ws_frames();
  assert!(frames.contains(&ack()), "{frames:?}");
}

#[test]
fn a_partial_pre_ack_frame_header_followed_by_post_ack_subscribe_closes_4401() {
  let mut harness = Harness::up(Options::new());
  harness.send(INIT);
  harness.set_ack(Ack::Hold);
  harness.authenticate(who(Class::Operator));
  assert!(harness.queued() > 0);

  // Five bytes of a six-byte masked text frame header arrive before `connection_ack` is written.
  let frame = ws_text(&subscribe("1", "{ hello }"));
  harness.feed(&frame[..5]);

  // Transmit `connection_ack`, then feed the remaining mask byte and payload.
  harness.set_ack(Ack::Whole);
  harness.tick();
  assert_eq!(harness.ws_frames(), [ack()]);

  harness.feed(&frame[5..]);
  assert_eq!(harness.begun(), 0);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_401 }), 1);
  assert_eq!(harness.ws_frames(), [closes(4_401)]);

  // A partial WebSocket Ping control frame header before `connection_ack` must not taint a
  // post-ack `subscribe` that follows it.
  let mut harness = Harness::up(Options::new());
  harness.send(INIT);
  harness.set_ack(Ack::Hold);
  harness.authenticate(who(Class::Operator));
  let ping = ws_frame(true, 9, b"hi");
  harness.feed(&ping[..5]);
  harness.set_ack(Ack::Whole);
  harness.tick();
  assert_eq!(harness.ws_frames(), [ack()]);
  harness.feed(&ping[5..]);
  harness.subscribe("1", "{ hello }");
  assert_eq!(harness.begun(), 1);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_401 }), 0);
}

#[test]
fn a_split_utf8_char_under_backpressure_keeps_unread_octets_bounded() {
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_ws_feed_chunk(NonZeroU32::MIN)
    .with_ws_max_message(NonZeroU32::new(64).unwrap())
    .with_rate_window(Duration::ZERO);
  let mut harness = Harness::up(options);
  harness.set_ack(Ack::Hold);

  // Two pre-init pings fill `tx` above high-water and leave 15 octets deferred.
  let mut input = ws_text(r#"{"type":"ping"}"#);
  input.extend(ws_text(r#"{"type":"ping"}"#));
  // 49 ASCII bytes + 2-byte UTF-8 `é` + 3-byte suffix = 54 bytes (<= 64 max message).
  let third = format!(
    r#"{{"type":"ping","payload":{{"x":"{}é"}}}}"#,
    "a".repeat(18)
  );
  assert_eq!(third.len(), 54);
  input.extend(ws_text(&third));
  harness.feed(&input);

  // Once output room returns, all three pings are answered with pongs.
  harness.set_ack(Ack::Whole);
  harness.tick();
  let pongs = harness
    .ws_frames()
    .into_iter()
    .filter(|frame| matches!(frame, Frame::Text(text) if text.contains(r#""type":"pong""#)))
    .count();
  assert_eq!(pongs, 3);
}

#[test]
fn many_ws_control_pings_under_backpressure_do_not_block_init() {
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_init_timeout(Duration::from_secs(3))
    .with_write_stall_timeout(Duration::from_secs(30))
    .with_rate_window(Duration::ZERO);
  let mut harness = Harness::up(options);
  harness.set_ack(Ack::Hold);

  // Send more RFC 6455 Ping control frames than `websocket-proto`'s pending-pong cap (16),
  // leaving their Pong replies unwritten behind a full output queue.
  let mut pings = Vec::new();
  for _ in 0..24 {
    pings.extend(ws_frame(true, 9, b""));
  }
  harness.feed(&pings);
  // `connection_init` arrives in a separate read before the 3s init deadline.
  harness.feed(&ws_text(INIT));

  harness.advance(3_000);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_408 }), 0);
  assert_eq!(harness.questions(), 1);

  harness.authenticate(who(Class::Operator));
  harness.set_ack(Ack::Whole);
  harness.tick();
  assert!(harness.ws_frames().contains(&ack()));
}

#[test]
fn exact_limit_ascii_init_under_backpressure_does_not_stall() {
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_ws_feed_chunk(NonZeroU32::MIN)
    .with_ws_max_message(NonZeroU32::new(26).unwrap())
    .with_init_timeout(Duration::from_secs(3))
    .with_write_stall_timeout(Duration::from_secs(30))
    .with_rate_window(Duration::ZERO);
  let mut harness = Harness::up(options);
  harness.set_ack(Ack::Hold);

  // A GraphQL ping leaves its pong queued above high-water, then an exact-limit 26-byte ASCII
  // `connection_init` arrives.
  assert_eq!(INIT.len(), 26);
  harness.feed(&ws_text(r#"{"type":"ping"}"#));
  harness.feed(&ws_text(INIT));

  assert_eq!(harness.questions(), 1);
  harness.advance(3_000);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_408 }), 0);
}

#[test]
fn ack_arrives_under_a_ping_flood() {
  let narrow = || {
    Options::new()
      .with_transmit_high_water(NonZeroU32::MIN)
      .with_ws_keepalive(None)
      .with_write_stall_timeout(Duration::ZERO)
      .with_rate_window(Duration::ZERO)
  };
  let cases = [
    (ws_frame(true, 9, b""), "WebSocket"),
    (ws_text(r#"{"type":"ping"}"#), "GraphQL"),
  ];
  for (ping, kind) in cases {
    let mut harness = Harness::up(narrow());
    harness.set_ack(Ack::Hold);
    let mut first = ping.clone();
    first.extend_from_slice(&ping);
    first.extend(ws_text(INIT));
    harness.feed(&first);
    assert_eq!(harness.questions(), 1);
    harness.authenticate(who(Class::Operator));
    let mut frames = Vec::new();
    for _ in 0..8 {
      harness.feed(&ping);
      let queued = harness.queued();
      assert!(queued > 0);
      harness.ack(queued);
      frames.extend(harness.ws_frames());
      if frames.contains(&ack()) {
        break;
      }
    }
    assert!(
      frames.contains(&ack()),
      "connection_ack starved behind sustained {kind} pings: {frames:?}"
    );
  }
}

#[test]
fn everything_that_waited_is_sent_after_a_ping_flood_ends() {
  let options = Options::new()
    .with_transmit_high_water(NonZeroU32::MIN)
    .with_ws_keepalive(None)
    .with_write_stall_timeout(Duration::ZERO)
    .with_rate_window(Duration::ZERO);
  let mut harness = Harness::acked(options);
  harness.subscribe("s", TICKS);
  harness.subscribe("q", "{ slow }");
  let sub_op = harness.asked_sources()[0];
  let demands_of = |harness: &Harness| {
    harness
      .actions()
      .iter()
      .filter(|seen| matches!(seen, Seen::SourceDemand { op } if *op == sub_op))
      .count()
  };
  assert_eq!(demands_of(&harness), 1);

  // Fill `tx` with tick 1 so the next `SourceDemand` waits, and resolve `"q"` behind full output.
  harness.set_ack(Ack::Hold);
  harness.give(sub_op, TestValue::Int(1));
  assert!(harness.queued() > 0);
  harness.answer("slow", TestValue::Text("ok".to_owned()));

  // Flood more WebSocket Pings than `websocket-proto`'s 16-entry Pong cap, plus GraphQL pings and
  // a waiting `subscribe` behind them.
  let gql_count = 32_usize;
  let mut flood = Vec::new();
  for _ in 0..24 {
    flood.extend(ws_frame(true, 9, b"p"));
  }
  for i in 0..gql_count {
    flood.extend(ws_text(&format!(
      r#"{{"type":"ping","payload":{{"n":{i}}}}}"#
    )));
  }
  flood.extend(ws_text(&subscribe("late", "{ hello }")));
  harness.feed(&flood);

  let mut frames = Vec::new();
  for _ in 0..6 {
    harness.feed(&ws_frame(true, 9, b"p"));
    let queued = harness.queued();
    assert!(queued > 0);
    harness.ack(queued);
    frames.extend(harness.ws_frames());
  }

  // End the flood and let everything drain.
  harness.set_ack(Ack::Whole);
  harness.tick();
  frames.extend(harness.ws_frames());

  assert!(demands_of(&harness) > 1);
  harness.give(sub_op, TestValue::Int(2));
  frames.extend(harness.ws_frames());

  let gql_pongs: Vec<&str> = frames
    .iter()
    .filter_map(|frame| match frame {
      Frame::Text(text) if text.contains(r#""type":"pong""#) => Some(text.as_str()),
      _ => None,
    })
    .collect();
  let expected_pongs: Vec<String> = (0..gql_count)
    .map(|i| format!(r#"{{"type":"pong","payload":{{"n":{i}}}}}"#))
    .collect();
  assert_eq!(gql_pongs, expected_pongs);
  assert!(frames.contains(&tick("s", 1)) && frames.contains(&tick("s", 2)));
  assert!(frames.contains(&next("q", r#"{"data":{"slow":"ok"}}"#)) && frames.contains(&done("q")));
  assert!(
    frames.contains(&next("late", r#"{"data":{"hello":"world"}}"#))
      && frames.contains(&done("late"))
  );
  assert!(frames.contains(&Frame::Pong(b"p".to_vec())));
  assert_eq!(harness.queued(), 0);
}
