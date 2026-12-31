//! The JSON a response carries, written whole before any of it is sent.

use core::{fmt, num::NonZeroU32};
use std::{collections::VecDeque, string::String, vec::Vec};

use morandi_proto::json::{Elements, Error, Json, Members, Value};

/// The most memory a connection keeps between two results.
const KEPT: usize = 16_384;

/// Where a result is written, up to the length a response may have. A result that is refused
/// halfway can still be answered with another status, since none of it was sent.
pub(crate) struct Scratch {
  octets: Vec<u8>,
  /// Where in `octets` the result begins. What stands before it does not count against `most`.
  start: usize,
  most: usize,
  /// A write would have passed `most`, and is not there.
  over: bool,
}

/// How writing one result went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Written {
  /// All of it is there.
  Whole,
  /// It is longer than a response may be.
  TooLarge,
  /// It has no JSON form, as a `Float` that is not finite has none, or no room was left for it.
  Unwritable,
}

impl Scratch {
  pub(crate) fn new(most: NonZeroU32) -> Self {
    Self {
      octets: Vec::new(),
      start: 0,
      most: usize::try_from(most.get()).unwrap_or(usize::MAX),
      over: false,
    }
  }

  /// Maximum number of response body octets permitted in a single result.
  pub(crate) const fn max_bytes(&self) -> usize {
    self.most
  }

  /// Writes one result with `write`, in place of what was here.
  pub(crate) fn fill(&mut self, write: impl FnOnce(&mut Self) -> Result<(), Error>) -> Written {
    self.fill_in(None, write)
  }

  /// The same, as the payload of `message` where there is one.
  pub(crate) fn fill_in(
    &mut self,
    message: Option<Message<'_>>,
    write: impl FnOnce(&mut Self) -> Result<(), Error>,
  ) -> Written {
    self.octets.clear();
    if let Some(message) = message {
      self.octets.extend_from_slice(message.head().as_bytes());
    }
    self.start = self.octets.len();
    self.over = false;
    match write(self) {
      // Whoever wrote may not have looked. A shorter piece can stand behind the one that is missing.
      _ if self.over => {
        self.discard();
        Written::TooLarge
      }
      Ok(()) => {
        match message {
          Some(Message::Error(_)) => {
            take_list(&mut self.octets, self.start);
            self.octets.push(b'}');
          }
          Some(Message::Next(_)) => self.octets.push(b'}'),
          None => {}
        }
        Written::Whole
      }
      Err(_) => {
        self.discard();
        Written::Unwritable
      }
    }
  }

  /// Takes what was written, until [`put_back`](Self::put_back).
  pub(crate) fn take(&mut self) -> Vec<u8> {
    core::mem::take(&mut self.octets)
  }

  /// Keeps the memory of `octets` for the next result, or a little of it after a large one.
  pub(crate) fn put_back(&mut self, mut octets: Vec<u8>) {
    octets.clear();
    octets.shrink_to(KEPT);
    self.octets = octets;
  }

  /// Keeps no memory for the next result.
  pub(crate) fn release(&mut self) {
    self.octets = Vec::new();
  }

  /// Clears and shrinks the scratch buffer in place when an output is discarded.
  pub(crate) fn discard(&mut self) {
    self.octets.clear();
    self.octets.shrink_to(KEPT);
  }

  pub(crate) fn capacity(&self) -> usize {
    self.octets.capacity()
  }
}

impl fmt::Write for Scratch {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    let written = self.octets.len().saturating_sub(self.start);
    if s.len() > self.most.saturating_sub(written) {
      self.over = true;
      return Err(fmt::Error);
    }
    self.octets.extend_from_slice(s.as_bytes());
    Ok(())
  }
}

/// Said in the place of a result that is longer than a response may be.
pub(crate) const RESPONSE_TOO_LARGE: &str = "response too large";
/// Said in the place of a result that has no JSON form.
pub(crate) const RESPONSE_UNWRITABLE: &str = "response could not be written";

/// `{"errors":[{"message":…}]}`: what this server itself has to say about a request before
/// execution, in the shape of any other request error.
pub(crate) fn message(text: &str) -> Vec<u8> {
  let mut out = String::new();
  // A `String` refuses no write, and a text has a JSON form.
  let _ = write_message(&mut out, text);
  out.into_bytes()
}

/// `{"data":null,"errors":[{"message":…}]}`: what this server writes in the place of a result
/// that execution has already made, so a client does not take the absence of `data` to mean that
/// nothing ran.
pub(crate) fn execution_message(text: &str) -> Vec<u8> {
  let mut out = String::new();
  // A `String` refuses no write, and a text has a JSON form.
  let _ = write_execution_message(&mut out, text);
  out.into_bytes()
}

/// A message of graphql-transport-ws that carries a result, by the client's id for the operation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Message<'a> {
  /// Its payload is the result as it is.
  Next(&'a str),
  /// Its payload is the list of the result's errors.
  Error(&'a str),
}

impl Message<'_> {
  /// The message up to its payload.
  fn head(self) -> String {
    let (id, kind) = match self {
      Self::Next(id) => (id, "next"),
      Self::Error(id) => (id, "error"),
    };
    let mut out = String::new();
    let _ = write_head(&mut out, id, kind);
    out
  }
}

fn write_head(out: &mut String, id: &str, kind: &str) -> Result<(), Error> {
  let mut json = Json::new(out);
  let mut message = json.object()?;
  message.key("id")?.string(id)?;
  message.key("type")?.string(kind)?;
  message.key("payload")?;
  Ok(())
}

/// What stands before the list in a result that is nothing but errors.
const ERRORS: &[u8] = b"{\"errors\":";

/// Leaves of the result at `start`, `{"errors":[…]}`, the list alone. A result of errors has no
/// other member here, since none of its writers gives it `extensions`.
fn take_list(octets: &mut Vec<u8>, start: usize) {
  let is_errors = octets
    .get(start..)
    .is_some_and(|result| result.starts_with(ERRORS) && result.ends_with(b"]}"));
  if is_errors {
    octets.pop();
    octets.drain(start..start.saturating_add(ERRORS.len()));
  }
}

/// The `error` message that says `text` of the operation `id`.
#[cfg(all(test, feature = "std"))]
pub(crate) fn error(id: &str, text: &str) -> Vec<u8> {
  let mut out = Message::Error(id).head().into_bytes();
  let start = out.len();
  out.extend_from_slice(&message(text));
  take_list(&mut out, start);
  out.push(b'}');
  out
}

/// The message that says the operation `id` has no more to give.
pub(crate) fn complete(id: &str) -> Vec<u8> {
  let mut out = String::new();
  let _ = write_complete(&mut out, id);
  out.into_bytes()
}

fn write_complete(out: &mut String, id: &str) -> Result<(), Error> {
  let mut json = Json::new(out);
  let mut message = json.object()?;
  message.key("id")?.string(id)?;
  message.key("type")?.string("complete")?;
  message.end()
}

/// The answer to a `ping`, which gives back its `payload`.
pub(crate) fn pong(payload: Option<Value<'_>>) -> Vec<u8> {
  let mut out = String::from("{\"type\":\"pong\"");
  if let Some(payload) = payload {
    out.push_str(",\"payload\":");
    copy_value(&mut out, payload);
  }
  out.push('}');
  out.into_bytes()
}

/// Appends the JSON answer to a `ping` directly into `out`, giving back its `payload`.
pub(crate) fn write_pong_into(out: &mut VecDeque<u8>, payload: Option<Value<'_>>) {
  out.extend(b"{\"type\":\"pong\"");
  if let Some(payload) = payload {
    out.extend(b",\"payload\":");
    copy_value(&mut Utf8Queue(out), payload);
  }
  out.push_back(b'}');
}

/// `fmt::Write` adapter appending UTF-8 bytes directly onto a byte queue without an intermediate
/// `String`.
struct Utf8Queue<'a>(&'a mut VecDeque<u8>);

impl fmt::Write for Utf8Queue<'_> {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    self.0.extend(s.as_bytes());
    Ok(())
  }
}

/// A container that [`copy_value`] is inside of, and whether nothing of it was written yet.
enum Inside<'t> {
  Array(Elements<'t>, bool),
  Object(Members<'t>, bool),
}

/// Appends `value` as JSON. Numbers keep their spelling.
///
/// It is the client's value, as deep as `json_max_depth` allows, so what is left of each level
/// stands on the heap and not on the stack.
fn copy_value<W: fmt::Write>(out: &mut W, value: Value<'_>) {
  let mut inside = Vec::new();
  let mut next = Some(value);
  loop {
    match next.take() {
      Some(Value::Null) => {
        let _ = out.write_str("null");
      }
      Some(Value::Bool(value)) => {
        let _ = out.write_str(if value { "true" } else { "false" });
      }
      Some(Value::Number(number)) => {
        let _ = out.write_str(number.as_str());
      }
      Some(Value::String(text)) => copy_string(out, text),
      Some(Value::Array(elements)) => {
        let _ = out.write_char('[');
        inside.push(Inside::Array(elements, true));
      }
      Some(Value::Object(members)) => {
        let _ = out.write_char('{');
        inside.push(Inside::Object(members, true));
      }
      None => {}
    }
    let end = match inside.last_mut() {
      None => return,
      Some(Inside::Array(elements, first)) => {
        next = elements.next();
        if next.is_some() && !core::mem::replace(first, false) {
          let _ = out.write_char(',');
        }
        ']'
      }
      Some(Inside::Object(members, first)) => {
        if let Some((name, value)) = members.next() {
          if !core::mem::replace(first, false) {
            let _ = out.write_char(',');
          }
          copy_string(out, name);
          let _ = out.write_char(':');
          next = Some(value);
        }
        '}'
      }
    };
    if next.is_none() {
      let _ = out.write_char(end);
      inside.pop();
    }
  }
}

fn copy_string<W: fmt::Write>(out: &mut W, text: &str) {
  // In-memory string/queue sinks refuse no write, and a text has a JSON form.
  let _ = Json::new(out).string(text);
}

/// Writes `{"errors":[{"message":…}]}` for a refusal before execution.
pub(crate) fn write_message<W: fmt::Write + ?Sized>(out: &mut W, text: &str) -> Result<(), Error> {
  let mut json = Json::new(out);
  let mut root = json.object()?;
  let mut errors = root.key("errors")?.array()?;
  let mut error = errors.element()?.object()?;
  error.key("message")?.string(text)?;
  error.end()?;
  errors.end()?;
  root.end()
}

/// Writes `{"data":null,"errors":[{"message":…}]}` in the place of a result that execution made.
pub(crate) fn write_execution_message<W: fmt::Write + ?Sized>(
  out: &mut W,
  text: &str,
) -> Result<(), Error> {
  let mut json = Json::new(out);
  let mut root = json.object()?;
  root.key("data")?.null()?;
  let mut errors = root.key("errors")?.array()?;
  let mut error = errors.element()?.object()?;
  error.key("message")?.string(text)?;
  error.end()?;
  errors.end()?;
  root.end()
}

#[cfg(all(test, feature = "std"))]
mod tests;
