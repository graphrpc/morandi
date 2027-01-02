//! Differential test suite comparing `morandi-wasm` colors (packed UTF-16 tokens) and diagnostics
//! directly against `morandi-lexer` and `morandi-parser` across the full GraphQL and GraphQLx
//! repository corpora.

use std::{
  fs,
  path::{Path, PathBuf},
};

use morandi_lexer::{Tokens, graphqlx::lossless::LosslessLexer, limits::LosslessLimits};
use morandi_parser::graphqlx::{
  lossless::{
    GraphqlxLosslessErrorValue, Parse, parse_document_from_reporting,
    parse_executable_document_from_reporting, parse_type_system_document_from_reporting,
  },
  syntactic,
};
use morandi_wasm::{DocumentMode, FLAG_IN_ERROR, TOKEN_STRIDE, TokenKind, analyze, tokenize};
use rowan::NodeOrToken;
use tokora::{
  diagnostic::{Diagnose, Severity as TokoraSeverity},
  lexer::Lexed,
};

fn collect_corpus_files() -> Vec<PathBuf> {
  let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
  let dirs = [
    manifest_dir.join("../morandi/tests/corpus"),
    manifest_dir.join("../morandi/tests/corpusx"),
  ];
  let mut files = Vec::new();
  for dir in dirs {
    let entries = fs::read_dir(&dir)
      .unwrap_or_else(|err| panic!("failed to read corpus dir {}: {err}", dir.display()));
    for entry in entries {
      let path = entry.expect("dir entry").path();
      if path.is_file() {
        files.push(path);
      }
    }
  }
  files.sort();
  assert!(
    files.len() >= 300,
    "expected full corpus (>= 300 files), found {}",
    files.len()
  );
  files
}

/// Independent reference conversion from UTF-8 byte offset to UTF-16 code-unit offset.
fn ref_byte_to_utf16(source: &str, byte_offset: usize) -> u32 {
  let clamped = source.floor_char_boundary(byte_offset.min(source.len()));
  u32::try_from(source[..clamped].encode_utf16().count()).expect("fits u32")
}

/// Independent reference 1-based `(line, col_utf16)` matching GraphQL/GraphQLx `LineTerminator`.
fn ref_line_col(source: &str, target_utf16: u32) -> (u32, u32) {
  let bytes = source.as_bytes();
  let mut line = 1u32;
  let mut col = 1u32;
  let mut u16_pos = 0u32;

  for (byte_idx, ch) in source.char_indices() {
    if u16_pos >= target_utf16 {
      break;
    }
    let step = u32::try_from(ch.len_utf16()).unwrap();
    u16_pos += step;
    match ch {
      '\n' => {
        line += 1;
        col = 1;
      }
      '\r' => {
        if bytes.get(byte_idx + 1) == Some(&b'\n') {
          col += 1;
        } else {
          line += 1;
          col = 1;
        }
      }
      _ => col += step,
    }
  }

  (line, col)
}

/// Checks whether a diagnostic message embeds raw byte offsets or numeric positions.
fn names_raw_position(text: &str) -> bool {
  let bytes = text.as_bytes();
  let has_range = bytes.windows(2).enumerate().any(|(i, pair)| {
    pair == b".."
      && i > 0
      && bytes[i - 1].is_ascii_digit()
      && bytes.get(i + 2).is_some_and(u8::is_ascii_digit)
  });
  let has_at_number = bytes
    .windows(5)
    .any(|w| &w[..4] == b" at " && w[4].is_ascii_digit());
  has_range
    || has_at_number
    || ["byte ", "offset", "position"]
      .iter()
      .any(|word| text.contains(word))
}

#[derive(Debug, PartialEq, Eq)]
struct RefDiag {
  start_utf16: u32,
  end_utf16: u32,
  start_line: u32,
  start_col: u32,
  end_line: u32,
  end_col: u32,
  is_warning: bool,
  code: String,
  message: String,
  help: Option<String>,
}

fn run_direct_parser(source: &str, mode: DocumentMode) -> (Parse, Vec<RefDiag>) {
  let mut diags = Vec::new();
  let limits = LosslessLimits::default();
  let mut record = |error: &GraphqlxLosslessErrorValue<&str>| {
    let (start_byte, end_byte) = match error.primary().span() {
      Some(span) => (span.start(), span.end()),
      None => (0, source.len()),
    };
    let start_utf16 = ref_byte_to_utf16(source, start_byte);
    let end_utf16 = ref_byte_to_utf16(source, end_byte).max(start_utf16);
    let (start_line, start_col) = ref_line_col(source, start_utf16);
    let (end_line, end_col) = ref_line_col(source, end_utf16);
    diags.push(RefDiag {
      start_utf16,
      end_utf16,
      start_line,
      start_col,
      end_line,
      end_col,
      is_warning: error.severity() == TokoraSeverity::Warning,
      code: error.code().as_str().to_string(),
      message: error.to_string(),
      help: error.help().map(str::to_string),
    });
  };

  let parse = match mode {
    DocumentMode::Executable => {
      parse_executable_document_from_reporting(source, limits, &mut record)
    }
    DocumentMode::Schema => parse_type_system_document_from_reporting(source, limits, &mut record),
    DocumentMode::Mixed => parse_document_from_reporting(source, limits, &mut record),
  }
  .expect("corpus fixture is valid UTF-8 and within rowan length limit");

  (parse, diags)
}

#[test]
fn lexical_tokens_match_morandi_lexer_across_entire_corpus() {
  let files = collect_corpus_files();

  for path in &files {
    let source = fs::read_to_string(path)
      .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
    let packed = tokenize(&source);
    assert_eq!(packed.len() % TOKEN_STRIDE, 0, "{}", path.display());

    // Build expected span list directly from `morandi_lexer::Tokens<LosslessLexer>`.
    let mut expected: Vec<(u32, u32, bool)> = Vec::new();
    let mut cursor = 0usize;
    for item in Tokens::<LosslessLexer<'_, &str>>::new(&source) {
      let start = item.span.start().min(source.len());
      let end = item.span.end().min(source.len());
      if start > cursor {
        let s = ref_byte_to_utf16(&source, cursor);
        let e = ref_byte_to_utf16(&source, start);
        if e > s {
          expected.push((s, e, true));
        }
      }
      if end > start {
        let s = ref_byte_to_utf16(&source, start);
        let e = ref_byte_to_utf16(&source, end);
        if e > s {
          let is_err = matches!(item.data, Lexed::Error(_));
          expected.push((s, e, is_err));
        }
        cursor = end;
      }
    }
    if cursor < source.len() {
      let s = ref_byte_to_utf16(&source, cursor);
      let e = ref_byte_to_utf16(&source, source.len());
      if e > s {
        expected.push((s, e, true));
      }
    }

    let got_count = packed.len() / TOKEN_STRIDE;
    assert_eq!(
      got_count,
      expected.len(),
      "token count mismatch on {}",
      path.display()
    );

    let utf16: Vec<u16> = source.encode_utf16().collect();
    let mut covered = 0usize;
    for (idx, chunk) in packed.as_chunks::<TOKEN_STRIDE>().0.iter().enumerate() {
      let (exp_s, exp_e, exp_err) = expected[idx];
      assert_eq!(chunk[0], exp_s, "{}: token {idx} start", path.display());
      assert_eq!(chunk[1], exp_e, "{}: token {idx} end", path.display());
      assert_eq!(chunk[0] as usize, covered, "{}: contiguous", path.display());
      covered = chunk[1] as usize;

      let kind = TokenKind::from_packed(chunk[2]).expect("valid TokenKind");
      let in_err = (chunk[2] & FLAG_IN_ERROR) != 0;
      if exp_err {
        assert_eq!(kind, TokenKind::Invalid, "{}: error kind", path.display());
        assert!(in_err, "{}: error flag", path.display());
      } else {
        assert_ne!(
          kind,
          TokenKind::Invalid,
          "{}: non-error kind",
          path.display()
        );
        assert!(!in_err, "{}: non-error flag", path.display());
      }

      // Every token slice must decode cleanly as UTF-16.
      let _ = String::from_utf16(&utf16[chunk[0] as usize..chunk[1] as usize])
        .unwrap_or_else(|err| panic!("{}: invalid UTF-16 slice: {err}", path.display()));
    }
    assert_eq!(covered, utf16.len(), "{}: full coverage", path.display());
  }
}

#[test]
fn cst_colors_and_diagnostics_match_morandi_parser_across_entire_corpus() {
  let files = collect_corpus_files();
  let modes = [
    DocumentMode::Executable,
    DocumentMode::Schema,
    DocumentMode::Mixed,
  ];

  for path in &files {
    let source = fs::read_to_string(path)
      .unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()));
    let utf16: Vec<u16> = source.encode_utf16().collect();

    for mode in modes {
      let analysis = analyze(&source, mode);
      let (direct_parse, direct_diags) = run_direct_parser(&source, mode);

      // 1. Verdict parity with direct lossless parser AND direct syntactic parser.
      assert_eq!(
        analysis.has_errors(),
        direct_parse.has_errors(),
        "{} ({mode:?}): has_errors mismatch against lossless parser",
        path.display()
      );
      assert_eq!(
        analysis.refused_errors(),
        u32::try_from(direct_parse.refused_errors()).unwrap(),
        "{} ({mode:?}): refused_errors mismatch",
        path.display()
      );

      let syntactic_has_errors = match mode {
        DocumentMode::Executable => {
          syntactic::parse(syntactic::executable_document, source.as_str()).is_err()
        }
        DocumentMode::Schema => {
          syntactic::parse(syntactic::type_system_document, source.as_str()).is_err()
        }
        DocumentMode::Mixed => syntactic::parse(syntactic::document, source.as_str()).is_err(),
      };
      assert_eq!(
        analysis.has_errors(),
        syntactic_has_errors,
        "{} ({mode:?}): has_errors mismatch against syntactic parser",
        path.display()
      );

      // 2. Exact diagnostic parity (spans, lines, columns, severity, code, plain-word message, help).
      assert_eq!(
        analysis.diagnostics().len(),
        direct_diags.len(),
        "{} ({mode:?}): diagnostic count mismatch",
        path.display()
      );
      for (i, (got, want)) in analysis
        .diagnostics()
        .iter()
        .zip(direct_diags.iter())
        .enumerate()
      {
        assert_eq!(
          got.start_utf16(),
          want.start_utf16,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.end_utf16(),
          want.end_utf16,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.start_line(),
          want.start_line,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.start_col(),
          want.start_col,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.end_line(),
          want.end_line,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.end_col(),
          want.end_col,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.severity() == morandi_wasm::Severity::Warning,
          want.is_warning,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.code(),
          want.code,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.message(),
          want.message,
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert_eq!(
          got.help(),
          want.help.as_deref(),
          "{} ({mode:?}) diag {i}",
          path.display()
        );
        assert!(
          !names_raw_position(got.message()),
          "{} ({mode:?}) diag {i} embeds raw position: {:?}",
          path.display(),
          got.message()
        );
      }

      // 3. Exact CST leaf token span parity and 100% lossless UTF-16 source coverage.
      let direct_leaves: Vec<(u32, u32)> = direct_parse
        .syntax()
        .descendants_with_tokens()
        .filter_map(|el| match el {
          NodeOrToken::Token(tok) => {
            let r = tok.text_range();
            let s = usize::from(r.start());
            let e = usize::from(r.end());
            (e > s).then(|| (ref_byte_to_utf16(&source, s), ref_byte_to_utf16(&source, e)))
          }
          NodeOrToken::Node(_) => None,
        })
        .collect();

      let packed = analysis.tokens();
      assert_eq!(packed.len() % TOKEN_STRIDE, 0);
      assert_eq!(
        packed.len() / TOKEN_STRIDE,
        direct_leaves.len(),
        "{} ({mode:?}): CST leaf count mismatch",
        path.display()
      );

      let mut rebuilt = String::with_capacity(source.len());
      let mut covered = 0usize;
      for (idx, chunk) in packed.as_chunks::<TOKEN_STRIDE>().0.iter().enumerate() {
        let (exp_s, exp_e) = direct_leaves[idx];
        assert_eq!(
          chunk[0],
          exp_s,
          "{} ({mode:?}) leaf {idx} start",
          path.display()
        );
        assert_eq!(
          chunk[1],
          exp_e,
          "{} ({mode:?}) leaf {idx} end",
          path.display()
        );
        assert_eq!(
          chunk[0] as usize,
          covered,
          "{} ({mode:?}) contiguous",
          path.display()
        );
        covered = chunk[1] as usize;
        assert!(
          TokenKind::from_packed(chunk[2]).is_some(),
          "{} ({mode:?}) invalid token kind",
          path.display()
        );
        let text = String::from_utf16(&utf16[chunk[0] as usize..chunk[1] as usize])
          .expect("valid UTF-16 leaf");
        rebuilt.push_str(&text);
      }
      assert_eq!(
        covered,
        utf16.len(),
        "{} ({mode:?}) full UTF-16 coverage",
        path.display()
      );
      assert_eq!(
        rebuilt,
        source,
        "{} ({mode:?}) lossless text round-trip",
        path.display()
      );
    }
  }
}
