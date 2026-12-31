//! A client that blocks its thread, so that it is the same for every runtime of the server.

use std::{
  io::{Read as _, Write as _},
  net::{SocketAddr, TcpStream},
  time::Duration,
};

/// How long it waits for anything.
const PATIENCE: Duration = Duration::from_secs(20);

pub struct Client {
  socket: TcpStream,
  /// What came and was not taken.
  buffer: Vec<u8>,
}

/// One response, with its head.
#[derive(Debug)]
pub struct Reply {
  pub head: String,
  pub body: String,
}

impl Client {
  pub fn to(address: SocketAddr) -> Self {
    let socket = TcpStream::connect(address).unwrap();
    socket.set_nodelay(true).unwrap();
    socket.set_read_timeout(Some(PATIENCE)).unwrap();
    Self {
      socket,
      buffer: Vec::new(),
    }
  }

  pub fn send(&mut self, octets: impl AsRef<[u8]>) {
    self.socket.write_all(octets.as_ref()).unwrap();
  }

  /// Everything up to the end of `text`, which it waits for.
  pub fn until(&mut self, text: &str) -> String {
    let at = loop {
      let mut found = self.buffer.windows(text.len());
      if let Some(at) = found.position(|some| some == text.as_bytes()) {
        break at + text.len();
      }
      self.read();
    };
    String::from_utf8(self.buffer.drain(..at).collect()).unwrap()
  }

  fn take(&mut self, count: usize) -> Vec<u8> {
    while self.buffer.len() < count {
      self.read();
    }
    self.buffer.drain(..count).collect()
  }

  fn read(&mut self) {
    let mut some = [0; 4_096];
    let read = self.socket.read(&mut some).unwrap();
    let so_far = String::from_utf8_lossy(&self.buffer);
    assert!(read > 0, "the server closed behind {so_far:?}");
    self.buffer.extend_from_slice(&some[..read]);
  }

  /// A response whose length is stated.
  pub fn reply(&mut self) -> Reply {
    let head = self.until("\r\n\r\n");
    let length = head
      .split("Content-Length: ")
      .nth(1)
      .unwrap_or_else(|| panic!("no length in {head}"));
    let length = length.lines().next().unwrap().parse().unwrap();
    let body = String::from_utf8(self.take(length)).unwrap();
    Reply { head, body }
  }

  /// All that still comes, until the server closes or resets.
  pub fn rest(&mut self) -> String {
    let mut some = [0; 4_096];
    while let Ok(read @ 1..) = self.socket.read(&mut some) {
      self.buffer.extend_from_slice(&some[..read]);
    }
    String::from_utf8(std::mem::take(&mut self.buffer)).unwrap()
  }

  /// Asks for `query`, and gives the body of the answer.
  pub fn ask(&mut self, query: &str) -> String {
    self.send(post(query, ""));
    self.reply().body
  }

  /// A WebSocket whose operations can begin.
  pub fn socket(address: SocketAddr) -> Self {
    Self::socket_with(address, "")
  }

  /// The same with more `fields` in its request, each of which ends its line.
  pub fn socket_with(address: SocketAddr, fields: &str) -> Self {
    let mut client = Self::to(address);
    client.send(format!(
      "GET /graphql HTTP/1.1\r\nHost: x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
       Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
       Sec-WebSocket-Protocol: graphql-transport-ws\r\n{fields}\r\n",
    ));
    assert!(client.until("\r\n\r\n").starts_with("HTTP/1.1 101 "));
    client.send(message(r#"{"type":"connection_init"}"#));
    assert_eq!(client.message(), r#"{"type":"connection_ack"}"#);
    client
  }

  /// The next text of the server.
  pub fn message(&mut self) -> String {
    loop {
      let head = self.take(2);
      let length = match head[1] {
        126 => {
          let length = self.take(2);
          usize::from(u16::from_be_bytes([length[0], length[1]]))
        }
        length => usize::from(length),
      };
      let payload = self.take(length);
      // Its pings are nobody's here.
      if head[0] == 0x81 {
        return String::from_utf8(payload).unwrap();
      }
    }
  }
}

/// A JSON text for `text`.
fn quoted(text: &str) -> String {
  let text = text.replace('\\', "\\\\").replace('"', "\\\"");
  format!("\"{}\"", text.replace('\n', "\\n"))
}

/// A request for `query`, with more `fields`, each of which ends its line.
pub fn post(query: &str, fields: &str) -> String {
  post_with(query, "{}", fields)
}

/// The same with `variables`.
pub fn post_with(query: &str, variables: &str, fields: &str) -> String {
  let query = quoted(query);
  let body = format!(r#"{{"query":{query},"variables":{variables}}}"#);
  format!(
    "POST /graphql HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n{fields}\
     Content-Length: {}\r\n\r\n{body}",
    body.len()
  )
}

/// A request that brings `files`, each for the place in its variables that stands beside it.
pub fn form(query: &str, variables: &str, files: &[(&str, &str)]) -> Vec<u8> {
  let part = |name: &str, more: &str, content: &str| {
    format!("--b\r\nContent-Disposition: form-data; name=\"{name}\"{more}\r\n\r\n{content}\r\n")
  };
  let query = quoted(query);
  let operations = format!(r#"{{"query":{query},"variables":{variables}}}"#);
  let places: Vec<_> = files
    .iter()
    .enumerate()
    .map(|(at, (place, _))| format!(r#""{at}":["variables.{place}"]"#))
    .collect();
  let mut body = part("operations", "", &operations);
  body += &part("map", "", &format!("{{{}}}", places.join(",")));
  for (at, (_, content)) in files.iter().enumerate() {
    let name = format!("; filename=\"{at}.txt\"");
    body += &part(&at.to_string(), &name, content);
  }
  body += "--b--\r\n";
  let head = format!(
    "POST /graphql HTTP/1.1\r\nHost: x\r\nContent-Type: multipart/form-data; boundary=b\r\n\
     GraphQL-Require-Preflight: 1\r\nContent-Length: {}\r\n\r\n",
    body.len()
  );
  (head + &body).into_bytes()
}

/// One message of a WebSocket's client, whose mask changes nothing.
pub fn message(text: &str) -> Vec<u8> {
  let mut octets = vec![0x81];
  match u8::try_from(text.len()) {
    Ok(length @ 0..=125) => octets.push(0x80 | length),
    _ => {
      octets.push(0x80 | 126);
      octets.extend(u16::try_from(text.len()).unwrap().to_be_bytes());
    }
  }
  octets.extend([0; 4]);
  octets.extend(text.as_bytes());
  octets
}

/// Asks for `query` on a WebSocket, under `id`.
pub fn subscribe(id: &str, query: &str) -> Vec<u8> {
  let query = quoted(query);
  let payload = format!(r#"{{"query":{query}}}"#);
  message(&format!(
    r#"{{"id":"{id}","type":"subscribe","payload":{payload}}}"#
  ))
}
