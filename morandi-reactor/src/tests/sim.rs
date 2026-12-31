//! Connections by chance. One number decides everything that is not in the loop's own logic: how the
//! clients' octets are cut, how slowly they read, when they go, how long each resolver takes, when a
//! thread that blocks is done, when there is memory, and who runs next.
//!
//! First everything is as bad as the number says. Then all of it stops, and what is owed has to come
//! within a bounded time. A connection is polled when it was woken and not before, so a wake that was
//! lost is a connection that hangs, and the number that shows it is in the message.
//!
//! What a client reads is compared with what the same program answers in process, without a server. A
//! file has its weight for an answer.

use core::{fmt, time::Duration};
use std::{
  collections::{BTreeMap, VecDeque},
  fmt::Write as _,
};

use morandi_resolver::graphql::{Program, Response};
use tokio::{task::yield_now, time::advance};

use super::{
  adapter::message as ws_text,
  grove::{Grove, Path, do_a_job, next, program},
  post, post_with,
};
use crate::memory::Pool;

struct Dice(u64);

impl Dice {
  fn of(seed: u64) -> Self {
    Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
  }

  /// One of `0..sides`.
  fn roll(&mut self, sides: usize) -> usize {
    self.0 = next(self.0);
    usize::try_from((self.0 >> 11) % u64::try_from(sides).unwrap()).unwrap()
  }

  fn selection(&mut self, depth: usize, out: &mut String) {
    out.push_str("{ id ");
    for at in 0..=self.roll(3) {
      let field = match self.roll(if depth == 0 { 5 } else { 7 }) {
        0 => "late",
        1 => "odd",
        2 => "ready",
        3 => "blocks",
        4 if self.roll(3) == 0 => "boom",
        4 => "late",
        _ => {
          write!(out, "f{at}: below(count: {}) ", self.roll(4)).unwrap();
          self.selection(depth - 1, out);
          continue;
        }
      };
      write!(out, "f{at}: {field} ").unwrap();
    }
    out.push_str("} ");
  }

  fn query(&mut self) -> String {
    let mut out = String::new();
    if self.roll(4) == 0 {
      out.push_str("mutation { ");
      for at in 0..=self.roll(2) {
        write!(out, "m{at}: plant(id: {}) ", self.roll(15)).unwrap();
        self.selection(2, &mut out);
      }
    } else {
      out.push_str("{ quick ");
      for at in 0..=self.roll(2) {
        let (from, count) = (self.roll(50), self.roll(5));
        write!(out, "q{at}: trees(from: {from}, count: {count}) ").unwrap();
        self.selection(2, &mut out);
      }
    }
    out.push('}');
    out
  }

  fn subscription(&mut self) -> String {
    let mut out = String::from("subscription { ");
    if self.roll(3) == 0 {
      write!(out, "counts(count: {}) ", self.roll(4)).unwrap();
    } else {
      let from = [1, 13, 20, 64][self.roll(4)];
      write!(out, "grows(from: {from}, count: {}) ", self.roll(5)).unwrap();
      self.selection(1, &mut out);
    }
    out.push('}');
    out
  }
}

/// What a response says, whatever answered first: only the order of `errors` follows the time.
fn said(response: &str) -> (String, usize) {
  let data = response.split_once("\"data\":").map(|(_, data)| data);
  let errors = response.matches("\"message\":").count();
  (data.unwrap_or("none").to_owned(), errors)
}

/// Every response to `query`, by a program in process.
fn expected(program: &Program<Grove>, query: &str) -> Vec<String> {
  let document = program.prepare(query).expect(query);
  let responses = document.call(0).responses().run();
  responses.map(Response::into_string).collect()
}

/// What one request over HTTP asks.
#[derive(Debug)]
enum Ask {
  Query(String),
  /// To weigh a file of so many octets.
  File(usize),
}

impl Ask {
  fn request(&self) -> Vec<u8> {
    let weight = match self {
      Self::Query(query) => return post(query).into_bytes(),
      Self::File(weight) => *weight,
    };
    let part = |name: &str, content: &str| {
      format!("--b\r\nContent-Disposition: form-data; name={name}\r\n\r\n{content}\r\n")
    };
    let query = "mutation ($file: Upload!) { weigh(file: $file) }";
    let operations = format!(r#"{{"query":"{query}","variables":{{"file":null}}}}"#);
    let body = [
      part("operations", &operations),
      part("map", r#"{"0":["variables.file"]}"#),
      part("0; filename=x", &"x".repeat(weight)),
      "--b--\r\n".to_owned(),
    ]
    .concat();
    let length = body.len();
    format!(
      "POST /graphql HTTP/1.1\r\nHost: x\r\nContent-Type: multipart/form-data; boundary=b\r\n\
       GraphQL-Require-Preflight: 1\r\nContent-Length: {length}\r\n\r\n{body}"
    )
    .into_bytes()
  }

  fn expected(&self, program: &Program<Grove>) -> Vec<String> {
    match self {
      Self::Query(query) => expected(program, query),
      Self::File(weight) => vec![format!(r#"{{"data":{{"weigh":{weight}}}}}"#)],
    }
  }
}

/// How a client talks.
#[derive(Debug)]
enum Talk {
  /// One request behind another, on one connection.
  Http(Vec<Ask>),
  /// One stream of events.
  Stream(String),
  /// Operations on a WebSocket, each under its place as an id.
  Socket(Vec<String>),
}

struct Client {
  talk: Talk,
  path: Path,
  /// What it has still to send.
  unsent: Vec<u8>,
  /// What it sends behind that, each once it has received the text in front.
  behind: VecDeque<(&'static str, Vec<u8>)>,
  is_gone: bool,
}

const UPGRADE: &str = "GET /graphql HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\n\
                       Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
                       Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                       Sec-WebSocket-Protocol: graphql-transport-ws\r\n\r\n";

impl fmt::Debug for Client {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let pipe = self.path.pipe();
    f.debug_struct("Client")
      .field("talk", &self.talk)
      .field("unsent", &self.unsent.len())
      .field("unread", &pipe.unread())
      .field("is_gone", &self.is_gone)
      .field("is_over", &self.path.is_over())
      .field("received", &String::from_utf8_lossy(&pipe.received))
      .finish()
  }
}

impl Client {
  fn new(dice: &mut Dice, path: Path) -> Self {
    let talk = match dice.roll(3) {
      0 => {
        let asks = (0..=dice.roll(4)).map(|_| match dice.roll(4) {
          0 => Ask::File(dice.roll(40_000)),
          _ => Ask::Query(dice.query()),
        });
        Talk::Http(asks.collect())
      }
      1 => Talk::Stream(dice.subscription()),
      _ => {
        let asks = (0..=dice.roll(5)).map(|_| match dice.roll(2) {
          0 => dice.query(),
          _ => dice.subscription(),
        });
        Talk::Socket(asks.collect())
      }
    };
    let mut behind = VecDeque::new();
    let unsent = match &talk {
      Talk::Http(asks) => asks.iter().flat_map(Ask::request).collect(),
      Talk::Stream(query) => post_with(query, "Accept: text/event-stream\r\n").into_bytes(),
      Talk::Socket(queries) => {
        behind.push_back(("\r\n\r\n", ws_text(r#"{"type":"connection_init"}"#)));
        let mut asks = Vec::new();
        for (id, query) in queries.iter().enumerate() {
          let subscribe =
            format!(r#"{{"id":"{id}","type":"subscribe","payload":{{"query":"{query}"}}}}"#);
          asks.extend(ws_text(&subscribe));
        }
        behind.push_back((r#"{"type":"connection_ack"}"#, asks));
        UPGRADE.as_bytes().to_vec()
      }
    };
    Self {
      talk,
      path,
      unsent,
      behind,
      is_gone: false,
    }
  }

  /// Sends at most `most` octets of what it has left.
  fn send(&mut self, most: usize) {
    if self.is_gone {
      return;
    }
    if self.unsent.is_empty()
      && let Some((text, _)) = self.behind.front()
      && String::from_utf8_lossy(&self.path.pipe().received).contains(text)
      && let Some((_, octets)) = self.behind.pop_front()
    {
      self.unsent = octets;
    }
    let some = most.min(self.unsent.len());
    if some > 0 {
      let octets: Vec<u8> = self.unsent.drain(..some).collect();
      self.path.pipe().send_octets(&octets);
    }
  }

  fn go(&mut self) {
    self.is_gone = true;
    self.path.pipe().reset();
  }

  /// The bodies of the responses that came whole, and whether it was turned away behind them.
  fn bodies(&self) -> (Vec<String>, bool) {
    let Talk::Http(asks) = &self.talk else {
      return (Vec::new(), false);
    };
    let received = self.path.pipe().received.clone();
    let mut rest = &received[..];
    let mut bodies = Vec::new();
    while let Some(end) = rest.windows(4).position(|end| end == b"\r\n\r\n") {
      let head = core::str::from_utf8(&rest[..end]).unwrap();
      if head.starts_with("HTTP/1.1 503") {
        return (bodies, true);
      }
      // Whole, with errors beside its data, or with errors alone.
      let is_answered = ["200", "294", "422"].contains(&&head[9..12]);
      assert!(is_answered, "{head}");
      // Its own header, and no other request's.
      let weight = head.split("X-Weight: ").nth(1);
      let weight = weight.map(|weight| weight.lines().next().unwrap().parse().unwrap());
      let asked = match asks[bodies.len()] {
        Ask::Query(_) => None,
        Ask::File(weight) => Some(weight),
      };
      assert_eq!(weight, asked, "{head}");
      let length = head.split("Content-Length: ").nth(1).unwrap();
      let length: usize = length.lines().next().unwrap().parse().unwrap();
      let Some(body) = rest.get(end + 4..end + 4 + length) else {
        break;
      };
      bodies.push(String::from_utf8(body.to_vec()).unwrap());
      rest = &rest[end + 4 + length..];
    }
    (bodies, false)
  }

  /// The messages of a socket, by the id of their operation: each payload, and what ended it.
  fn messages(&self) -> BTreeMap<usize, (Vec<String>, Option<String>)> {
    let received = self.path.pipe().received.clone();
    let mut all = BTreeMap::<usize, (Vec<String>, Option<String>)>::new();
    let head = received.windows(4).position(|end| end == b"\r\n\r\n");
    let mut rest = head.map_or(&[][..], |end| &received[end + 4..]);
    while let [first, second, more @ ..] = rest {
      let (length, more) = match second {
        126 if more.len() >= 2 => (
          usize::from(u16::from_be_bytes([more[0], more[1]])),
          &more[2..],
        ),
        length @ 0..=125 => (usize::from(*length), more),
        _ => break,
      };
      let Some(payload) = more.get(..length) else {
        break;
      };
      rest = &more[length..];
      assert_eq!(first & 0x8f, 0x81, "{}", String::from_utf8_lossy(payload));
      let text = core::str::from_utf8(payload).unwrap();
      let Some(text) = text.strip_prefix(r#"{"id":""#) else {
        continue;
      };
      let (id, text) = text.split_once(r#"","type":""#).unwrap();
      let entry = all.entry(id.parse().unwrap()).or_default();
      assert_eq!(entry.1, None, "a message behind the last: {text}");
      match text.strip_prefix(r#"next","payload":"#) {
        Some(payload) => entry.0.push(payload[..payload.len() - 1].to_owned()),
        None => entry.1 = Some(text.to_owned()),
      }
    }
    all
  }

  /// Whether it has all that it is owed, which is checked against what `program` answers.
  fn has_all(&self, program: &Program<Grove>, seed: u64, may_refuse: bool) -> bool {
    let same = |got: &[String], wanted: &[String]| {
      let got: Vec<_> = got.iter().map(|text| said(text)).collect();
      let wanted: Vec<_> = wanted.iter().map(|text| said(text)).collect();
      assert!(
        got.len() <= wanted.len() && got[..] == wanted[..got.len()],
        "seed {seed}: {got:#?} and not {wanted:#?}"
      );
      got.len() == wanted.len()
    };
    match &self.talk {
      Talk::Http(asks) => {
        let (bodies, is_refused) = self.bodies();
        assert!(may_refuse || !is_refused, "seed {seed}: there was memory");
        let wanted: Vec<_> = asks.iter().flat_map(|ask| ask.expected(program)).collect();
        same(&bodies, &wanted) || is_refused
      }
      Talk::Stream(query) => {
        let text = self.path.pipe().text();
        if text.starts_with("HTTP/1.1 503") {
          assert!(may_refuse, "seed {seed}: there was memory");
          return true;
        }
        let got: Vec<_> = text
          .lines()
          .filter_map(|line| line.strip_prefix("data: "))
          .map(str::to_owned)
          .collect();
        let mut wanted = expected(program, query);
        // The stream of a source that breaks ends, and says no more.
        if wanted.len() > 1 && !wanted.last().unwrap().contains("\"data\":") {
          wanted.pop();
        }
        same(&got, &wanted) && text.ends_with("0\r\n\r\n")
      }
      Talk::Socket(queries) => {
        if self.path.pipe().received.starts_with(b"HTTP/1.1 503") {
          assert!(may_refuse, "seed {seed}: there was memory");
          return true;
        }
        let got = self.messages();
        let mut has_all = true;
        for (id, query) in queries.iter().enumerate() {
          let Some((payloads, end)) = got.get(&id) else {
            has_all = false;
            continue;
          };
          let mut wanted = expected(program, query);
          let has_no_data = wanted
            .last()
            .is_some_and(|last| !last.contains("\"data\":"));
          // An operation that is refused is told so by one `error`, and so is a source that breaks.
          // One that does not open is told so by a result.
          let breaks = has_no_data && (wanted.len() > 1 || !query.starts_with("subscription"));
          if breaks {
            wanted.pop();
          }
          let is_whole = same(payloads, &wanted);
          let kind = if breaks { "error" } else { "complete" };
          let is_ended = end.as_ref().is_some_and(|end| end.starts_with(kind));
          assert!(
            is_whole || end.is_none(),
            "seed {seed}: `{query}` ended too soon, by {end:?}: {payloads:#?}"
          );
          has_all &= is_whole && is_ended;
        }
        has_all
      }
    }
  }
}

/// What a run has seen, so that the numbers can be known to have thrown some of each.
#[derive(Default)]
struct Seen {
  gone: usize,
  refused: usize,
  /// How many of these had been answered before, by the same connection.
  behind: usize,
  /// How often one waited for memory as it was polled.
  waited: usize,
  whole: usize,
  /// Files whose weight was told.
  files: usize,
}

async fn run(seed: u64, seen: &mut Seen) {
  let mut dice = Dice::of(seed);
  let grove = Grove::default();
  grove.book().dice = seed | 1;
  let served = program(&grove);
  let oracle = program(&Grove::default());
  let is_short = dice.roll(2) == 0;
  let limit = if is_short {
    (1 + dice.roll(3)) * 16_384
  } else {
    usize::MAX >> 1
  };
  let pool = Pool::new(u64::try_from(limit).unwrap());
  let mut other = pool.charge();
  let mut clients: Vec<_> = (0..=dice.roll(3))
    .map(|_| Client::new(&mut dice, Path::new(&served, &pool)))
    .collect();
  for client in &mut clients {
    client.path.pipe().room = dice.roll(3_000);
  }

  // Everything is as bad as the dice say.
  for _ in 0..dice.roll(2_000) {
    let count = clients.len();
    let client = &mut clients[dice.roll(count)];
    match dice.roll(12) {
      0..=3 => {
        if client.path.poll() {
          seen.waited += usize::from(client.path.waits_for_memory());
        }
      }
      4 | 5 => yield_now().await,
      6 => client.send(1 + dice.roll(300)),
      7 => {
        let mut pipe = client.path.pipe();
        pipe.room = pipe.received.len() + dice.roll(3_000);
        pipe.wake();
      }
      8 => advance(Duration::from_millis(u64::try_from(dice.roll(8)).unwrap())).await,
      9 => {
        do_a_job(|jobs| dice.roll(jobs));
      }
      10 if is_short => other.set([0, limit, limit, dice.roll(limit)][dice.roll(4)]),
      _ if dice.roll(500) == 0 => client.go(),
      _ => {}
    }
  }

  // It is over. What is owed has to come.
  other.set(0);
  for client in &mut clients {
    let mut pipe = client.path.pipe();
    pipe.room = usize::MAX;
    pipe.wake();
  }
  let mut turns = 0;
  loop {
    for client in &mut clients {
      client.send(usize::MAX);
      while client.path.poll() {}
    }
    while do_a_job(|_| 0) {}
    for _ in 0..3 {
      yield_now().await;
    }
    let is_quiet = turns % 8 == 0;
    let owes = |client: &Client| {
      let has_left = client.is_gone && client.path.is_over();
      !has_left && (client.is_gone || !client.has_all(&oracle, seed, is_short))
    };
    if is_quiet && !clients.iter().any(owes) {
      break;
    }
    turns += 1;
    if turns == 2_000 {
      let owed: Vec<_> = clients.iter().filter(|client| owes(client)).collect();
      panic!("seed {seed}: it hangs: {owed:#?}");
    }
    advance(Duration::from_millis(5)).await;
  }

  // Nobody waits for anything any more, and so nobody has anything.
  for client in &mut clients {
    client.path.settle().await;
    if client.is_gone {
      seen.gone += 1;
      continue;
    }
    if let Talk::Http(asks) = &client.talk {
      let answered = asks.iter().take(client.bodies().0.len());
      seen.files += answered.filter(|ask| matches!(ask, Ask::File(_))).count();
    }
    if client.bodies().1 {
      seen.refused += 1;
      seen.behind += usize::from(!client.bodies().0.is_empty());
    } else {
      seen.whole += 1;
    }
  }
  assert_eq!(
    (pool.used(), pool.in_line()),
    (0, 0),
    "seed {seed}: memory was left out"
  );
  assert_eq!(grove.book().lives, 0, "seed {seed}: a call was left");
}

#[tokio::test(start_paused = true)]
async fn whatever_happens_each_client_has_its_answers() {
  // Another first number gives other runs: a nightly one names the day, and a failure its seed.
  let first = std::env::var("MORANDI_SIM_FROM").map_or(1, |first| first.parse().unwrap());
  let mut seen = Seen::default();
  for seed in first..first + 400 {
    run(seed, &mut seen).await;
  }
  let Seen {
    gone,
    refused,
    behind,
    waited,
    whole,
    files,
  } = seen;
  // What the first numbers throw is known. Others may throw less of one kind.
  assert!(
    first != 1
      || (gone > 20 && refused > 40 && behind > 5 && waited > 100 && whole > 300 && files > 50),
    "{gone} left, {refused} were refused, {behind} of them behind another, {waited} waited, {whole} have all, {files} files"
  );
}
