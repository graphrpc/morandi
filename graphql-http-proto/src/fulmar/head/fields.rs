//! The field lines of a kept head, laid out for a search.

use std::vec::Vec;

use ::fulmar::proto::h1::{HeadView, MAX_HEAD_BYTES};

/// What is reserved at first for each field line. A browser's lines are shorter on average, so one
/// request for memory is enough for its head.
const LINE_BYTES: usize = 64;

const _: () = assert!(
  MAX_HEAD_BYTES <= u16::MAX as usize,
  "a record counts a name and a value in 16 bits"
);

/// Each field line of a head as a record: how long the name is, how long the value is, the name, the
/// value. One record stands behind another in arrival order.
///
/// A head's view finds a field by walking the block, and each walk splits and checks every line
/// again. A search here steps from one record to the next, and reads a name only where the length
/// is the right one.
pub(super) struct Fields {
  records: Vec<u8>,
}

impl Fields {
  /// Lays out the field lines of `view`, or `None` when there is no memory for them.
  pub(super) fn of(view: &HeadView<'_>) -> Option<Self> {
    let mut records = Vec::new();
    records
      .try_reserve_exact(view.field_count().saturating_mul(LINE_BYTES))
      .ok()?;
    for (name, value) in view.headers() {
      let name_len = u16::try_from(name.len()).ok()?.to_ne_bytes();
      let value_len = u16::try_from(value.len()).ok()?.to_ne_bytes();
      for part in [&name_len[..], &value_len, name.as_bytes(), value] {
        records.try_reserve(part.len()).ok()?;
        records.extend_from_slice(part);
      }
    }
    Some(Self { records })
  }

  /// The field lines in arrival order.
  pub(super) fn iter(&self) -> Records<'_> {
    Records {
      left: &self.records,
    }
  }
}

/// The names and the values of [`Fields`], in arrival order.
pub(super) struct Records<'a> {
  left: &'a [u8],
}

impl<'a> Iterator for Records<'a> {
  type Item = (&'a [u8], &'a [u8]);

  #[inline]
  fn next(&mut self) -> Option<Self::Item> {
    let (name_len, left) = self.left.split_first_chunk()?;
    let (value_len, left) = left.split_first_chunk()?;
    let (name, left) = left.split_at_checked(u16::from_ne_bytes(*name_len).into())?;
    let (value, left) = left.split_at_checked(u16::from_ne_bytes(*value_len).into())?;
    self.left = left;
    Some((name, value))
  }
}
