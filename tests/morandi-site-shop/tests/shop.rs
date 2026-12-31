//! The shop as a process of its own, and its text in the README.

use std::{
  io::{Read as _, Write as _},
  net::{SocketAddr, TcpListener, TcpStream},
  process::{Child, Command},
  sync::atomic::{AtomicBool, Ordering},
  thread::{scope, sleep},
  time::{Duration, Instant},
};

/// Ends the shop with the test, however that ends.
struct Runs(Child);

impl Drop for Runs {
  fn drop(&mut self) {
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

/// Says that it is told, also where the test fails.
struct Told<'a>(&'a AtomicBool);

impl Drop for Told<'_> {
  fn drop(&mut self) {
    self.0.store(true, Ordering::Relaxed);
  }
}

fn connect(address: SocketAddr) -> TcpStream {
  let begun = Instant::now();
  loop {
    match TcpStream::connect(address) {
      Ok(socket) => {
        let patience = Some(Duration::from_secs(20));
        socket.set_read_timeout(patience).unwrap();
        return socket;
      }
      Err(error) => assert!(begun.elapsed() < Duration::from_secs(20), "{error}"),
    }
    sleep(Duration::from_millis(5));
  }
}

/// Reads up to `text`.
fn until(socket: &mut TcpStream, text: &str) -> String {
  let mut all = String::new();
  let mut octet = [0];
  while !all.contains(text) {
    socket.read_exact(&mut octet).expect(&all);
    all.push(char::from(octet[0]));
  }
  all
}

fn request(kind: &str, fields: &str, body: &str) -> String {
  let length = body.len();
  format!(
    "POST /graphql HTTP/1.1\r\nHost: x\r\nContent-Type: {kind}\r\n{fields}\
     Content-Length: {length}\r\n\r\n{body}"
  )
}

#[test]
fn a_picture_is_set_and_somebody_hears_of_it() {
  let free = TcpListener::bind("127.0.0.1:0").unwrap();
  let address = free.local_addr().unwrap();
  drop(free);
  let mut shop = Command::new(env!("CARGO_BIN_EXE_morandi-site-shop"));
  let _runs = Runs(shop.env("ADDRESS", address.to_string()).spawn().unwrap());

  let mut listener = connect(address);
  let query =
    r#"{"query":"subscription { pictureChanged(product: \"tea\") { id pictureOctets } }"}"#;
  let fields = "Accept: text/event-stream\r\n";
  let subscribes = request("application/json", fields, query);
  listener.write_all(subscribes.as_bytes()).unwrap();
  until(&mut listener, "\r\n\r\n");

  let query = "mutation ($file: Upload!) { setPicture(product: \\\"tea\\\", file: $file) { id } }";
  let operations = format!(r#"{{"query":"{query}","variables":{{"file":null}}}}"#);
  let part = |name: &str, content: &str| {
    format!("--b\r\nContent-Disposition: form-data; name={name}\r\n\r\n{content}\r\n")
  };
  let body = [
    part("operations", &operations),
    part("map", r#"{"0":["variables.file"]}"#),
    part("0; filename=tea.png", "leaves"),
    "--b--\r\n".to_owned(),
  ]
  .concat();
  let set = |fields: &str, told: &str| {
    let fields = format!("GraphQL-Require-Preflight: 1\r\n{fields}");
    let mut client = connect(address);
    let sets = request("multipart/form-data; boundary=b", &fields, &body);
    client.write_all(sets.as_bytes()).unwrap();
    until(&mut client, told);
  };
  set("", "sign in to set a picture");
  // The head of the stream comes before its source is open. So a picture is set again and again, until
  // one is told.
  let is_told = AtomicBool::new(false);
  scope(|scope| {
    let told = Told(&is_told);
    scope.spawn(|| {
      while !is_told.load(Ordering::Relaxed) {
        set(
          "Authorization: Ada\r\n",
          r#"{"data":{"setPicture":{"id":"tea"}}}"#,
        );
        sleep(Duration::from_millis(5));
      }
    });
    let event = r#"{"data":{"pictureChanged":{"id":"tea","pictureOctets":6}}}"#;
    until(&mut listener, event);
    drop(told);
  });
  let mut client = connect(address);

  let query = r#"{"query":"{ product(id: \"tea\") { pictureOctets } }"}"#;
  let asks = request("application/json", "", query);
  client.write_all(asks.as_bytes()).unwrap();
  until(&mut client, r#"{"data":{"product":{"pictureOctets":6}}}"#);
}

/// What a reader copies is what runs here.
#[test]
fn the_readme_shows_this_shop() {
  let readme = include_str!("../../../morandi-reactor/README.md");
  for text in [
    include_str!("../schema/shop.graphql"),
    include_str!("../build.rs"),
    include_str!("../src/main.rs"),
  ] {
    assert!(
      readme.contains(&format!("\n{text}```\n")),
      "not there: {text}"
    );
  }
}
