//! Order-preserving JSON AST and parser.
//!
//! `serde_json::Value`'s default map sorts object keys alphabetically, which would hide GraphQL
//! field-order bugs in `data`. This module parses JSON directly into an ordered tree whose
//! `Object(Vec<(String, OrderedJson)>)` preserves exact key order at every depth.

use std::fmt;

/// A JSON value preserving exact object key order.
#[derive(Clone, Debug)]
pub enum OrderedJson {
  Null,
  Bool(bool),
  Int(i64),
  Float(f64),
  Str(String),
  Array(Vec<OrderedJson>),
  Object(Vec<(String, OrderedJson)>),
}

impl PartialEq for OrderedJson {
  fn eq(&self, other: &Self) -> bool {
    match (self, other) {
      (Self::Null, Self::Null) => true,
      (Self::Bool(a), Self::Bool(b)) => a == b,
      (Self::Int(a), Self::Int(b)) => a == b,
      (Self::Float(a), Self::Float(b)) => numbers_equal(*a, *b),
      // GraphQL JSON responses may render whole-valued Float leaves as `1` (graphql-js) or `1.0`
      // (or vice versa): compare numerically when one is Int and the other is a finite Float with
      // exact integer value.
      (Self::Int(a), Self::Float(b)) => numbers_equal(*a as f64, *b),
      (Self::Float(a), Self::Int(b)) => numbers_equal(*a, *b as f64),
      (Self::Str(a), Self::Str(b)) => a == b,
      (Self::Array(a), Self::Array(b)) => a == b,
      (Self::Object(a), Self::Object(b)) => a == b,
      _ => false,
    }
  }
}

impl Eq for OrderedJson {}

fn numbers_equal(a: f64, b: f64) -> bool {
  if a == 0.0 && b == 0.0 {
    return true;
  }
  a == b
}

impl OrderedJson {
  /// Parses a JSON value from `input`, preserving exact key order in every object.
  pub fn parse(input: &str) -> Result<Self, String> {
    let mut parser = Parser {
      bytes: input.as_bytes(),
      pos: 0,
    };
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
      return Err(format!("trailing JSON bytes at offset {}", parser.pos));
    }
    Ok(val)
  }

  /// Looks up a key on an `Object` (returning the first matching entry).
  pub fn get(&self, key: &str) -> Option<&Self> {
    match self {
      Self::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
      _ => None,
    }
  }

  /// Returns true if this is an `Object` containing `key`.
  pub fn has_key(&self, key: &str) -> bool {
    self.get(key).is_some()
  }

  /// Returns the object entries in exact wire order, if this is an `Object`.
  pub fn as_object(&self) -> Option<&[(String, Self)]> {
    match self {
      Self::Object(entries) => Some(entries),
      _ => None,
    }
  }

  /// Returns the array elements, if this is an `Array`.
  pub fn as_array(&self) -> Option<&[Self]> {
    match self {
      Self::Array(items) => Some(items),
      _ => None,
    }
  }

  /// Returns the string slice, if this is a `Str`.
  pub fn as_str(&self) -> Option<&str> {
    match self {
      Self::Str(s) => Some(s),
      _ => None,
    }
  }

  /// Returns the boolean, if this is a `Bool`.
  pub fn as_bool(&self) -> Option<bool> {
    match self {
      Self::Bool(b) => Some(*b),
      _ => None,
    }
  }

  /// Returns the integer, if this is an `Int`.
  pub fn as_i64(&self) -> Option<i64> {
    match self {
      Self::Int(n) => Some(*n),
      _ => None,
    }
  }

  /// Formats as compact JSON preserving exact key order.
  pub fn to_compact_json(&self) -> String {
    let mut out = String::new();
    self.write_to(&mut out);
    out
  }

  fn write_to(&self, out: &mut String) {
    match self {
      Self::Null => out.push_str("null"),
      Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
      Self::Int(n) => out.push_str(&n.to_string()),
      Self::Float(f) => {
        if *f == 0.0 {
          out.push('0');
        } else {
          out.push_str(&f.to_string());
        }
      }
      Self::Str(s) => {
        out.push_str(&serde_json::to_string(s).expect("string serializes to JSON"));
      }
      Self::Array(items) => {
        out.push('[');
        for (i, item) in items.iter().enumerate() {
          if i > 0 {
            out.push(',');
          }
          item.write_to(out);
        }
        out.push(']');
      }
      Self::Object(entries) => {
        out.push('{');
        for (i, (k, v)) in entries.iter().enumerate() {
          if i > 0 {
            out.push(',');
          }
          out.push_str(&serde_json::to_string(k).expect("key serializes to JSON"));
          out.push(':');
          v.write_to(out);
        }
        out.push('}');
      }
    }
  }
}

impl fmt::Display for OrderedJson {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.to_compact_json())
  }
}

struct Parser<'a> {
  bytes: &'a [u8],
  pos: usize,
}

impl Parser<'_> {
  fn skip_ws(&mut self) {
    while let Some(&b) = self.bytes.get(self.pos) {
      if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
        self.pos += 1;
      } else {
        break;
      }
    }
  }

  fn peek(&self) -> Option<u8> {
    self.bytes.get(self.pos).copied()
  }

  fn parse_value(&mut self) -> Result<OrderedJson, String> {
    self.skip_ws();
    match self.peek() {
      Some(b'n') => self.parse_literal(b"null", OrderedJson::Null),
      Some(b't') => self.parse_literal(b"true", OrderedJson::Bool(true)),
      Some(b'f') => self.parse_literal(b"false", OrderedJson::Bool(false)),
      Some(b'"') => self.parse_string().map(OrderedJson::Str),
      Some(b'[') => self.parse_array(),
      Some(b'{') => self.parse_object(),
      Some(b'-' | b'0'..=b'9') => self.parse_number(),
      other => Err(format!("unexpected byte {other:?} at offset {}", self.pos)),
    }
  }

  fn parse_literal(&mut self, lit: &[u8], val: OrderedJson) -> Result<OrderedJson, String> {
    if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
      self.pos += lit.len();
      Ok(val)
    } else {
      Err(format!(
        "expected {:?} at offset {}",
        std::str::from_utf8(lit).unwrap_or("?"),
        self.pos
      ))
    }
  }

  fn parse_string(&mut self) -> Result<String, String> {
    let start = self.pos;
    if self.peek() != Some(b'"') {
      return Err(format!("expected '\"' at offset {}", self.pos));
    }
    self.pos += 1;
    let mut escaped = false;
    while let Some(&b) = self.bytes.get(self.pos) {
      self.pos += 1;
      if escaped {
        escaped = false;
      } else if b == b'\\' {
        escaped = true;
      } else if b == b'"' {
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
          .map_err(|e| format!("invalid UTF-8 string: {e}"))?;
        return serde_json::from_str(slice).map_err(|e| format!("invalid JSON string: {e}"));
      }
    }
    Err(format!("unterminated JSON string starting at {start}"))
  }

  fn parse_number(&mut self) -> Result<OrderedJson, String> {
    let start = self.pos;
    let mut is_float = false;
    if self.peek() == Some(b'-') {
      self.pos += 1;
    }
    while let Some(&b) = self.bytes.get(self.pos) {
      match b {
        b'0'..=b'9' => self.pos += 1,
        b'.' | b'e' | b'E' => {
          is_float = true;
          self.pos += 1;
        }
        b'+' | b'-' if is_float => self.pos += 1,
        _ => break,
      }
    }
    let slice = std::str::from_utf8(&self.bytes[start..self.pos])
      .map_err(|e| format!("invalid number UTF-8: {e}"))?;
    if !is_float && let Ok(n) = slice.parse::<i64>() {
      return Ok(OrderedJson::Int(n));
    }
    slice
      .parse::<f64>()
      .map(OrderedJson::Float)
      .map_err(|e| format!("invalid JSON number {slice:?}: {e}"))
  }

  fn parse_array(&mut self) -> Result<OrderedJson, String> {
    self.pos += 1; // '['
    let mut items = Vec::new();
    self.skip_ws();
    if self.peek() == Some(b']') {
      self.pos += 1;
      return Ok(OrderedJson::Array(items));
    }
    loop {
      items.push(self.parse_value()?);
      self.skip_ws();
      match self.peek() {
        Some(b',') => self.pos += 1,
        Some(b']') => {
          self.pos += 1;
          return Ok(OrderedJson::Array(items));
        }
        other => {
          return Err(format!(
            "expected ',' or ']' at offset {}, got {other:?}",
            self.pos
          ));
        }
      }
    }
  }

  fn parse_object(&mut self) -> Result<OrderedJson, String> {
    self.pos += 1; // '{'
    let mut entries = Vec::new();
    self.skip_ws();
    if self.peek() == Some(b'}') {
      self.pos += 1;
      return Ok(OrderedJson::Object(entries));
    }
    loop {
      self.skip_ws();
      let key = self.parse_string()?;
      self.skip_ws();
      if self.peek() != Some(b':') {
        return Err(format!("expected ':' at offset {}", self.pos));
      }
      self.pos += 1;
      let val = self.parse_value()?;
      entries.push((key, val));
      self.skip_ws();
      match self.peek() {
        Some(b',') => self.pos += 1,
        Some(b'}') => {
          self.pos += 1;
          return Ok(OrderedJson::Object(entries));
        }
        other => {
          return Err(format!(
            "expected ',' or '}}' at offset {}, got {other:?}",
            self.pos
          ));
        }
      }
    }
  }
}
