//! A program behind the server, over real sockets: each row on tokio and on smol.

mod bombs;
mod client;
mod shop;

use std::{
  net::{SocketAddr, TcpListener},
  num::{NonZeroU32, NonZeroU64},
  sync::atomic::Ordering,
  thread,
  time::{Duration, Instant},
};

use morandi_reactor::{
  MemoryUse, Options, OptionsError,
  graphql_http_proto::{self, RoutePath},
  resolver::{self, Server, Site},
  shutdown,
};

use morandi_resolver::graphql::{CostPolicy, Limits};

use client::{Client, Reply, form, message, post, post_with, subscribe};
use shop::{Shop, program};

#[derive(Clone, Copy)]
enum On {
  Tokio,
  Smol,
}

/// Runs `clients` against a server under `options`, which is then stopped, with what they left.
fn serves(on: On, options: Options, clients: impl FnOnce(SocketAddr, &Shop, &MemoryUse)) {
  let shop = Shop::default();
  let server = resolver::server(program(shop.clone()), options).unwrap();
  runs(on, server, |address, memory| {
    clients(address, &shop, memory)
  });
}

fn runs<S: Site, T>(
  on: On,
  server: Server<S>,
  clients: impl FnOnce(SocketAddr, &MemoryUse) -> T,
) -> T {
  let memory = server.memory();
  let listener = TcpListener::bind("127.0.0.1:0").unwrap();
  listener.set_nonblocking(true).unwrap();
  let address = listener.local_addr().unwrap();
  let (trigger, stopped) = shutdown();
  let serves = thread::spawn(move || match on {
    On::Tokio => {
      let runtime = tokio::runtime::Runtime::new().unwrap();
      runtime.block_on(async {
        let listener = tokio::net::TcpListener::from_std(listener).unwrap();
        let listener = morandi_reactor::agnostic_net::tokio::TcpListener::from(listener);
        server.serve(listener, stopped).await
      })
    }
    On::Smol => smol::block_on(async {
      let listener = smol::net::TcpListener::try_from(listener).unwrap();
      let listener = morandi_reactor::agnostic_net::smol::TcpListener::from(listener);
      server.serve(listener, stopped).await
    }),
  });
  let left = clients(address, &memory);
  trigger.trigger(Duration::ZERO);
  serves.join().unwrap().unwrap();
  assert_eq!((memory.used(), memory.waiting()), (0, 0));
  left
}

fn plain(on: On, clients: impl FnOnce(SocketAddr, &Shop)) {
  serves(on, Options::new(), |address, shop, _| {
    clients(address, shop)
  });
}

/// Waits until `is_so`.
fn waits_until(what: &str, is_so: impl Fn() -> bool) {
  let begun = Instant::now();
  while !is_so() {
    assert!(begun.elapsed() < Duration::from_secs(20), "never: {what}");
    thread::sleep(Duration::from_millis(2));
  }
}

macro_rules! on_each {
  ($($row:ident),+ $(,)?) => {
    mod on_tokio {
      $(#[test] fn $row() { super::$row(super::On::Tokio); })+
    }
    mod on_smol {
      $(#[test] fn $row() { super::$row(super::On::Smol); })+
    }
  };
}

on_each! {
  a_level_is_one_call,
  who_asks_is_lent_to_each_resolver,
  who_was_let_in_can_be_sent_away,
  a_program_keeps_its_limits,
  a_file_is_an_argument,
  what_is_no_file_is_refused,
  a_cookie_is_set_over_http_alone,
  events_come_as_a_stream_and_over_a_socket,
  a_client_that_goes_away_ends_its_query,
  a_client_that_goes_away_ends_its_subscription,
  a_mutation_that_has_begun_outlives_its_client,
  a_thread_that_blocks_holds_the_place_of_its_client,
  one_client_has_so_many_threads,
  a_source_that_is_given_up_lets_go,
  a_panic_costs_its_client_alone,
  a_site_may_go_with_a_task_that_panics,
  a_socket_has_so_many_operations,
  a_file_is_served_to_who_may_have_it,
  a_wait_for_memory_is_told,
}

fn a_level_is_one_call(on: On) {
  plain(on, |address, shop| {
    let mut client = Client::to(address);
    let body = client.ask("{ products { id reviews(first: 1) { stars } weight } }");
    let product = |id: i32| {
      let weight = id * 100;
      format!(r#"{{"id":"{id}","reviews":[{{"stars":{id}}}],"weight":{weight}}}"#)
    };
    let products = [product(1), product(2)].join(",");
    assert_eq!(body, format!(r#"{{"data":{{"products":[{products}]}}}}"#));
    assert!(shop.has_noted("reviews of 2") && shop.has_noted("weight of 2"));
    // The connection goes on.
    assert!(client.ask("{ prices }").contains("prices"));
  });
}

fn who_asks_is_lent_to_each_resolver(on: On) {
  plain(on, |address, _| {
    let mut client = Client::to(address);
    client.send(post("{ who }", "Authorization: Ada\r\n"));
    assert_eq!(client.reply().body, r#"{"data":{"who":"Ada"}}"#);
    client.send(post("{ who }", "Authorization: Bearer nobody\r\n"));
    let refused = client.reply().head;
    assert!(refused.starts_with("HTTP/1.1 403 "), "{refused}");
  });
}

fn who_was_let_in_can_be_sent_away(on: On) {
  let shop = Shop::default();
  let server = resolver::server(program(shop.clone()), Options::new()).unwrap();
  let revoker = server.revoker();
  runs(on, server, |address, _| {
    let mut client = Client::to(address);
    client.send(post("{ who }", "Authorization: Bearer old\r\n"));
    let expired = client.reply().head;
    assert!(expired.starts_with("HTTP/1.1 401 "), "{expired}");

    let mut socket = Client::socket(address);
    socket.send(subscribe("1", "subscription { waits }"));
    shop.sees("a source waits");
    let (connection, ticket) = shop.asked();
    revoker.revoke(connection, ticket, "withdrawn");
    shop.sees("a source is gone");
  });
}

fn a_program_keeps_its_limits(on: On) {
  let flat = CostPolicy::new().with_max_depth(NonZeroU32::MIN);
  let narrow = Limits::new().with_max_selection_visits(NonZeroU32::MIN);
  let query = "{ products { id } }";
  for limited in [
    program(Shop::default()).with_cost(flat),
    program(Shop::default()).with_limits(narrow),
  ] {
    let server = resolver::server(limited, Options::new()).unwrap();
    runs(on, server, |address, _| {
      let refused = Client::to(address).ask(query);
      assert!(refused.contains("\"errors\":["), "{refused}");
      assert!(!refused.contains("\"id\""), "{refused}");
    });
  }
}

const STORE: &str = "mutation ($files: [Upload!]!) { store(files: $files) }";

fn a_file_is_an_argument(on: On) {
  plain(on, |address, shop| {
    let mut client = Client::to(address);
    let files = [("files.0", "four"), ("files.1", "sixsix")];
    client.send(form(STORE, r#"{"files":[null,null]}"#, &files));
    assert_eq!(client.reply().body, r#"{"data":{"store":[4,6]}}"#);
    // Whom the room on the disk is shared by, the application says.
    shop.sees("a visitor is of 127.0.0.1");

    // In an input object, all of which is a variable, or its file alone.
    let query = "mutation ($of: Picture!) { picture(of: $of) }";
    let variables = r#"{"of":{"name":"tea","file":null}}"#;
    client.send(form(query, variables, &[("of.file", "leaves")]));
    assert_eq!(client.reply().body, r#"{"data":{"picture":"tea: leaves"}}"#);
    let query = r#"mutation ($file: Upload!) { picture(of: { name: "pot", file: $file }) }"#;
    client.send(form(query, r#"{"file":null}"#, &[("file", "clay")]));
    assert_eq!(client.reply().body, r#"{"data":{"picture":"pot: clay"}}"#);
  });
}

fn what_is_no_file_is_refused(on: On) {
  plain(on, |address, _| {
    let mut client = Client::to(address);
    let literal = client.ask(r#"mutation { store(files: ["a text"]) }"#);
    assert!(literal.contains("expected a file"), "{literal}");
    client.send(post_with(STORE, r#"{"files":[1]}"#, ""));
    let variable = client.reply().body;
    assert!(variable.contains("expected a file"), "{variable}");
  });
}

fn a_cookie_is_set_over_http_alone(on: On) {
  plain(on, |address, _| {
    let query = r#"mutation { login(name: "Ada") }"#;
    let mut client = Client::to(address);
    let Reply { head, body } = {
      client.send(post(query, ""));
      client.reply()
    };
    assert_eq!(body, r#"{"data":{"login":"Ada"}}"#);
    assert!(head.contains("Set-Cookie: visitor=Ada\r\n"), "{head}");

    client.send(post(query, "Accept: text/event-stream\r\n"));
    let events = client.until("0\r\n\r\n");
    assert!(events.contains("sign in with a plain request"), "{events}");

    let mut socket = Client::socket(address);
    socket.send(subscribe("1", query));
    let next = socket.message();
    assert!(next.contains("sign in with a plain request"), "{next}");
  });
}

fn events_come_as_a_stream_and_over_a_socket(on: On) {
  plain(on, |address, _| {
    let query = "subscription { ticks(to: 3) }";
    let event = |at: i32| format!(r#"{{"data":{{"ticks":{at}}}}}"#);
    let mut client = Client::to(address);
    client.send(post(query, "Accept: text/event-stream\r\n"));
    let events = client.until("0\r\n\r\n");
    let data = events
      .lines()
      .filter_map(|line| line.strip_prefix("data: "));
    let data: Vec<_> = data.take(3).collect();
    assert_eq!(data, [event(1), event(2), event(3)], "{events}");
    assert!(events.contains("event: complete"), "{events}");

    let mut socket = Client::socket(address);
    socket.send(subscribe("a", query));
    for at in 1..=3 {
      let payload = event(at);
      let next = format!(r#"{{"id":"a","type":"next","payload":{payload}}}"#);
      assert_eq!(socket.message(), next);
    }
    assert_eq!(socket.message(), r#"{"id":"a","type":"complete"}"#);
  });
}

/// Over HTTP a client that has closed its socket cannot be told from one that has closed its side and
/// still reads, which has 30 s for that. Here it has none, so that the row need not wait.
fn a_client_that_goes_away_ends_its_query(on: On) {
  let at_once = graphql_http_proto::Options::new().with_abandoned_timeout(Duration::ZERO);
  let options = Options::new().with_machine(at_once);
  serves(on, options, |address, shop, _| {
    let mut client = Client::to(address);
    client.send(post("{ waits }", ""));
    shop.sees("a query waits");
    drop(client);
    shop.sees("a query is gone");

    // One operation of a socket goes, and the next one is served.
    let mut socket = Client::socket(address);
    socket.send(subscribe("1", "{ waits }"));
    shop.sees("a query waits");
    socket.send(message(r#"{"id":"1","type":"complete"}"#));
    shop.sees("a query is gone");
    socket.send(subscribe("2", "{ who }"));
    assert!(socket.message().contains(r#""who":"a visitor""#));
    assert!(!shop.has_noted("a query goes on"));
  });
}

fn a_client_that_goes_away_ends_its_subscription(on: On) {
  plain(on, |address, shop| {
    let mut client = Client::to(address);
    let query = "subscription { waits }";
    client.send(post(query, "Accept: text/event-stream\r\n"));
    shop.sees("a source waits");
    drop(client);
    shop.sees("a source is gone");

    let mut socket = Client::socket(address);
    socket.send(subscribe("1", query));
    shop.sees("a source waits");
    drop(socket);
    shop.sees("a source is gone");
  });
}

fn a_mutation_that_has_begun_outlives_its_client(on: On) {
  plain(on, |address, shop| {
    let query = "mutation { waits again: waits }";
    let mut socket = Client::socket(address);
    socket.send(subscribe("1", query));
    shop.sees("a mutation waits");
    drop(socket);
    shop.opens("a mutation");
    shop.sees("a mutation goes on");
    shop.sees("a mutation waits");
    shop.opens("a mutation");
    shop.sees("a mutation goes on");

    let mut client = Client::to(address);
    client.send(post(query, ""));
    shop.sees("a mutation waits");
    drop(client);
    shop.opens("a mutation");
    shop.sees("a mutation goes on");
    shop.sees("a mutation waits");
    shop.opens("a mutation");
    shop.sees("a mutation goes on");
  });
}

/// Nobody can end such a call, so whoever leaves it behind and comes again finds the place taken.
fn a_thread_that_blocks_holds_the_place_of_its_client(on: On) {
  let options = Options::new().with_max_connections(NonZeroU32::MIN);
  serves(on, options, |address, shop, _| {
    let mut socket = Client::socket(address);
    socket.send(subscribe("1", "{ blocks }"));
    shop.sees("a thread waits");
    drop(socket);
    shop.sees("a connection is over");
    let ask = post("{ who }", "Connection: close\r\n");
    let mut client = Client::to(address);
    client.send(&ask);
    assert!(client.reply().head.starts_with("HTTP/1.1 503 "));
    shop.opens("a thread");
    waits_until("the place is free", || {
      let mut client = Client::to(address);
      client.send(&ask);
      client.reply().head.starts_with("HTTP/1.1 200 ")
    });
  });
}

/// One request can ask for any number of calls that block. All are answered, a few at a time, so that
/// other clients have threads too.
fn one_client_has_so_many_threads(on: On) {
  let three = NonZeroU32::new(3).unwrap();
  for (options, at_most) in [
    (Options::new(), 16),
    (Options::new().with_max_blocking_calls(three), 3),
  ] {
    serves(on, options, |address, shop, _| {
      let many: String = (0..300).map(|at| format!("n{at}: naps ")).collect();
      let answer = Client::to(address).ask(&format!("{{ {many} }}"));
      assert_eq!(answer.matches(":7").count(), 300, "{answer}");
      let most = shop.most_naps();
      assert!((2..=at_most).contains(&most), "{most} at once");
    });
  }
}

/// Two sources, and one thread for them. The ebb has it, and waits for something that the flood holds,
/// whose next event waits for the thread. So whoever gives the flood up lets the ebb go on: by its
/// `complete`, or by leaving altogether.
fn a_source_that_is_given_up_lets_go(on: On) {
  let options = || Options::new().with_max_blocking_sources(NonZeroU32::MIN);
  for leaves in [false, true] {
    serves(on, options(), |address, shop, _| {
      let mut socket = Client::socket(address);
      socket.send(subscribe("flood", "subscription { flood }"));
      assert!(socket.message().contains(r#""flood":0"#));
      socket.send(subscribe("ebb", "subscription { ebb }"));
      shop.sees("the ebb waits");
      if leaves {
        drop(socket);
      } else {
        socket.send(message(r#"{"id":"flood","type":"complete"}"#));
        while socket.message() != r#"{"id":"ebb","type":"complete"}"# {}
      }
      shop.sees("the ebb is over");
    });
  }
}

/// Neither a panic of who asks, or of what opens a file, nor another one as that is dropped, costs more
/// than the client whose it is.
fn a_panic_costs_its_client_alone(on: On) {
  let prefix = RoutePath::new("/files").unwrap();
  let machine = graphql_http_proto::Options::new().with_download_prefix(prefix);
  let options = Options::new()
    .with_machine(machine)
    .with_memory_max(NonZeroU64::new(65_536).unwrap());
  let server = resolver::server(bombs::program(), options).unwrap();
  runs(on, server, |address, memory| {
    for who in ["bomb", "fuse"] {
      let mut client = Client::to(address);
      client.send(post("{ one }", &format!("Authorization: {who}\r\n")));
      assert_eq!(client.rest(), "", "{who}");
      assert_eq!(Client::to(address).ask("{ one }"), r#"{"data":{"one":1}}"#);
    }
    let mut client = Client::to(address);
    client.send("GET /files/a.txt HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(client.reply().head.starts_with("HTTP/1.1 500 "));
    assert_eq!(client.ask("{ one }"), r#"{"data":{"one":1}}"#);

    // The connection itself panics, and has the context of its socket, which does so as it goes.
    let mut socket = Client::socket_with(address, "Authorization: armed\r\n");
    let whole = post(&format!("{{ one #{}\n}}", "x".repeat(60_000)), "");
    let (some, rest) = whole.split_at(whole.len() - 9);
    client.send(some);
    waits_until("the request is held", || memory.used() > 60_000);
    let before = bombs::WAITS.load(Ordering::Relaxed);
    socket.send(&subscribe("1", "{ one }")[..9]);
    waits_until("the socket waits", || {
      bombs::WAITS.load(Ordering::Relaxed) > before
    });
    client.send(rest);
    assert_eq!(client.reply().body, r#"{"data":{"one":1}}"#);
  });
}

/// The server has stopped while somebody is asked who he is, so that task has the last of the site. It
/// panics then, and the site does as it goes.
fn a_site_may_go_with_a_task_that_panics(on: On) {
  let (last, asks, goes_on) = bombs::last();
  let server = resolver::server(last, Options::new()).unwrap();
  let lets = runs(on, server, |address, _| {
    let mut client = Client::to(address);
    client.send(post("{ one }", ""));
    asks.recv_timeout(Duration::from_secs(20)).unwrap();
    thread::spawn(move || {
      // Until the server has let go of all that it can.
      thread::sleep(Duration::from_millis(200));
      goes_on.send(()).unwrap();
    })
  });
  lets.join().unwrap();
}

fn a_socket_has_so_many_operations(on: On) {
  let one = program(Shop::default()).with_subscriptions_per_socket(NonZeroU32::MIN);
  let server = resolver::server(one, Options::new()).unwrap();
  runs(on, server, |address, _| {
    let mut socket = Client::socket(address);
    socket.send(subscribe("1", "subscription { waits }"));
    socket.send(subscribe("2", "{ who }"));
    let refused = socket.message();
    assert!(refused.contains("too many operations"), "{refused}");
  });
}

fn a_file_is_served_to_who_may_have_it(on: On) {
  let prefix = RoutePath::new("/files").unwrap();
  let machine = graphql_http_proto::Options::new().with_download_prefix(prefix);
  let options = Options::new().with_machine(machine);
  serves(on, options, |address, shop, _| {
    let mut client = Client::to(address);
    let link = "/files/a.txt?signed=secret";
    client.send(format!(
      "GET {link} HTTP/1.1\r\nHost: x\r\nAuthorization: Ada\r\n\r\n"
    ));
    let Reply { head, body } = client.reply();
    assert!(head.contains("Content-Type: text/plain\r\n"), "{head}");
    assert_eq!(body, "hello");
    shop.sees("Ada opens a.txt?signed=secret");
    client.send("GET /files/b.txt HTTP/1.1\r\nHost: x\r\n\r\n");
    assert!(client.reply().head.starts_with("HTTP/1.1 404 "));
  });
}

fn a_wait_for_memory_is_told(on: On) {
  let max = 65_536;
  let options = Options::new().with_memory_max(NonZeroU64::new(max).unwrap());
  serves(on, options, |address, shop, memory| {
    assert_eq!((memory.used(), memory.max()), (0, max));
    let mut socket = Client::socket(address);
    waits_until("nothing is held", || memory.used() == 0);

    // A request that has begun takes nearly all.
    let whole = post(&format!("{{ who #{}\n}}", "x".repeat(60_000)), "");
    let (some, rest) = whole.split_at(whole.len() - 9);
    let mut client = Client::to(address);
    client.send(some);
    waits_until("the request is held", || memory.used() > 60_000);

    let ask = subscribe("1", "{ who }");
    socket.send(&ask[..9]);
    shop.sees("somebody waits for memory");
    waits_until("it stands in the line", || memory.waiting() == 1);
    socket.send(&ask[9..]);

    client.send(rest);
    assert_eq!(client.reply().body, r#"{"data":{"who":"a visitor"}}"#);
    assert!(socket.message().contains(r#""who":"a visitor""#));
    waits_until("all is given back", || memory.used() == 0);
  });
}

/// An address that nobody has at this moment.
fn free_address() -> SocketAddr {
  let listener = TcpListener::bind("127.0.0.1:0").unwrap();
  listener.local_addr().unwrap()
}

#[test]
fn an_address_is_enough() {
  for on in [On::Tokio, On::Smol] {
    let address = free_address();
    let (trigger, stopped) = shutdown();
    let server = resolver::server(program(Shop::default()), Options::new()).unwrap();
    let at = address.to_string();
    let serves = thread::spawn(move || match on {
      On::Tokio => {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(server.serve_tokio(&*at, stopped))
      }
      On::Smol => smol::block_on(server.serve_smol(&*at, stopped)),
    });
    let connects = || std::net::TcpStream::connect(address).is_ok();
    waits_until("it listens", connects);
    let answer = Client::to(address).ask("{ who }");
    assert_eq!(answer, r#"{"data":{"who":"a visitor"}}"#);
    trigger.trigger(Duration::from_secs(5));
    serves.join().unwrap().unwrap();
  }

  let taken = TcpListener::bind("127.0.0.1:0").unwrap();
  let (_trigger, stopped) = shutdown();
  let server = resolver::server(program(Shop::default()), Options::new()).unwrap();
  let refused = smol::block_on(server.serve_smol(taken.local_addr().unwrap(), stopped));
  let refused = refused.unwrap_err().kind();
  assert_eq!(refused, std::io::ErrorKind::AddrInUse);
}

/// Whoever has one address of an IPv6 network has all of them, and an IPv4 client is one at a listener
/// for both families too.
#[test]
fn a_client_shares_as_its_connections_are_counted() {
  let key = |address: &str| {
    let address: std::net::IpAddr = address.parse().unwrap();
    shop::Plain.share_key(&(), SocketAddr::new(address, 1))
  };
  assert_eq!(key("2001:db8:1:2::1"), key("2001:db8:1:2:ffff::9"));
  assert_ne!(key("2001:db8:1:2::1"), key("2001:db8:1:3::1"));
  assert_eq!(key("192.0.2.1"), key("::ffff:192.0.2.1"));
  assert_ne!(key("::ffff:192.0.2.1"), key("::ffff:192.0.2.2"));
}

#[test]
fn options_that_cannot_be_served_are_refused() {
  let options = Options::new().with_memory_max(NonZeroU64::MIN);
  let refused = resolver::server(program(Shop::default()), options);
  assert_eq!(refused.err(), Some(OptionsError::MemoryBelowBuffer));
}
