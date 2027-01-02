//! Single-pass UTF-8 byte offset to UTF-16 code-unit offset and line/column mapping.

/// Precomputed index mapping UTF-8 byte offsets of a source string to UTF-16 code-unit offsets
/// and 1-based `(line, column)` positions in UTF-16 code units.
///
/// Line breaks follow the GraphQL and GraphQLx `LineTerminator` grammar: `\r\n` counts as a
/// single line break, as do bare `\n` and bare `\r`.
#[derive(Debug, Clone)]
pub(crate) struct Utf16Index {
  utf16_len: u32,
  /// Cumulative `(byte_end, byte_minus_utf16_delta)` checkpoints after each non-ASCII scalar.
  /// Empty for pure ASCII inputs, making byte-to-UTF-16 lookup O(1) with zero extra heap memory.
  non_ascii: Vec<(usize, u32)>,
  /// Starting UTF-16 code-unit offset of each 1-based line (`line_starts[0] == 0`).
  line_starts: Vec<u32>,
}

impl Utf16Index {
  /// Scans `source` once in O(n) time to build its UTF-16 offset and line-start tables.
  pub(crate) fn new(source: &str) -> Self {
    let bytes = source.as_bytes();
    let mut non_ascii = Vec::new();
    let mut line_starts = vec![0u32];
    let mut delta: u32 = 0;
    let mut utf16_pos: u32 = 0;

    for (byte_idx, ch) in source.char_indices() {
      let utf8_len = ch.len_utf8();
      let utf16_len = u32::try_from(ch.len_utf16()).unwrap_or(2);
      if utf8_len > 1 {
        let diff = u32::try_from(utf8_len)
          .unwrap_or(4)
          .saturating_sub(utf16_len);
        delta = delta.saturating_add(diff);
        non_ascii.push((byte_idx + utf8_len, delta));
      }
      utf16_pos = utf16_pos.saturating_add(utf16_len);

      match ch {
        '\n' => line_starts.push(utf16_pos),
        '\r' => {
          // Treat CRLF as a single line break; record the new line after the paired `\n`.
          if bytes.get(byte_idx + 1) != Some(&b'\n') {
            line_starts.push(utf16_pos);
          }
        }
        _ => {}
      }
    }

    Self {
      utf16_len: utf16_pos,
      non_ascii,
      line_starts,
    }
  }

  /// Total length of the indexed source in UTF-16 code units.
  #[inline]
  pub(crate) const fn utf16_len(&self) -> u32 {
    self.utf16_len
  }

  /// Converts a UTF-8 `byte_offset` in `source` to its UTF-16 code-unit offset.
  ///
  /// Out-of-range offsets clamp to `source.len()`, and mid-character offsets snap downward to the
  /// nearest UTF-8 character boundary so this function never panics.
  #[inline]
  pub(crate) fn byte_to_utf16(&self, source: &str, byte_offset: usize) -> u32 {
    let clamped = source.floor_char_boundary(byte_offset.min(source.len()));
    if self.non_ascii.is_empty() {
      return u32::try_from(clamped).unwrap_or(u32::MAX);
    }
    let idx = self.non_ascii.partition_point(|&(end, _)| end <= clamped);
    let delta = if idx == 0 {
      0
    } else {
      self.non_ascii[idx - 1].1
    };
    u32::try_from(clamped.saturating_sub(delta as usize)).unwrap_or(u32::MAX)
  }

  /// Converts a UTF-16 code-unit offset in `source` back to its UTF-8 byte offset.
  ///
  /// Out-of-range offsets clamp to `source.len()`, and offsets landing inside a surrogate pair
  /// snap downward to the character's starting UTF-8 byte boundary so this function never panics.
  #[inline]
  pub(crate) fn utf16_to_byte(&self, source: &str, utf16_offset: u32) -> usize {
    let target = utf16_offset.min(self.utf16_len);
    if self.non_ascii.is_empty() {
      return (target as usize).min(source.len());
    }
    let idx = self.non_ascii.partition_point(|&(byte_end, delta)| {
      byte_end.saturating_sub(delta as usize) <= target as usize
    });
    let byte_pos = if idx == 0 {
      0
    } else {
      self.non_ascii[idx - 1].0
    };
    let mut u16_pos = if idx == 0 {
      0u32
    } else {
      let (end, delta) = self.non_ascii[idx - 1];
      u32::try_from(end.saturating_sub(delta as usize)).unwrap_or(u32::MAX)
    };
    for (rel, ch) in source[byte_pos..].char_indices() {
      if u16_pos >= target {
        return byte_pos + rel;
      }
      let step = u32::try_from(ch.len_utf16()).unwrap_or(2);
      if u16_pos.saturating_add(step) > target {
        return byte_pos + rel;
      }
      u16_pos = u16_pos.saturating_add(step);
      if u16_pos >= target {
        return byte_pos + rel + ch.len_utf8();
      }
    }
    source.len()
  }

  /// Returns the 1-based `(line, column)` position for a UTF-16 code-unit offset.
  #[inline]
  pub(crate) fn line_col(&self, utf16_offset: u32) -> (u32, u32) {
    let clamped = utf16_offset.min(self.utf16_len);
    let line_idx = self
      .line_starts
      .partition_point(|&start| start <= clamped)
      .saturating_sub(1);
    let line = u32::try_from(line_idx)
      .unwrap_or(u32::MAX)
      .saturating_add(1);
    let col = clamped
      .saturating_sub(self.line_starts[line_idx])
      .saturating_add(1);
    (line, col)
  }
}
