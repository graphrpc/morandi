//! The forms that the JSON of a lowered GraphQLx schema has for what GraphQL has no word for.
//!
//! GraphQL has neither an integer that a double does not hold, nor a byte string, nor a map. Where a
//! server lowers a GraphQLx schema to GraphQL, such an integer is a string, a byte string is standard
//! padded Base64, and a map is a list of its entries:
//!
//! | In the schema | In Rust | In JSON |
//! |---|---|---|
//! | `u64` | `u64` | `"18446744073709551615"` |
//! | `bytes` | `Bytes` / `Vec<u8>` | `"/w=="` |
//! | `HashMap<string, i64!>` | `HashMap<Utf8Bytes, i64>` | `[{"key":"a","value":"1"}]` |
//! | `[u64!]` | `Vec<u64>` | `["1","2"]` |
//!
//! serde's derive writes and reads another form for each. [`As`] says the form of a field, in the shape
//! of the field's own type:
//!
#![cfg_attr(any(feature = "std", feature = "alloc"), doc = "```")]
#![cfg_attr(not(any(feature = "std", feature = "alloc")), doc = "```ignore")]
//! use serde::{Deserialize, Serialize};
//! use morandi_client::wire::{As, Entries, Same, Text};
//! use std::collections::BTreeMap;
//!
//! #[derive(Debug, PartialEq, Serialize, Deserialize)]
//! struct Totals {
//!   #[serde(with = "As::<Text>")]
//!   sold: u64,
//!   #[serde(default, with = "As::<Option<Entries<Same, Vec<Text>>>>")]
//!   by_day: Option<BTreeMap<String, Vec<u64>>>,
//! }
//!
//! let json = r#"{"sold":"7","by_day":[{"key":"monday","value":["3","4"]}]}"#;
//! let totals: Totals = serde_json::from_str(json).unwrap();
//! assert_eq!(totals.by_day, Some(BTreeMap::from([(String::from("monday"), vec![3, 4])])));
//! assert_eq!(serde_json::to_string(&totals).unwrap(), json);
//! ```
//!
//! `morandi-codegen` writes these attributes where a run asks for the lowered form. A field whose type
//! may be null needs `default` beside `with`: serde takes a missing `Option` for none only where
//! nothing else reads it.

use core::{fmt, marker::PhantomData, str::FromStr};
#[cfg(any(feature = "std", feature = "alloc"))]
use std::{boxed::Box, string::String, vec::Vec};

use serde::{
  Deserialize, Deserializer, Serialize, Serializer,
  de::{self, SeqAccess, Visitor},
  ser::SerializeStruct as _,
};
use vitrina::{Mapping, Presence, Set};

/// Writes a `T` in the form that this type stands for.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is no form of a `{T}`",
  note = "the form of a field has the shape of its type: `Option<..>` for an `Option`, `Vec<..>` for a `Vec`, `Members<..>` for a set, `Entries<.., ..>` for a map, `Text` for an integer of 64 bits or more, `Base64` for a byte string, and `Same` for what serde writes itself"
)]
pub trait WriteAs<T: ?Sized> {
  /// Writes `value`.
  fn write<S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error>;
}

/// Reads a `T` in the form that this type stands for.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is no form of a `{T}`",
  note = "the form of a field has the shape of its type: `Option<..>` for an `Option`, `Vec<..>` for a `Vec`, `Members<..>` for a set, `Entries<.., ..>` for a map, `Text` for an integer of 64 bits or more, `Base64` for a byte string, and `Same` for what serde reads itself"
)]
pub trait ReadAs<'de, T>: Sized {
  /// Reads a value.
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<T, D::Error>;
}

/// The two functions that serde's `with` names, for the form `A`: `#[serde(with = "As::<Text>")]`.
#[derive(Clone, Copy, Debug)]
pub struct As<A>(PhantomData<A>);

impl<A> As<A> {
  /// Writes `value` in the form `A`.
  pub fn serialize<T, S>(value: &T, serializer: S) -> Result<S::Ok, S::Error>
  where
    A: WriteAs<T>,
    S: Serializer,
  {
    A::write(value, serializer)
  }

  /// Reads a value in the form `A`.
  pub fn deserialize<'de, T, D>(deserializer: D) -> Result<T, D::Error>
  where
    A: ReadAs<'de, T>,
    D: Deserializer<'de>,
  {
    A::read(deserializer)
  }
}

/// A borrowed value that serde writes in the form `A`.
struct Written<'a, T, A>(&'a T, PhantomData<A>);

impl<'a, T, A> Written<'a, T, A> {
  const fn new(value: &'a T) -> Self {
    Self(value, PhantomData)
  }
}

impl<T, A: WriteAs<T>> Serialize for Written<'_, T, A> {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    A::write(self.0, serializer)
  }
}

/// A value that serde reads in the form `A`.
struct Read<T, A>(T, PhantomData<A>);

impl<'de, T, A: ReadAs<'de, T>> Deserialize<'de> for Read<T, A> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    A::read(deserializer).map(|value| Self(value, PhantomData))
  }
}

/// What serde writes and reads by itself.
#[derive(Clone, Copy, Debug)]
pub enum Same {}

impl<T: Serialize> WriteAs<T> for Same {
  fn write<S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
    value.serialize(serializer)
  }
}

impl<'de, T: Deserialize<'de>> ReadAs<'de, T> for Same {
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<T, D::Error> {
    T::deserialize(deserializer)
  }
}

/// An integer of 64 bits or more as a string of its decimal digits.
#[derive(Clone, Copy, Debug)]
pub enum Text {}

mod sealed {
  pub trait Sealed {}
}

/// An integer that a double does not hold: `i64`, `u64`, `i128`, `u128`, and `NonZero` of each.
pub trait WideInteger: sealed::Sealed + fmt::Display + FromStr {}

macro_rules! wide {
  ($($integer:ty)*) => {$(
    impl sealed::Sealed for $integer {}
    impl WideInteger for $integer {}
    impl sealed::Sealed for core::num::NonZero<$integer> {}
    impl WideInteger for core::num::NonZero<$integer> {}
  )*};
}
wide!(i64 u64 i128 u128);

/// The longest of them: a sign and 39 digits.
struct Digits {
  text: [u8; 40],
  len: usize,
}

impl fmt::Write for Digits {
  fn write_str(&mut self, piece: &str) -> fmt::Result {
    let end = self.len + piece.len();
    let room = self.text.get_mut(self.len..end).ok_or(fmt::Error)?;
    room.copy_from_slice(piece.as_bytes());
    self.len = end;
    Ok(())
  }
}

impl<T: WideInteger> WriteAs<T> for Text {
  fn write<S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
    use core::fmt::Write as _;
    let mut digits = Digits {
      text: [0; 40],
      len: 0,
    };
    write!(digits, "{value}").map_err(serde::ser::Error::custom)?;
    let text =
      core::str::from_utf8(&digits.text[..digits.len]).map_err(serde::ser::Error::custom)?;
    serializer.serialize_str(text)
  }
}

impl<'de, T: WideInteger> ReadAs<'de, T> for Text {
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<T, D::Error> {
    struct Integer<T>(PhantomData<T>);

    impl<T: WideInteger> Visitor<'_> for Integer<T> {
      type Value = T;

      fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an integer in a string")
      }

      fn visit_str<E: de::Error>(self, text: &str) -> Result<T, E> {
        text
          .parse()
          .map_err(|_| E::invalid_value(de::Unexpected::Str(text), &self))
      }
    }

    deserializer.deserialize_str(Integer(PhantomData))
  }
}

/// A byte string in standard Base64 with `=` padding (RFC 4648 section 4).
///
/// Reading refuses anything outside exact standard padded Base64: URL-safe characters, whitespace,
/// missing or misplaced `=` padding, and non-zero unused trailing bits in the final group.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
#[derive(Clone, Copy, Debug)]
pub enum Base64 {}

#[cfg(any(feature = "std", feature = "alloc"))]
const BASE64_ALPHABET: &[u8; 64] =
  b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[cfg(any(feature = "std", feature = "alloc"))]
fn encode_base64(bytes: &[u8]) -> Option<String> {
  if bytes.is_empty() {
    return Some(String::new());
  }
  let out_len = bytes.len().div_ceil(3).checked_mul(4)?;
  let mut out = Vec::with_capacity(out_len);
  for chunk in bytes.chunks(3) {
    match chunk {
      [b0, b1, b2] => {
        out.push(BASE64_ALPHABET[usize::from(b0 >> 2)]);
        out.push(BASE64_ALPHABET[usize::from(((b0 & 0x03) << 4) | (b1 >> 4))]);
        out.push(BASE64_ALPHABET[usize::from(((b1 & 0x0f) << 2) | (b2 >> 6))]);
        out.push(BASE64_ALPHABET[usize::from(b2 & 0x3f)]);
      }
      [b0, b1] => {
        out.push(BASE64_ALPHABET[usize::from(b0 >> 2)]);
        out.push(BASE64_ALPHABET[usize::from(((b0 & 0x03) << 4) | (b1 >> 4))]);
        out.push(BASE64_ALPHABET[usize::from((b1 & 0x0f) << 2)]);
        out.push(b'=');
      }
      [b0] => {
        out.push(BASE64_ALPHABET[usize::from(b0 >> 2)]);
        out.push(BASE64_ALPHABET[usize::from((b0 & 0x03) << 4)]);
        out.push(b'=');
        out.push(b'=');
      }
      _ => unreachable!("chunks(3) yields 1..=3 bytes"),
    }
  }
  String::from_utf8(out).ok()
}

#[cfg(any(feature = "std", feature = "alloc"))]
const fn decode_sextet(byte: u8) -> Option<u8> {
  match byte {
    b'A'..=b'Z' => Some(byte - b'A'),
    b'a'..=b'z' => Some(byte - b'a' + 26),
    b'0'..=b'9' => Some(byte - b'0' + 52),
    b'+' => Some(62),
    b'/' => Some(63),
    _ => None,
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
fn decode_base64(text: &str) -> Option<Vec<u8>> {
  let bytes = text.as_bytes();
  if bytes.is_empty() {
    return Some(Vec::new());
  }
  if !bytes.len().is_multiple_of(4) {
    return None;
  }
  let (init, last) = bytes.split_at(bytes.len() - 4);
  let [l0, l1, l2, l3] = *last else {
    return None;
  };
  let pad = match (l2, l3) {
    (b'=', b'=') => 2,
    (_, b'=') => 1,
    _ => 0,
  };
  let mut out = Vec::with_capacity((bytes.len() / 4) * 3 - pad);
  for &[c0, c1, c2, c3] in init.as_chunks::<4>().0 {
    let s0 = decode_sextet(c0)?;
    let s1 = decode_sextet(c1)?;
    let s2 = decode_sextet(c2)?;
    let s3 = decode_sextet(c3)?;
    out.push((s0 << 2) | (s1 >> 4));
    out.push((s1 << 4) | (s2 >> 2));
    out.push((s2 << 6) | s3);
  }
  let s0 = decode_sextet(l0)?;
  let s1 = decode_sextet(l1)?;
  match (l2, l3) {
    (b'=', b'=') => {
      if s1 & 0x0f != 0 {
        return None;
      }
      out.push((s0 << 2) | (s1 >> 4));
    }
    (c, b'=') => {
      let s2 = decode_sextet(c)?;
      if s2 & 0x03 != 0 {
        return None;
      }
      out.push((s0 << 2) | (s1 >> 4));
      out.push((s1 << 4) | (s2 >> 2));
    }
    (b'=', _) => return None,
    (c, d) => {
      let s2 = decode_sextet(c)?;
      let s3 = decode_sextet(d)?;
      out.push((s0 << 2) | (s1 >> 4));
      out.push((s1 << 4) | (s2 >> 2));
      out.push((s2 << 6) | s3);
    }
  }
  Some(out)
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<T: AsRef<[u8]> + ?Sized> WriteAs<T> for Base64 {
  fn write<S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
    let encoded = encode_base64(value.as_ref())
      .ok_or_else(|| serde::ser::Error::custom("byte string too large to encode as Base64"))?;
    serializer.serialize_str(&encoded)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<'de, T: From<Vec<u8>>> ReadAs<'de, T> for Base64 {
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<T, D::Error> {
    struct Octets<T>(PhantomData<T>);

    impl<T: From<Vec<u8>>> Visitor<'_> for Octets<T> {
      type Value = T;

      fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a Base64 string")
      }

      fn visit_str<E: de::Error>(self, text: &str) -> Result<T, E> {
        decode_base64(text)
          .map(T::from)
          .ok_or_else(|| E::invalid_value(de::Unexpected::Str(text), &self))
      }
    }

    deserializer.deserialize_str(Octets(PhantomData))
  }
}

/// `Option<T>`: a null, or the form `A`.
impl<T, A: WriteAs<T>> WriteAs<Option<T>> for Option<A> {
  fn write<S: Serializer>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error> {
    value
      .as_ref()
      .map(Written::<T, A>::new)
      .serialize(serializer)
  }
}

impl<'de, T, A: ReadAs<'de, T>> ReadAs<'de, Option<T>> for Option<A> {
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<Option<T>, D::Error> {
    let read: Option<Read<T, A>> = Deserialize::deserialize(deserializer)?;
    Ok(read.map(|read| read.0))
  }
}

/// `Presence<T>`: a null, or the form `A`. A field that is absent is left out by the attribute that
/// each `Presence` has.
impl<T, A: WriteAs<T>> WriteAs<Presence<T>> for Presence<A> {
  fn write<S: Serializer>(value: &Presence<T>, serializer: S) -> Result<S::Ok, S::Error> {
    value
      .as_ref()
      .map(Written::<T, A>::new)
      .serialize(serializer)
  }
}

impl<'de, T, A: ReadAs<'de, T>> ReadAs<'de, Presence<T>> for Presence<A> {
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<Presence<T>, D::Error> {
    let read: Presence<Read<T, A>> = Deserialize::deserialize(deserializer)?;
    Ok(read.map(|read| read.0))
  }
}

/// A field of an answer that may not have been asked for, as `Option<T>`: what is there was asked for,
/// and a null is a value of `T`.
///
/// Of an `Option<Option<T>>` serde's derive reads a null as the outer `None`, which would say that
/// nobody asked.
/// `#[serde(default, skip_serializing_if = "Option::is_none", with = "As::<Asked<Option<Same>>>")]`
/// reads a null as `Some(None)` and leaves an unasked `None` out when writing; writing `None`
/// directly is an error, because a null would say the field was asked for.
#[derive(Clone, Copy, Debug)]
pub struct Asked<A>(PhantomData<A>);

impl<T, A: WriteAs<T>> WriteAs<Option<T>> for Asked<A> {
  fn write<S: Serializer>(value: &Option<T>, serializer: S) -> Result<S::Ok, S::Error> {
    match value {
      Some(value) => A::write(value, serializer),
      None => Err(serde::ser::Error::custom(
        "a field that was not asked for is left out: `skip_serializing_if = \"Option::is_none\"`",
      )),
    }
  }
}

impl<'de, T, A: ReadAs<'de, T>> ReadAs<'de, Option<T>> for Asked<A> {
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<Option<T>, D::Error> {
    A::read(deserializer).map(Some)
  }
}

/// `Box<T>`: the form `A`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<T, A: WriteAs<T>> WriteAs<Box<T>> for Box<A> {
  fn write<S: Serializer>(value: &Box<T>, serializer: S) -> Result<S::Ok, S::Error> {
    A::write(value, serializer)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<'de, T, A: ReadAs<'de, T>> ReadAs<'de, Box<T>> for Box<A> {
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<Box<T>, D::Error> {
    A::read(deserializer).map(Box::new)
  }
}

/// `Vec<T>`: a list, each element in the form `A`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<T, A: WriteAs<T>> WriteAs<Vec<T>> for Vec<A> {
  fn write<S: Serializer>(value: &Vec<T>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(value.iter().map(Written::<T, A>::new))
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
impl<'de, T, A: ReadAs<'de, T>> ReadAs<'de, Vec<T>> for Vec<A> {
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<Vec<T>, D::Error> {
    let read: Vec<Read<T, A>> = Deserialize::deserialize(deserializer)?;
    Ok(read.into_iter().map(|read| read.0).collect())
  }
}

/// A set, any type with vitrina's [`Set`]: a list, each member in the form `A`.
///
/// A member that stands twice in the list is there once. Reading starts from [`Default::default`],
/// which is taken to be empty.
#[derive(Clone, Copy, Debug)]
pub struct Members<A>(PhantomData<A>);

impl<C, A> WriteAs<C> for Members<A>
where
  C: Set,
  for<'a> &'a C: IntoIterator<Item = &'a C::Member>,
  A: WriteAs<C::Member>,
{
  fn write<S: Serializer>(value: &C, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(value.into_iter().map(Written::<C::Member, A>::new))
  }
}

impl<'de, C, A> ReadAs<'de, C> for Members<A>
where
  C: Set + Default,
  A: ReadAs<'de, C::Member>,
{
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<C, D::Error> {
    struct List<C, A>(PhantomData<(C, A)>);

    impl<'de, C, A> Visitor<'de> for List<C, A>
    where
      C: Set + Default,
      A: ReadAs<'de, C::Member>,
    {
      type Value = C;

      fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of the members of a set")
      }

      fn visit_seq<S: SeqAccess<'de>>(self, mut list: S) -> Result<C, S::Error> {
        let mut set = C::default();
        while let Some(Read(member, _)) = list.next_element::<Read<C::Member, A>>()? {
          set.insert(member);
        }
        Ok(set)
      }
    }

    deserializer.deserialize_seq(List::<C, A>(PhantomData))
  }
}

/// A map, any type with vitrina's [`Mapping`]: a list of its entries, `{"key": .., "value": ..}`, the keys in
/// the form `K` and the values in the form `V`.
///
/// **Two entries of one key are an error:** a map has written none, and one of the two would be lost.
/// Reading starts from [`Default::default`], which is taken to be empty.
#[derive(Clone, Copy, Debug)]
pub struct Entries<K, V>(PhantomData<(K, V)>);

/// An entry on its way out.
struct EntryOut<'a, Q, W, K, V>(&'a Q, &'a W, PhantomData<(K, V)>);

impl<Q, W, K: WriteAs<Q>, V: WriteAs<W>> Serialize for EntryOut<'_, Q, W, K, V> {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    let mut entry = serializer.serialize_struct("Entry", 2)?;
    entry.serialize_field("key", &Written::<Q, K>::new(self.0))?;
    entry.serialize_field("value", &Written::<W, V>::new(self.1))?;
    entry.end()
  }
}

/// An entry on its way in. Whatever else stands in it, a `__typename` say, is passed over.
///
/// Both fields carry `deserialize_with` without `default` so serde reports a missing member even
/// when its type is optional.
#[derive(Deserialize)]
#[serde(
  rename = "Entry",
  bound(deserialize = "Q: Deserialize<'de>, W: Deserialize<'de>")
)]
struct EntryIn<Q, W> {
  #[serde(deserialize_with = "Deserialize::deserialize")]
  key: Q,
  #[serde(deserialize_with = "Deserialize::deserialize")]
  value: W,
}

/// Reads `T` from a map alone via [`crate::object`].
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    crate::object(deserializer).map(Self)
  }
}

impl<C, K, V> WriteAs<C> for Entries<K, V>
where
  C: Mapping,
  for<'a> &'a C: IntoIterator<Item = (&'a C::Key, &'a C::Value)>,
  K: WriteAs<C::Key>,
  V: WriteAs<C::Value>,
{
  fn write<S: Serializer>(value: &C, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(
      value
        .into_iter()
        .map(|(key, value)| EntryOut::<_, _, K, V>(key, value, PhantomData)),
    )
  }
}

impl<'de, C, K, V> ReadAs<'de, C> for Entries<K, V>
where
  C: Mapping + Default,
  K: ReadAs<'de, C::Key>,
  V: ReadAs<'de, C::Value>,
{
  fn read<D: Deserializer<'de>>(deserializer: D) -> Result<C, D::Error> {
    struct List<C, K, V>(PhantomData<(C, K, V)>);

    impl<'de, C, K, V> Visitor<'de> for List<C, K, V>
    where
      C: Mapping + Default,
      K: ReadAs<'de, C::Key>,
      V: ReadAs<'de, C::Value>,
    {
      type Value = C;

      fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of the entries of a map")
      }

      fn visit_seq<S: SeqAccess<'de>>(self, mut list: S) -> Result<C, S::Error> {
        let mut map = C::default();
        while let Some(Object(entry)) =
          list.next_element::<Object<EntryIn<Read<C::Key, K>, Read<C::Value, V>>>>()?
        {
          if map.insert(entry.key.0, entry.value.0).is_some() {
            return Err(de::Error::custom(
              "two entries of a map have one key, and one of them would be lost",
            ));
          }
        }
        Ok(map)
      }
    }

    deserializer.deserialize_seq(List::<C, K, V>(PhantomData))
  }
}
