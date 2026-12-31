//! A connection whose driver lends it a buffer for each pass, and has a limit for what it keeps.

use core::{num::NonZeroU32, time::Duration};

use graphql_http_proto::{
  EndReason, LimitKind, Need, Options, ResponseHeaderError, TransportState,
};

use crate::{
  app::{Class, TestValue},
  forms,
  harness::{Ack, Event, Frame, Harness, Purse, Reader, Rng, closes, subscribe, who, ws_text},
  reply::{CLOSE, GET_J, NO_BODY, SLOW, VARY, asks_for, hello, post, post_hello, reply, request},
};

/// The least that a connection keeps for a client that has begun something.
const FIRST: usize = 16_384;

const NO_MEMORY: Event = Event::LimitHit {
  limit: LimitKind::Memory,
};

const INIT: &str = r#"{"type":"connection_init"}"#;
const PING: &str = r#"{"type":"ping"}"#;

/// It is lent what no row fills.
fn with(purse: Purse) -> Harness {
  let mut harness = Harness::new(Options::new());
  harness.set_purse(4 * FIRST, purse);
  harness
}

fn acked_with(options: Options, purse: Purse) -> Harness {
  let mut harness = Harness::acked(options);
  harness.set_purse(4 * FIRST, purse);
  harness
}

fn turned_away() -> String {
  reply("503 Service Unavailable", &[NO_BODY, CLOSE], "")
}

/// Who waits holds nothing: before its first request, for its answer, and behind it. What has a part
/// of something holds a buffer for the rest.
#[test]
fn a_connection_that_waits_holds_nothing() {
  let mut harness = with(Purse::new(FIRST));
  let text = post_hello();
  let (head, tail) = text.split_at(30);
  harness.feed(head.as_bytes());
  assert_eq!(harness.purse().out, FIRST, "it keeps the part of a head");
  harness.feed(tail.as_bytes());
  // The content waits for the answer to the question who asks.
  assert_eq!(harness.purse().out, FIRST);
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.purse().out, 0);
  assert!(harness.take_output().starts_with("HTTP/1.1 200 OK\r\n"));

  // The text of a request is let go once it is bound, and not when its operation ends.
  harness.feed(post(&asks_for("{ slow }")).as_bytes());
  harness.authenticate(who(Class::Operator));
  assert_eq!((harness.asked(), harness.purse().out), (1, 0));
  harness.answer("slow", TestValue::Null);
  assert_eq!(harness.purse().out, 0);
  assert_eq!(harness.purse().refused, []);
}

/// Nobody is asked for a request that came whole in one pass, nor for a message.
#[test]
fn what_comes_whole_needs_no_memory() {
  let mut harness = with(Purse::new(0));
  harness.feed(request("GET /graphql?query=%7Bhello%7D", &[]).as_bytes());
  harness.authenticate(who(Class::Operator));
  assert_eq!(harness.take_output(), hello(GET_J));
  assert_eq!(harness.purse().refused, []);

  let mut harness = acked_with(Options::new(), Purse::new(0));
  harness.feed(&ws_text(PING));
  assert_eq!(harness.ws_frames().len(), 1, "the ping has its pong");
  assert_eq!(harness.purse().refused, []);
}

/// A part of a head is told so, and nobody is asked who sent it.
#[test]
fn a_request_without_memory_is_turned_away() {
  let mut harness = with(Purse::new(FIRST - 1));
  harness.feed(&post_hello().as_bytes()[..30]);
  assert_eq!(harness.take_output(), turned_away());
  assert_eq!(harness.raised(NO_MEMORY), 1);
  assert_eq!(harness.actions(), []);
  // What it still sends is read and dropped, so that it reads its answer.
  assert_eq!(harness.transport(), TransportState::Lingering);
  harness.feed(post_hello().as_bytes());
  assert_eq!(harness.take_output(), "");
  harness.eof();
  assert_eq!(harness.transport(), TransportState::CloseAfterFlush);
  assert!(harness.finished());
  assert_eq!(harness.raised(NO_MEMORY), 1);
  assert_eq!(harness.purse().out, 0);
}

/// One whose head was read has its answer from the exchange, whoever sent it.
#[test]
fn a_content_without_memory_is_turned_away() {
  let refused = reply("503 Service Unavailable", &[NO_BODY, VARY, CLOSE], "");
  let mut harness = with(Purse::new(0));
  // It came whole, and has to wait for the answer to the question who asks.
  harness.feed(post_hello().as_bytes());
  assert_eq!(harness.take_output(), refused);
  assert_eq!(harness.questions(), 1);
  assert_eq!((harness.begun(), harness.purse().out), (0, 0));

  // Its head alone, which leaves nothing in the buffer. It has begun, and is told at once.
  let mut harness = with(Purse::new(0));
  let text = post_hello();
  let (head, _) = text.split_at(text.find("\r\n\r\n").unwrap() + 4);
  harness.feed(head.as_bytes());
  assert_eq!(harness.take_output(), refused);
  assert_eq!(harness.purse().refused, [Need::Begin]);
}

/// The answer to the request before it is whole, and stands in front.
#[test]
fn a_second_request_is_turned_away_behind_the_first() {
  for (sent, told) in [(20, turned_away()), (usize::MAX, String::new())] {
    let mut harness = with(Purse::new(0));
    harness.feed(request(SLOW, &[]).as_bytes());
    harness.authenticate(who(Class::Operator));
    // While the first runs nobody has to answer the second one. It waits, and no more is read.
    let second = request(SLOW, &[]);
    harness.feed(&second.as_bytes()[..sent.min(second.len())]);
    assert_eq!(harness.take_output(), "");
    assert!(harness.connection_waits() && !harness.read_buffer_open());
    assert_eq!(
      harness.next_timeout(),
      None,
      "it is not accused of anything"
    );
    harness.answer("slow", TestValue::Null);
    harness.tick();
    let output = harness.take_output();
    assert!(output.starts_with("HTTP/1.1 200 OK\r\n"), "{output}");
    assert!(output.ends_with(&told), "{output}");
    // One that had come whole needs no memory by now.
    assert_eq!(harness.questions(), usize::from(told.is_empty()));
    assert_eq!(harness.raised(NO_MEMORY), usize::from(!told.is_empty()));
  }
}

/// Memory that refuses what has begun is no good memory, and the client is told all the same.
#[test]
fn a_request_that_cannot_go_on_is_told_so() {
  let mut harness = with(Purse::new(2 * FIRST));
  let text = post(&asks_for("{ hello }"));
  let (head, content) = text.split_at(text.find("\r\n\r\n").unwrap() + 4);
  harness.feed(head.as_bytes());
  harness.authenticate(who(Class::Operator));
  harness.feed(&content.as_bytes()[..9]);
  let out = harness.purse().out;
  assert!(
    (FIRST + 9..FIRST + 99).contains(&out),
    "its text, and room for more: {out}"
  );
  harness.purse().limit = 0;
  harness.purse().is_strict = true;
  harness.feed(&content.as_bytes()[9..content.len() - 1]);
  assert_eq!(harness.purse().refused[0], Need::GoOn);
  assert_eq!(
    harness.take_output(),
    reply("503 Service Unavailable", &[NO_BODY, VARY, CLOSE], "")
  );
  assert_eq!((harness.raised(NO_MEMORY), harness.purse().out), (1, 0));
}

/// A form whose operation runs is not cut in half, though it was running before anybody was asked.
#[test]
fn a_form_that_runs_goes_on() {
  let content = forms::body(
    &forms::operations(forms::QUERY, r#"{"f":null}"#),
    forms::MAP,
    "",
  );
  let file = forms::part("name=\"0\"; filename=\"a.txt\"", &[], &"x".repeat(200_000));
  let content = content.replace(forms::END, &(file + forms::END));
  let text = forms::post(&content);
  // Up to the head of the file, so that nothing is left over when memory gets short.
  let (first, rest) = text.split_at(text.find("xxx").unwrap());
  let mut harness = with(Purse::new(0));
  harness.reader(0, Reader::After { ms: 1_000 });
  harness.authenticate_at_once(Class::Operator);
  harness.feed(first.as_bytes());
  assert_eq!((harness.begun(), harness.purse().out), (1, FIRST));
  harness.feed(rest.as_bytes());
  assert!(harness.purse().out > 0, "its file waits for a reader");
  harness.advance(1_000);
  assert_eq!(harness.purse().out, 0);
  assert_eq!(harness.purse().refused, []);
  assert_eq!(harness.raised(NO_MEMORY), 0);
}

/// The operation of a form answers before its file has come, and the rest is dropped. That was let in
/// with the operation, though nobody was asked before that ran: neither where it answers behind the
/// pass that began it, nor where it does in the very same one.
#[test]
fn a_form_that_is_answered_early_is_let_in() {
  for (query, answers_later) in [(forms::QUERY, true), ("{ hello }", false)] {
    let operations = forms::operations(query, r#"{"f":null}"#);
    let content = forms::body(&operations, forms::MAP, "");
    let file = forms::part("name=\"0\"; filename=\"a.txt\"", &[], &"x".repeat(9_000));
    let text = forms::post(&content.replace(forms::END, &(file + forms::END)));
    let (first, rest) = text.split_at(text.find("xxx").unwrap());
    let mut harness = with(Purse::new(0));
    harness.authenticate_at_once(Class::Operator);
    harness.feed(first.as_bytes());
    assert_eq!(harness.begun(), 1);
    if answers_later {
      harness.answer("upload", TestValue::Text("early".into()));
    }
    assert!(harness.take_output().starts_with("HTTP/1.1 200 OK"));
    for some in rest.as_bytes().chunks(1_000) {
      harness.feed(some);
      assert!(!harness.connection_waits());
    }
    assert_eq!(harness.purse().refused, []);
    assert_eq!(harness.purse().out, 0);
    assert_eq!(harness.take_output(), "");
  }
}

/// What was allowed to begin goes on to its end, though none of it was held for a while: its head
/// came whole, and the pool is full before the first octet of its content.
#[test]
fn a_request_that_has_begun_is_not_refused() {
  let text = post_hello();
  let head = text.find("\r\n\r\n").unwrap() + 4;
  for cuts in [vec![head], vec![30, head], vec![30, head, head + 1]] {
    let mut harness = with(Purse::new(FIRST));
    harness.authenticate_at_once(Class::Operator);
    let mut from = 0;
    for cut in cuts {
      harness.feed(&text.as_bytes()[from..cut]);
      assert!(harness.purse().out >= FIRST);
      harness.purse().limit = 0;
      from = cut;
    }
    harness.feed(&text.as_bytes()[from..]);
    assert!(harness.take_output().starts_with("HTTP/1.1 200 OK\r\n"));
    assert_eq!((harness.purse().refused.len(), harness.purse().out), (0, 0));
  }

  // The first octet of a message's first frame is no payload, and nothing of it is held.
  let mut harness = acked_with(Options::new(), Purse::new(FIRST));
  let message = ws_text(PING);
  harness.feed(&message[..1]);
  assert_eq!(harness.purse().out, FIRST);
  harness.purse().limit = 0;
  harness.feed(&message[1..9]);
  assert!(!harness.connection_waits());
  harness.feed(&message[9..]);
  assert_eq!(harness.ws_frames().len(), 1, "the ping has its pong");
  assert_eq!((harness.purse().refused.len(), harness.purse().out), (0, 0));
}

/// The leave of one is not the next one's, which came in behind it by the same read.
#[test]
fn the_next_one_asks_for_itself() {
  let text = post(&asks_for("{ slow }"));
  let (some, rest) = text.split_at(text.len() - 4);
  let mut harness = with(Purse::new(usize::MAX));
  harness.authenticate_at_once(Class::Operator);
  harness.feed(some.as_bytes());
  harness.purse().limit = 0;
  harness.feed((rest.to_owned() + &text[..20]).as_bytes());
  assert_eq!(harness.asked(), 1, "the first one runs");
  assert!(harness.connection_waits());
  assert_eq!(harness.purse().out, 0, "the first one's went back");
  harness.answer("slow", TestValue::Null);
  let output = harness.take_output();
  assert!(output.starts_with("HTTP/1.1 200 OK\r\n"), "{output}");
  assert!(output.ends_with(&turned_away()), "{output}");

  let message = ws_text(PING);
  let (some, rest) = message.split_at(9);
  let mut harness = acked_with(Options::new(), Purse::new(usize::MAX));
  harness.feed(some);
  harness.purse().limit = 0;
  harness.feed(&[rest, some].concat());
  assert_eq!(harness.ws_frames().len(), 1, "the first one has its pong");
  assert!(harness.connection_waits());
  assert_eq!(harness.purse().out, 0);
}

/// What came whole and waits for its client to read is no message that its client owes the rest of.
#[test]
fn what_waits_for_the_client_to_read_does_not_wait_for_memory() {
  let small = NonZeroU32::MIN;
  let options = || Options::new().with_transmit_high_water(small);
  let mut harness = Harness::up(options());
  harness.set_purse(FIRST, Purse::new(0));
  harness.set_ack(Ack::Hold);
  // The first pong fills what may wait to be written, and the second is owed.
  harness.feed(&[ws_text(PING), ws_text(PING)].concat());
  assert!(!harness.connection_waits());
  assert!(harness.purse().out > 0, "it counts");
  assert_eq!(harness.purse().refused, []);
  harness.advance(3_000);
  assert_eq!(harness.raised(Event::WsClosed { code: 4_408 }), 1);

  let mut harness = acked_with(options(), Purse::new(0));
  harness.set_ack(Ack::Hold);
  harness.feed(&ws_text(PING));
  harness.feed(&ws_text(&subscribe("1", "{ hello }")));
  assert!(!harness.connection_waits());
  assert_eq!((harness.begun(), harness.purse().refused.len()), (0, 0));
}

/// Requests one behind the other, cut anywhere, while the pool is full and is not. A model knows
/// where each begins: it is asked for once, at the end of the read that brought its first octet and
/// not its last. The first that is refused is told 503, and no other is.
#[test]
fn each_request_asks_once() {
  let text = post_hello();
  let (mut refused, mut whole) = (0, 0);
  for seed in 1..=600 {
    let mut rng = Rng::new(seed);
    let all = text.repeat(1 + rng.up_to(5));
    let mut harness = with(Purse::new(0));
    harness.authenticate_at_once(Class::Operator);
    let (mut at, mut allowed, mut turned_away) = (0, None, false);
    while at < all.len() && !turned_away {
      let is_full = rng.up_to(4) == 1;
      harness.purse().limit = if is_full { 0 } else { usize::MAX };
      let some = rng.up_to((all.len() - at).min(200));
      harness.feed(&all.as_bytes()[at..at + some]);
      at += some;
      let begun = (at % text.len() > 0).then_some(at / text.len());
      if begun.is_some() && begun != allowed {
        turned_away = is_full;
        allowed = begun;
      }
      let answers = harness.output().windows(12);
      let answers = answers.filter(|octets| octets == b"HTTP/1.1 200").count();
      assert_eq!(answers, at / text.len(), "seed {seed}");
      assert_eq!(
        harness.raised(NO_MEMORY),
        usize::from(turned_away),
        "seed {seed}"
      );
      assert_eq!(
        harness.purse().refused.len(),
        usize::from(turned_away),
        "seed {seed}"
      );
      assert_eq!(
        harness.purse().out > 0,
        begun.is_some() && !turned_away,
        "seed {seed}"
      );
    }
    refused += usize::from(turned_away && at > text.len());
    whole += usize::from(!turned_away);
  }
  assert!(
    refused > 100 && whole > 100,
    "{refused} behind another, {whole} whole"
  );
}

/// The same for the messages of a socket. One that is refused is not read on, and goes on where it
/// was once there is room.
#[test]
fn each_message_asks_once() {
  let message = ws_text(PING);
  let mut waited = 0;
  for seed in 1..=600 {
    let mut rng = Rng::new(seed);
    let count = 1 + rng.up_to(8);
    let all = message.repeat(count);
    let mut harness = acked_with(Options::new(), Purse::new(0));
    let (mut sent, mut read, mut allowed, mut waits) = (0, 0, None, false);
    while read < all.len() {
      let is_full = rng.up_to(3) == 1;
      harness.purse().limit = if is_full { 0 } else { usize::MAX };
      let some = rng.up_to(40).min(all.len() - sent);
      harness.feed(&all[sent..sent + some]);
      harness.tick();
      sent += some;
      let is_let_in = waits && !is_full;
      if is_let_in {
        allowed = Some(read / message.len());
      }
      if !waits || is_let_in {
        read = sent;
      }
      let begun = (read % message.len() > 0).then_some(read / message.len());
      waits = begun.is_some() && begun != allowed && is_full;
      if !waits {
        allowed = begun;
      }
      assert_eq!(harness.connection_waits(), waits, "seed {seed}");
      waited += usize::from(waits);
    }
    assert_eq!(harness.ws_frames().len(), count, "seed {seed}");
    assert_eq!(harness.purse().out, 0, "seed {seed}");
  }
  assert!(waited > 500, "{waited}");
}

/// Half a message waits, and nothing more of the client's is read. It goes on where it was.
#[test]
fn a_socket_waits_for_memory() {
  let mut harness = acked_with(Options::new(), Purse::new(0));
  let message = ws_text(PING);
  let (some, rest) = message.split_at(12);
  harness.feed(some);
  assert!(harness.connection_waits());
  assert_eq!(harness.transport(), TransportState::Open);
  assert!(!harness.read_buffer_open());
  harness.feed(rest);
  harness.tick();
  assert_eq!(harness.ws_frames(), []);
  let told = |harness: &Harness| {
    let events = harness.events().iter();
    events
      .filter(|event| **event == Event::WaitsForMemory)
      .count()
  };
  assert_eq!(told(&harness), 1, "it is told once, as the wait begins");
  // Room for one buffer lets one in, though a part of its message is held beside that.
  harness.purse().limit = FIRST;
  harness.tick();
  assert_eq!(harness.ws_frames().len(), 1, "the ping has its pong");
  assert_eq!(harness.purse().out, 0);
  harness.purse().limit = 0;
  harness.feed(some);
  assert_eq!(told(&harness), 2);
}

/// One that was allowed to begin and is refused then has no way to go on.
#[test]
fn a_message_that_cannot_go_on_ends_its_socket() {
  let mut harness = acked_with(Options::new(), Purse::new(2 * FIRST));
  harness.feed(&ws_text(&subscribe("1", "subscription { ticks }")));
  let _ = harness.ws_frames();
  let message = ws_text(&subscribe("2", &" ".repeat(3 * FIRST)));
  let (some, rest) = message.split_at(12);
  harness.feed(some);
  assert_eq!(harness.purse().refused, []);
  harness.purse().limit = 0;
  harness.purse().is_strict = true;
  harness.feed(&rest[..2 * FIRST]);
  assert_eq!(harness.purse().refused, [Need::GoOn]);
  assert_eq!(harness.transport(), TransportState::Closed);
  let ended: Vec<_> = harness.ended().iter().map(|(_, why)| *why).collect();
  assert_eq!(ended, [EndReason::Closed]);
}

/// The time that a client has to say who it is does not run while nothing of it is read, and starts
/// anew behind that. The wait has a time of its own.
#[test]
fn no_client_is_accused_of_what_is_not_read() {
  let options = || {
    Options::new()
      .with_init_timeout(Duration::from_secs(3))
      .with_memory_timeout(Duration::from_secs(30))
      .with_ws_keepalive(None)
  };
  let message = ws_text(INIT);
  let (some, rest) = message.split_at(9);
  let up = || {
    let mut harness = Harness::up(options());
    harness.set_purse(FIRST, Purse::new(0));
    harness.advance(2_000);
    harness.feed(some);
    harness.feed(rest);
    harness
  };

  let mut harness = up();
  harness.advance(29_999);
  assert_eq!((harness.ws_frames(), harness.questions()), (vec![], 0));
  harness.purse().limit = usize::MAX;
  harness.tick();
  assert_eq!(harness.questions(), 1, "its message had come in time");

  // Behind the wait it has its three seconds, and no more.
  let mut harness = Harness::up(options());
  harness.set_purse(FIRST, Purse::new(0));
  harness.advance(2_000);
  harness.feed(some);
  harness.advance(20_000);
  harness.purse().limit = usize::MAX;
  harness.tick();
  harness.advance(2_999);
  assert_eq!(harness.ws_frames(), []);
  harness.advance(1);
  assert_eq!(harness.ws_frames(), [closes(4_408)]);

  let mut harness = up();
  harness.advance(30_000);
  assert_eq!(harness.ws_frames(), [closes(1_013)]);
  assert_eq!(harness.raised(NO_MEMORY), 1);
  assert!(
    harness.read_buffer_open(),
    "it reads until the client's Close"
  );
}

/// What a client reads does not depend on when there was memory, as long as there was some in the
/// end. The seed says how the octets are cut, how many are lent, and what is refused.
#[test]
fn a_socket_that_had_to_wait_says_the_same() {
  let ops: Vec<u8> = (0..12)
    .flat_map(|id| ws_text(&subscribe(&id.to_string(), "{ hello }")))
    .collect();
  let run = |purse: Option<Purse>, seed: u64| {
    let mut harness = Harness::acked(Options::new());
    let mut rng = Rng::new(seed);
    let had = purse.is_some();
    if let Some(purse) = purse {
      harness.set_purse(1 + rng.up_to(100), purse);
    }
    harness.set_ack(Ack::Pieces { seed });
    let mut rng = Rng::new(seed);
    let mut rest = &ops[..];
    while !rest.is_empty() {
      let (piece, more) = rest.split_at(rng.up_to(rest.len().min(90)));
      harness.feed(piece);
      rest = more;
    }
    harness.set_ack(Ack::Whole);
    harness.tick();
    let refused = if had {
      assert_eq!(harness.purse().out, 0, "seed {seed}");
      harness.purse().refused.len()
    } else {
      0
    };
    // How the octets are cut can say which of two operations is served first.
    let frames = harness
      .ws_frames()
      .into_iter()
      .filter_map(|frame| match frame {
        Frame::Text(text) => Some(text),
        _ => None,
      });
    let mut frames: Vec<_> = frames
      .map(|text| (text.split('"').nth(3).unwrap().to_owned(), text))
      .collect();
    frames.sort_by(|(a, _), (b, _)| a.cmp(b));
    (frames, refused)
  };
  let mut refused = 0;
  for seed in 1..=300 {
    let (frames, times) = run(Some(Purse::by_chance(seed)), seed);
    assert_eq!(frames, run(None, seed).0, "seed {seed}");
    refused += times;
  }
  assert!(refused > 1_000, "{refused}");
}

/// A resolver that runs later asks when it gets there. Until then nothing was made for it.
#[test]
fn headers_that_are_asked_for_late() {
  let mut harness = Harness::new(Options::new());
  harness.feed(request(SLOW, &[]).as_bytes());
  harness.authenticate(who(Class::Operator));
  let late = harness.late_headers();
  let headers = late.get().unwrap();
  headers.append("X-Trace-Id", "7").unwrap();
  late
    .clone()
    .get()
    .unwrap()
    .append("X-Trace-Id", "8")
    .unwrap();
  harness.answer("slow", TestValue::Null);
  let output = harness.take_output();
  assert!(
    output.contains("X-Trace-Id: 7\r\nX-Trace-Id: 8\r\n"),
    "{output}"
  );
  assert_eq!(late.get().unwrap_err(), ResponseHeaderError::TooLate);
}
