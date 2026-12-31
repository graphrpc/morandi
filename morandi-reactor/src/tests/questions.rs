//! What becomes of a question whose ticket is revoked before it is answered.

use core::{
  num::NonZeroU32,
  task::{Context, Poll, Waker},
  time::Duration,
};
use std::{
  net::{IpAddr, Ipv4Addr, SocketAddr},
  sync::Arc,
};

use agnostic_lite::tokio::TokioRuntime;
use graphql_http_proto::{Connection, Instant, Now, Options, Ticket};

use super::{
  office::{Auth, Office},
  post_with,
  schema::{TestApp, TestValue, schemas},
  site::{Client, Site, pass, settle},
};
use crate::{
  ConnectionId, Revoker,
  adapter::{Adapter, ForFiles},
  admission::{Admission, Admitted},
  conn::host::{Done, Host as _, answer},
  fields::by_handler::ByHandler,
  revoke::Row,
};

const CONNECTION: ConnectionId = ConnectionId::FIRST;
const PEER: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 1);

/// The clock of a machine that nothing here waits for.
const NOW: Now = Now {
  mono: Instant::from_duration(Duration::ZERO),
  unix: 1_700_000_000,
};

/// `query` of the client `name`.
fn asks(name: &str, query: &str) -> String {
  post_with(query, &format!("Authorization: {name}\r\n"))
}

/// A machine and its adapter, which nothing polls but the test.
struct Bench {
  machine: Connection<TestApp>,
  adapter: Adapter<TestApp, Office, ByHandler<TestApp, Office, TokioRuntime>, TokioRuntime>,
  office: Office,
  revoker: Revoker,
  _row: Row,
}

/// What the adapter has for the machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Has {
  Revoked(Ticket),
  Answer(Ticket),
  Broken,
  Nothing,
}

impl Bench {
  fn new(auth: Auth) -> Self {
    let options = crate::Options::new().resolve().unwrap();
    let machine = Connection::new(Arc::default(), schemas(), NOW);
    let Admitted::Serve(permit) = Arc::new(Admission::new(&options)).admit(PEER.ip()) else {
      panic!("there is no place");
    };
    let (running, _) = crate::running::running();
    let files = ForFiles {
      spool: None,
      place: Arc::new(permit),
      memory: crate::memory::Pool::new(u64::MAX),
      running: running.clone(),
      credit: NonZeroU32::MIN,
      copy_buffer: NonZeroU32::MIN,
    };
    let office = Office::default();
    office.book().auth = auth;
    let revoker = Revoker::new();
    let (row, revocations) = revoker.enter(CONNECTION);
    let handler = Arc::new(office.clone());
    Self {
      machine,
      adapter: Adapter::new(
        Arc::clone(&handler),
        ByHandler::new(handler, running),
        Some(CONNECTION),
        PEER,
        revocations,
        files,
      ),
      office,
      revoker,
      _row: row,
    }
  }

  /// The application is asked about a request of `name`, and answers if it will.
  async fn ask(&mut self, name: &str) -> Ticket {
    let request = asks(name, "{ hello }");
    let buffer = self.machine.read_buffer().expect("there is room");
    buffer[..request.len()].copy_from_slice(request.as_bytes());
    self.machine.handle_read(NOW, request.len());
    while let Some(action) = self.machine.poll_action() {
      self.adapter.act(action);
    }
    settle().await;
    let book = self.office.book();
    let asked = book.asked.last().expect("a question was asked");
    assert_eq!(asked.credential, name);
    asked.ticket
  }

  fn revoke(&self, ticket: Ticket) {
    self.revoker.revoke(CONNECTION, ticket, "withdrawn");
  }

  /// Takes what the adapter has next, and tells the machine.
  fn next(&mut self) -> Has {
    let mut cx = Context::from_waker(Waker::noop());
    let Poll::Ready(done) = self.adapter.poll_done(&mut cx) else {
      return Has::Nothing;
    };
    let has = match &done {
      Done::Revoked { ticket, .. } => Has::Revoked(*ticket),
      Done::Authenticated { ticket, .. } => Has::Answer(*ticket),
      Done::Broken { .. } => Has::Broken,
      _ => panic!("nothing else was asked for"),
    };
    answer(&mut self.machine, NOW, done);
    has
  }
}

#[tokio::test]
async fn an_answer_that_a_revocation_overtook_is_not_told() {
  for auth in [Auth::AtOnce, Auth::Panics] {
    for times in [1, 2] {
      let mut bench = Bench::new(auth.clone());
      // The answer, or that there is none, is in the channel by now.
      let ticket = bench.ask("a").await;
      for _ in 0..times {
        bench.revoke(ticket);
      }
      for _ in 0..times {
        assert_eq!(bench.next(), Has::Revoked(ticket));
      }
      assert_eq!(bench.next(), Has::Nothing);
    }
  }
}

#[tokio::test]
async fn an_answer_behind_a_revocation_is_not_told() {
  let mut bench = Bench::new(Auth::Held);
  let ticket = bench.ask("a").await;
  bench.revoke(ticket);
  // Both before the adapter looks.
  bench.office.answer("a", TestValue::Null);
  settle().await;
  assert_eq!(bench.next(), Has::Revoked(ticket));
  assert_eq!(bench.next(), Has::Nothing);
}

/// Does something when it is dropped.
struct Parting<F: Fn()>(F);

impl<F: Fn()> Drop for Parting<F> {
  fn drop(&mut self) {
    (self.0)();
  }
}

/// On another thread the application can withdraw a principal, and answer with it, when the adapter
/// has just looked for revocations. Here the revocation comes from what an earlier principal holds:
/// the adapter drops that between its look at the revocations and its look at the second answer.
#[tokio::test]
async fn a_revocation_between_two_looks() {
  for nth in [0, 1] {
    let mut bench = Bench::new(Auth::AtOnce);
    let (office, revoker) = (bench.office.clone(), bench.revoker.clone());
    bench.office.book().holds = Some(Arc::new(Parting(move || {
      let ticket = office.book().asked[nth].ticket;
      revoker.revoke(CONNECTION, ticket, "withdrawn");
    })));
    let first = bench.ask("a").await;
    bench.revoke(first);
    assert_eq!(bench.next(), Has::Revoked(first));
    let second = bench.ask("b").await;
    assert_eq!(bench.next(), Has::Revoked([first, second][nth]));
    // It was withdrawn, or another was.
    let expected = [Has::Answer(second), Has::Nothing][nth];
    assert_eq!(bench.next(), expected);
    assert_eq!(bench.next(), Has::Nothing);
  }
}

/// How many requests of `client` were answered with `status`.
fn answered(client: &Client, status: &str) -> usize {
  let text = client.text();
  text.matches(&format!("HTTP/1.1 {status}\r\n")).count()
}

#[tokio::test(start_paused = true)]
async fn a_revoked_question_ends_its_task() {
  let site = Site::with(Options::new());
  let client = site.enter();
  let names = ["a", "b", "c"];
  for (index, name) in names.into_iter().enumerate() {
    site.office.book().auth = Auth::Held;
    client.send(&asks(name, "{ hello }"));
    pass(5).await;
    assert!(site.office.is_waiting(name));
    let ticket = site.office.book().asked[index].ticket;
    site.revoker.revoke(CONNECTION, ticket, "withdrawn");
    pass(5).await;
    assert_eq!(answered(&client, "403 Forbidden"), index + 1);
    assert_eq!(site.office.book().dropped, names[..=index]);
  }
  site.office.book().auth = Auth::AtOnce;
  client.send(&asks("d", "{ hello }"));
  pass(5).await;
  assert_eq!(answered(&client, "200 OK"), 1);
  assert_eq!(site.closed(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_revoked_question_that_panics_costs_no_other_request() {
  let site = Site::with(Options::new());
  let client = site.enter();
  client.send(&asks("a", "{ whoami }"));
  pass(5).await;
  site.office.book().auth = Auth::RevokesAndPanics(site.revoker.clone());
  client.send(&asks("b", "{ whoami }"));
  pass(5).await;
  site.office.book().auth = Auth::AtOnce;
  client.send(&asks("c", "{ whoami }"));
  pass(5).await;
  assert_eq!(answered(&client, "403 Forbidden"), 1);
  assert_eq!(answered(&client, "200 OK"), 2);
  assert!(!client.text().contains(r#""whoami":"b""#));
  assert_eq!(site.closed(), 0);
}
