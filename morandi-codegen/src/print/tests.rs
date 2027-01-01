use quote::ToTokens;
use syn::{Item, parse_quote};

use super::{item, layout, lexer, pretty, printable};

/// The item `text` spells: a string, so that no formatter of this file changes its punctuation.
fn parsed(text: &str) -> Item {
  syn::parse_str(text).unwrap_or_else(|error| panic!("`{text}`: {error}"))
}

/// `one`'s published text at `depth`, its tokens the ones syn writes of it.
fn published(one: &Item, depth: usize) -> Option<String> {
  item(one, &one.to_token_stream(), depth)
}

/// `one`'s tokens laid out over lines at `depth`.
fn written(one: &Item, depth: usize) -> String {
  layout::write(&lexer::flatten(&one.to_token_stream()), depth)
}

#[test]
fn a_faithful_item_is_printed_at_its_depth() {
  let unit: Item = parse_quote!(
    pub struct Unit;
  );
  assert_eq!(published(&unit, 0).as_deref(), Some("pub struct Unit;\n"));
  assert_eq!(
    published(&unit, 2).as_deref(),
    Some("        pub struct Unit;\n")
  );

  let pair = parsed("pub struct Pair { pub a: u8, }");
  assert_eq!(
    published(&pair, 1).as_deref(),
    Some("    pub struct Pair {\n        pub a: u8,\n    }\n")
  );
}

#[test]
fn a_literals_lines_are_not_indented() {
  // The literal's second line is the literal's own: indenting it would change its value.
  let text = parsed("pub const TEXT: &str = \"one\ntwo\";");
  assert_eq!(
    published(&text, 2).as_deref(),
    Some("        pub const TEXT: &str = \"one\ntwo\";\n")
  );
}

#[test]
fn an_item_that_holds_verbatim_is_written_from_its_tokens() {
  // syn keeps a grouped import, and an unsafe binder type deep in an item, as tokens, which
  // prettyplease may not print.
  for one in [
    parsed("use {::core::fmt, ::core::mem};"),
    parsed("pub type T = Vec<unsafe<'a> &'a u8>;"),
  ] {
    assert!(!printable(&one));
    assert_eq!(published(&one, 1), Some(written(&one, 1)));
  }
}

#[test]
fn an_item_with_a_macro_is_written_from_its_tokens() {
  // prettyplease reads a macro by its name, which may be another's: `dbg!(1,)` and `dbg!(1)` are
  // two rules of a `dbg` of the schema's own, and a `dbg` that takes any tokens makes
  // `dbg!({const trait T {}})` valid while prettyplease's `dbg` would read it as an expression and
  // panic. An item that invokes a macro of any kind never reaches prettyplease.
  for text in [
    "macro_rules! m { x }",
    "std::thread_local! { pub static K: u32 = 1 }",
    "const X: u8 = dbg!(1,);",
    "const Y: () = dbg!({const trait T {}});",
    "const Z: u8 = mine!(1, 2);",
    "fn f() { m!(); }",
    "type T = m!();",
    "fn g() { let m!() = 1; }",
  ] {
    let one = parsed(text);
    assert!(!printable(&one), "{text}");
    assert_eq!(published(&one, 0), Some(written(&one, 0)), "{text}");
  }
}

#[test]
fn an_attribute_outside_the_typed_built_ins_is_written_from_its_tokens() {
  // prettyplease prints `# "x"` among an opaque attribute's tokens as `#"x"`, a guarded string Rust
  // 2024 refuses even under a false `cfg_attr`, and `name #arg` as `name#arg`, a reserved prefix.
  // The layout keeps apart the tokens that are not joint.
  for (text, apart) in [
    (
      "#[cfg_attr(any(), dummy(# \"x\"))] pub struct S;",
      "# \"x\"",
    ),
    (
      "#[cfg_attr(any(), dummy(name #arg))] pub struct S;",
      "name # arg",
    ),
    ("#[custom((1,))] pub struct S;", "(1,)"),
    ("#[rustfmt::skip] pub struct S;", "rustfmt::skip"),
    ("#[tokio::main] async fn main() {}", "tokio::main"),
  ] {
    let one = parsed(text);
    assert!(!printable(&one), "{text}");
    let text = published(&one, 0).expect("a published text");
    assert_eq!(text, written(&one, 0));
    assert!(text.contains(apart), "{text}");
    assert!(lexer::lex(&text).is_some(), "{text}");
  }
}

#[test]
fn what_prettyplease_changes_is_a_difference() {
  // Every item is published as rustc reads what was emitted, so a derive reads the tokens it was
  // given, its own name's shadowing whatever: each of these is written from its tokens, since
  // prettyplease's text lexes otherwise.
  for text in [
    // `.0 .0` printed as `.0.0`, which lexes as a float literal.
    "#[derive(Check)] struct T([u8; ((1usize,),).0 .0]);",
    // A `Debug` a hook imports as another derive: prettyplease's field comma.
    "#[derive(Debug)] struct S { x: u8 }",
    "impl S { fn f(&self,) -> u8 { 1 } }",
    "fn g(x: u8) -> u8 { match x { 0 => 1, _ => 2 } }",
    "#[derive(Debug, Clone,)] pub struct T;",
    "pub type V = Vec::<u8>;",
  ] {
    let one = parsed(text);
    assert_eq!(published(&one, 0), Some(written(&one, 0)), "{text}");
  }
  // An item that holds the punctuation prettyplease writes keeps its formatting.
  assert_eq!(
    published(&parsed("#[derive(Debug)] struct S { x: u8, }"), 0).as_deref(),
    Some("#[derive(Debug)]\nstruct S {\n    x: u8,\n}\n")
  );
}

/// The tokens `text` lexes to.
fn lexed(text: &str) -> proc_macro2::TokenStream {
  text
    .parse()
    .unwrap_or_else(|error| panic!("`{text}`: {error}"))
}

/// `one`'s published text at `depth`, its tokens lexed from `text`.
fn published_as_lexed(one: &Item, text: &str, depth: usize) -> Option<String> {
  item(one, &lexed(text), depth)
}

#[test]
fn prettyplease_spacing_is_repaired() {
  // syn writes each single punctuation mark `Alone`, and prettyplease writes `Vec<u8>,`, `x?;`,
  // `::<` and `Vec<Vec<u8>>` against the mark that follows: a space after each such mark, and the
  // text keeps prettyplease's layout. `&'a` and `<'a>` need none: a mark before a lifetime is
  // `Alone` for rustc, and the text reads so.
  let all = parsed(
    "pub fn f<'a>(x: &'a u8, v: Vec<u8>, w: Vec<Vec<u8>>) -> Option<u8> { g()?; h::<u8>(x); None }",
  );
  assert_eq!(
    published(&all, 0).as_deref(),
    Some(concat!(
      "pub fn f<'a>(x: &'a u8, v: Vec<u8> , w: Vec<Vec<u8> >) -> Option<u8> {\n",
      "    g()? ;\n",
      "    h:: <u8>(x);\n",
      "    None\n",
      "}\n",
    ))
  );

  // The same item lexed from prettyplease's text holds those marks `Joint`: nothing to repair.
  let text = pretty(&all, 0).expect("prettyplease prints it");
  assert_eq!(published_as_lexed(&all, &text, 0), Some(text));

  for (text, repaired) in [
    (
      "pub struct P {\n    pub b: &'static str,\n}\n",
      "pub struct P {\n    pub b: &'static str,\n}\n",
    ),
    (
      "pub struct Q<'a> {\n    pub b: Vec<Vec<&'a u8>>,\n}\n",
      "pub struct Q<'a> {\n    pub b: Vec<Vec< &'a u8> > ,\n}\n",
    ),
    (
      "pub fn f(a: bool, b: bool) -> bool {\n    a && b || !a\n}\n",
      "pub fn f(a: bool, b: bool) -> bool {\n    a && b || !a\n}\n",
    ),
    (
      "pub type U = Vec<<u8 as Tr>::A>;\n",
      "pub type U = Vec< <u8 as Tr> ::A> ;\n",
    ),
  ] {
    let one = parsed(text);
    assert_eq!(pretty(&one, 0).as_deref(), Some(text));
    assert_eq!(published(&one, 0).as_deref(), Some(repaired), "{text}");
  }
}

#[test]
fn a_derive_reads_the_spacing_the_hook_wrote() {
  // A derive can tell `>` `Joint` from `>` `Alone`. syn holds the two closing marks
  // apart, prettyplease writes them together, and the text published holds them apart.
  let one = parsed("#[derive(Probe)] struct S(Option<Option<u8> >);");
  let text = published(&one, 0).expect("a published text");
  assert!(text.contains("Option<Option<u8> >"), "{text}");
  assert!(text.starts_with("#[derive(Probe)]\nstruct S("), "{text}");

  // Emitted `Joint`, they are published together.
  let joint = "#[derive(Probe)] struct S(Option<Option<u8>>);";
  let text = published_as_lexed(&parsed(joint), joint, 0).expect("a published text");
  assert!(text.contains("Option<Option<u8>>"), "{text}");
}

#[test]
fn a_mark_before_a_lifetime_is_alone_as_rustc_hands_it() {
  use lexer::Flat::{Ident, Lifetime, Literal, Punct};
  // `syn::parse_str` keeps proc-macro2's `Joint` `&` in the macro's tokens,
  // where rustc hands a macro `Alone`. The item publishes, and its text reads `&` `Alone`.
  for (text, tail) in [
    ("m!(&'a T);", vec![Lifetime("'a".into()), Ident("T".into())]),
    (
      "m!(&'r#a T);",
      vec![Lifetime("'r#a".into()), Ident("T".into())],
    ),
    ("m!(='x');", vec![Literal("'x'".into())]),
  ] {
    let one = parsed(text);
    let published = published(&one, 0).unwrap_or_else(|| panic!("`{text}` is refused"));
    let flat: Vec<_> = lexer::lex(&published)
      .expect("a lexed text")
      .into_iter()
      .map(|(flat, _)| flat)
      .collect();
    let mark = flat
      .iter()
      .position(|flat| matches!(flat, Punct('&' | '=', _)))
      .expect("a mark");
    assert_eq!(
      flat[mark],
      Punct(if text.contains('&') { '&' } else { '=' }, false)
    );
    assert_eq!(flat[mark + 1..mark + 1 + tail.len()], tail[..], "{text}");
  }

  // An item `quote!` built holds `&` `Alone` already, and is unchanged.
  let one: Item = parse_quote!(
    fn f<'a>(x: &'a u8) -> &'a u8 {
      x
    }
  );
  let text = published(&one, 0).expect("a published text");
  assert!(text.contains("&'a u8"), "{text}");

  // A mark before a mark stays exact: `&&` held `Joint` is published `Joint`, and `& &` is not.
  for text in ["m!(&&x);", "m!(& &x);"] {
    let published = published(&parsed(text), 0).unwrap_or_else(|| panic!("`{text}` is refused"));
    assert_eq!(
      published.contains("&&"),
      text.contains("&&"),
      "{text}: {published}"
    );
  }
}

#[test]
fn a_joint_pair_the_text_separates_falls_back() {
  // Lexed from `=-1`, the `=` is `Joint`, and prettyplease writes `= -1`: no space is removed, so
  // the item is written from its tokens, which keep the pair together.
  let text = "pub const A: i8 =-1;";
  let one = parsed(text);
  assert_eq!(pretty(&one, 0).as_deref(), Some("pub const A: i8 = -1;\n"));
  let published = published_as_lexed(&one, text, 0).expect("a published text");
  assert_eq!(published, "pub const A: i8 =-1;\n");
}

#[test]
fn what_rustc_refuses_is_no_source() {
  // Cases proc-macro2 lexes and `Display` writes back, each refused by rustc's lexer: Rust 2024's
  // reserved `##`, an exponent with no digits, and proc-macro2's synthetic error literal (which
  // rustc reads as an empty group).
  for text in [
    "m!(##);",
    "const S: &str = stringify!(1e);",
    "m!((/*ERROR*/));",
  ] {
    let one = parsed(text);
    assert_eq!(published(&one, 0), None, "{text:?}");
  }
  // A raw tab or raw line feed in a character or byte literal is refused by proc-macro2 1.0.112+
  // itself, and by `published` under earlier proc-macro2 releases.
  for text in ["m!('\t');", "m!('\n');", "m!(b'\t');", "m!(b'\n');"] {
    if let Ok(one) = syn::parse_str::<Item>(text) {
      assert_eq!(published(&one, 0), None, "{text:?}");
    }
  }
  // proc-macro2 reads the synthetic error literal as a literal.
  let error = lexed("(/*ERROR*/)").into_iter().next().expect("a token");
  assert!(
    matches!(
      &error,
      proc_macro2::TokenTree::Literal(literal) if literal.to_string() == "(/*ERROR*/)"
    ),
    "{error:?}"
  );
  // Hashes apart are kept, as are a raw string's.
  for text in ["m!(# #);", "m!(r#\"x\"#);"] {
    let one = parsed(text);
    assert_eq!(published(&one, 0), Some(written(&one, 0)), "{text}");
  }
}

#[test]
fn a_negative_number_is_published() {
  // `quote!` interpolates a negative number as one literal, `-1i32`, which no text lexes back as
  // one token. proc-macro2 splits it into a `-` and a literal as it joins a stream, so no item
  // holds it, and the item publishes.
  let minus = -1i32;
  let tokens = quote::quote!(pub const M: i32 = #minus;);
  assert_eq!(tokens.to_string(), "pub const M : i32 = - 1i32 ;");
  let kept = Item::Verbatim(tokens);
  assert_eq!(published(&kept, 0), Some(written(&kept, 0)));
}

#[test]
fn a_doc_comment_prints_from_the_literal_rustc_hands_back() {
  // rustc hands a procedural macro `/// text` as `#[doc = "…"]`, each character escaped by
  // `char::escape_debug`, while proc-macro2 leaves `'` unescaped when reading a doc comment.
  // Both forms print as `///` comments, whereas `quote!`'s raw string stays an attribute.
  let quoted: Item = parse_quote!(
    /// A unit, "quoted".
    pub struct Unit;
  );
  assert_eq!(published(&quoted, 0), Some(written(&quoted, 0)));
  assert_eq!(
    published(&parsed("#[doc = \" A unit.\"] pub struct Unit;"), 1).as_deref(),
    Some("    /// A unit.\n    pub struct Unit;\n")
  );
  let apostrophe = parsed("#[doc = \" A unit's.\"] pub struct Unit;");
  assert_eq!(
    published(&apostrophe, 0).as_deref(),
    Some("/// A unit's.\npub struct Unit;\n")
  );

  // morandi-codegen's own doc literal prints, and re-reading the first output through proc-macro2
  // (which leaves `'` unescaped) prints byte-identically as `///` on a second pass.
  let literal = lexer::doc_literal(" A unit's.");
  let own: Item = parse_quote!(
    #[doc = #literal]
    pub struct Unit;
  );
  let pass1 = published(&own, 0).expect("pass 1 prints");
  assert_eq!(pass1, "/// A unit's.\npub struct Unit;\n");

  let intro = crate::docs::attribute("Intro");
  let fine = crate::docs::attribute("It's fine.");
  let alias: Item = parse_quote!(
    #intro
    #fine
    pub type Alias = u8;
  );
  let alias_pass1 = published(&alias, 0).expect("alias pass 1 prints");
  assert_eq!(
    alias_pass1,
    "/// Intro\n/// It's fine.\npub type Alias = u8;\n"
  );
  let reparsed_tokens: proc_macro2::TokenStream =
    alias_pass1.parse().expect("proc_macro2 lexes pass 1");
  let reparsed_item: Item = syn::parse2(reparsed_tokens.clone()).expect("syn parses pass 1");
  let alias_pass2 = item(&reparsed_item, &reparsed_tokens, 0).expect("alias pass 2 prints");
  assert_eq!(alias_pass2, alias_pass1);

  // A backslash before an apostrophe is kept distinct from an escaped apostrophe alone.
  let bs_quote = crate::docs::attribute("\\'");
  let bs_item: Item = parse_quote!(
    #bs_quote
    pub type Esc = u8;
  );
  let bs_pass1 = published(&bs_item, 0).expect("backslash-apostrophe pass 1");
  assert_eq!(bs_pass1, "/// \\'\npub type Esc = u8;\n");
  let bs_tokens: proc_macro2::TokenStream = bs_pass1.parse().expect("proc_macro2 lexes bs_pass1");
  let bs_reparsed: Item = syn::parse2(bs_tokens.clone()).expect("syn parses bs_pass1");
  assert_eq!(
    item(&bs_reparsed, &bs_tokens, 0).as_deref(),
    Some(bs_pass1.as_str())
  );

  // Non-doc string literals are not loosened.
  assert!(!super::publishes(
    "const S: &str = \"it\\'s\";",
    &lexer::flatten(&quote::quote!(
      const S: &str = "it's";
    )),
  ));
}

#[test]
fn a_doc_attribute_that_holds_a_control_stays_escaped() {
  // Bidi controls and carriage returns are non-plain: they print as one
  // `#[cfg_attr(not(doctest), doc = "…")]` under `#[allow(rustdoc::all)]` with escapes intact.
  for (text, escaped) in [
    (
      "#[doc = \"safe\\u{202e}unsafe\"] pub struct Item;",
      "safe\\u{202e}unsafe",
    ),
    (
      "#[doc = \"isolate \\u{2066}x\\u{2069}\"] pub struct Item;",
      "isolate \\u{2066}x\\u{2069}",
    ),
    ("#[doc = \"one\\r\\ntwo\"] pub struct Item;", "one\\r\\ntwo"),
  ] {
    let one = parsed(text);
    let printed = published(&one, 0).expect("a published text");
    assert!(printed.contains("#[allow(rustdoc::all)]"), "{printed}");
    assert!(printed.contains("cfg_attr("), "{printed}");
    assert!(printed.contains(escaped), "{printed}");
    assert!(!super::holds_controls(&printed), "{printed}");
    assert!(!printed.contains("///"), "{printed}");
  }

  // Mixing a sugarable plain doc line with an unsugarable plain one (raw string literal,
  // leading `/`, raw `r#doc`, or inner `#![doc]`) keeps the entire doc block raw so rustdoc never
  // mixes `///` and raw attributes.
  for text in [
    "#[doc = \" Intro\"] #[doc = r\" raw\"] pub struct Item;",
    "#[doc = \" Intro\"] #[doc = \"/slash\"] pub struct Item;",
    "#[doc = \" Intro\"] #[r#doc = \" Extra\"] pub struct Item;",
    "#[doc = \" Intro\"] pub fn f<A, B>() { #![doc = \" Extra\"] }",
    "#[doc = \" Intro\"] pub fn g<A, B>() where A: Copy, B: Clone { #![doc = \" Extra\"] }",
  ] {
    let one = parsed(text);
    let printed = published(&one, 0).expect("a published text");
    assert!(printed.contains("#[doc = \" Intro\"]"), "{printed}");
    assert!(!printed.contains("///"), "{printed}");
  }

  // Mixing a plain doc line with a non-plain one (bidi control, raw `r#doc`) merges the
  // neighbouring literal doc run into one `#[cfg_attr(not(doctest), doc = "…")]` with
  // `#[allow(rustdoc::all)]` behind all outer attributes.
  for (text, expected) in [
    (
      "#[doc = \" Intro\"] #[doc = \" \\u{202e}bidi\"] pub struct Item;",
      "Intro\n\u{202e}bidi",
    ),
    (
      "#[doc = \" Intro\"] #[r#doc = \" [broken]\"] pub struct Item;",
      "Intro\n[broken]",
    ),
  ] {
    let one = parsed(text);
    let printed = published(&one, 0).expect("a published text");
    assert_eq!(
      printed.matches("allow(rustdoc::all)").count(),
      1,
      "{printed}"
    );
    assert_eq!(printed.matches("cfg_attr(").count(), 1, "{printed}");
    assert!(!printed.contains("///"), "{printed}");
    let reparsed = parsed(&printed);
    let literal = match &reparsed {
      Item::Struct(s) => &s.attrs,
      other => panic!("unexpected item: {other:?}"),
    }
    .iter()
    .find_map(|attr| match &attr.meta {
      syn::Meta::List(list) if list.path.is_ident("cfg_attr") => {
        let args = list
          .parse_args_with(
            syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
          )
          .ok()?;
        match args.iter().nth(1)? {
          syn::Meta::NameValue(nv) => match &nv.value {
            syn::Expr::Lit(syn::ExprLit {
              lit: syn::Lit::Str(s),
              ..
            }) => Some(s.value()),
            _ => None,
          },
          _ => None,
        }
      }
      _ => None,
    })
    .expect("merged doc literal");
    assert_eq!(literal, expected);
  }

  // A non-plain inner `#![doc = "…"]` inside a generic function stays an inner guarded attribute
  // while `#[allow(rustdoc::all)]` stands once behind the function's outer attributes.
  let inner_fn = parsed("#[doc = \" Intro\"] pub fn f<A, B>() { #![doc = \" [broken]\"] }");
  let printed = published(&inner_fn, 0).expect("a published text");
  assert_eq!(
    printed.matches("allow(rustdoc::all)").count(),
    1,
    "{printed}"
  );
  assert_eq!(printed.matches("cfg_attr(").count(), 1, "{printed}");
  assert!(printed.contains("#[doc = \" Intro\"]"), "{printed}");
  assert!(
    printed.contains("#![cfg_attr(not(doctest), doc = \"[broken]\")]"),
    "{printed}"
  );
}

#[test]
fn non_plain_docs_place_allow_once_on_outermost_and_preserve_doc_options() {
  // Outermost struct with plain own doc and two non-plain fields gets one `#[allow(rustdoc::all)]`
  // behind all outer attributes on the struct, while plain docs stay `///` and `#[doc(hidden)]`
  // stays untouched.
  let one = parsed(
    "#[doc = \" Plain struct.\"] #[doc(hidden)] pub struct S { \
       #[doc = \" Plain field.\"] pub a: i32, \
       #[doc = \" See [x].\"] pub b: i32, \
       #[doc = \" URL https://example.org\"] pub c: i32, \
     }",
  );
  let printed = published(&one, 0).expect("a published text");
  assert_eq!(
    printed.matches("allow(rustdoc::all)").count(),
    1,
    "{printed}"
  );
  assert!(printed.contains("/// Plain struct."), "{printed}");
  assert!(printed.contains("/// Plain field."), "{printed}");
  assert!(printed.contains("#[doc(hidden)]"), "{printed}");
  assert!(
    printed.find("#[doc(hidden)]").unwrap() < printed.find("#[allow(rustdoc::all)]").unwrap(),
    "allow(rustdoc::all) must stand behind all outer attributes:\n{printed}"
  );
  assert_eq!(printed.matches("cfg_attr(").count(), 2, "{printed}");

  // Idempotent: printing the already-normalized item changes nothing.
  let reparsed = parsed(&printed);
  assert_eq!(published(&reparsed, 0).as_deref(), Some(printed.as_str()));

  // Non-literal `#[doc = include_str!(...)]` and hook `#[cfg_attr(..., doc = ...)]` end a literal
  // doc run and stay untouched at their place.
  let expr_doc = parsed("#[doc = include_str!(\"a.md\")] pub struct E;");
  let expr_printed = published(&expr_doc, 0).expect("expr doc prints");
  assert!(
    !expr_printed.contains("allow(rustdoc::all)"),
    "{expr_printed}"
  );
  assert!(expr_printed.contains("include_str!"), "{expr_printed}");

  let cond_doc = parsed(
    "#[cfg_attr(feature = \"extra\", allow(dead_code), doc = \"See [missing]\")] pub struct C;",
  );
  let cond_printed = published(&cond_doc, 0).expect("cond doc prints");
  assert!(
    !cond_printed.contains("allow(rustdoc::all)"),
    "{cond_printed}"
  );
  assert!(cond_printed.contains("allow(dead_code)"), "{cond_printed}");
}

#[test]
fn token_level_doc_normalizer_preserves_tokens_order_and_refusals() {
  use proc_macro2::{Punct, Spacing, TokenStream, TokenTree};

  // 1. `Item::Verbatim` with joint `>>` preserves exact spacing for derives even when a doc runs
  // through normalization.
  let verbatim_src = "#[doc = \"[X]\"] #[derive(D)] struct S(Vec<Vec<u8>>);";
  let verbatim_tokens: TokenStream = verbatim_src.parse().expect("lex verbatim");
  let verbatim_item = Item::Verbatim(verbatim_tokens.clone());
  let printed = item(&verbatim_item, &verbatim_tokens, 0).expect("verbatim prints");
  assert!(printed.contains("Vec<Vec<u8>>"), "{printed}");
  assert!(!printed.contains("Vec<Vec<u8> >"), "{printed}");
  assert!(printed.contains("#[derive(D)]"), "{printed}");
  assert!(
    printed.find("#[derive(D)]").unwrap() < printed.find("#[allow(rustdoc::all)]").unwrap(),
    "{printed}"
  );

  // 2. A joint `/` before `*` stays refused even when the item also has a non-plain doc block.
  let mut bad_body = TokenStream::new();
  bad_body.extend(quote::quote!(let _ = n));
  bad_body.extend([
    TokenTree::Punct(Punct::new('/', Spacing::Joint)),
    TokenTree::Punct(Punct::new('*', Spacing::Alone)),
  ]);
  bad_body.extend(quote::quote!(p;));
  let bad_tokens = quote::quote! {
    #[doc = "[X]"]
    fn bad(n: i32, p: &i32) { #bad_body }
  };
  let bad_item: Item = syn::parse2(bad_tokens.clone()).expect("syn parses n / *p");
  assert!(
    item(&bad_item, &bad_tokens, 0).is_none(),
    "joint `/` before `*` must remain refused"
  );

  // 3. A later `#[warn(...)]` does not defeat `#[allow(rustdoc::all)]` because allow stands behind
  // all outer attributes; inner `#![warn(...)]` likewise gets `#![allow(rustdoc::all)]` behind it.
  let warned =
    parsed("#[warn(rustdoc::broken_intra_doc_links)] #[doc = \" [Missing]\"] pub struct W;");
  let printed = published(&warned, 0).expect("warned prints");
  assert!(
    printed
      .find("#[warn(rustdoc::broken_intra_doc_links)]")
      .unwrap()
      < printed.find("#[allow(rustdoc::all)]").unwrap(),
    "{printed}"
  );

  // 4. An unspaced hook fragment `"tail"` starts a new run so it does not change leading-space
  // removal on the spaced description before it.
  let hook_tail =
    parsed("#[doc = \" first\"] #[doc = \" [Missing]\"] #[doc = \"tail\"] pub struct T;");
  let printed = published(&hook_tail, 0).expect("hook tail prints");
  assert!(
    printed.contains("doc = \"first\\n[Missing]\""),
    "spaced run must strip its 1-space prefix:\n{printed}"
  );
  assert!(
    printed.contains("#[doc = \"tail\"]") || printed.contains("///tail"),
    "unspaced plain tail stays intact:\n{printed}"
  );

  // 5. Attribute order is never reordered across unrelated attributes or `#[doc = include_str!()]`.
  let ordered =
    parsed("#[doc = \" [A]\"] #[probe] #[doc = include_str!(\"more.md\")] pub struct O;");
  let printed = published(&ordered, 0).expect("ordered prints");
  let a_pos = printed.find("doc = \"[A]\"").expect("guarded [A]");
  let probe_pos = printed.find("#[probe]").expect("#[probe]");
  let inc_pos = printed.find("include_str!").expect("include_str!");
  let allow_pos = printed.find("#[allow(rustdoc::all)]").expect("allow");
  assert!(
    a_pos < probe_pos && probe_pos < inc_pos && inc_pos < allow_pos,
    "attribute order changed:\n{printed}"
  );

  // 6. Idempotent on mixed plain + pre-existing `cfg_attr(not(doctest), doc = ...)`: second pass
  // produces the exact same output as the first.
  let pre_cfg =
    parsed("#[doc = \" A\"] #[cfg_attr(not(doctest), doc = \"B\", doc = \"C\")] pub struct I;");
  let pass1 = published(&pre_cfg, 0).expect("pass 1");
  let reparsed = parsed(&pass1);
  let pass2 = published(&reparsed, 0).expect("pass 2");
  assert_eq!(pass1, pass2);

  // 7. Macro arguments are never entered or rewritten.
  let macro_item = parsed("my_macro!(#[doc = \" [Missing]\"] struct Inner;);");
  let printed = published(&macro_item, 0).expect("macro item prints");
  assert!(!printed.contains("cfg_attr"), "{printed}");
  assert!(!printed.contains("allow(rustdoc::all)"), "{printed}");

  // 8. Modules with bodies are walked through so their items are outermost.
  let inline_mod = parsed("pub mod m { #[doc = \" [Missing]\"] pub struct S; pub struct P; }");
  let printed = published(&inline_mod, 0).expect("inline mod prints");
  assert!(
    printed.find("pub mod m").unwrap() < printed.find("#[allow(rustdoc::all)]").unwrap(),
    "allow should sit on inner item, not on module:\n{printed}"
  );
}

#[test]
fn two_passes_over_every_golden_are_identical() {
  // Running `print::item` a second time over every top-level item of every golden file must
  // produce the exact same tokens and printed text (idempotence).
  let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
  let mut goldens: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
    .expect("read golden dir")
    .filter_map(|e| e.ok().map(|e| e.path()))
    .filter(|p| p.extension().is_some_and(|ext| ext == "rs"))
    .collect();
  goldens.sort();
  assert!(goldens.len() >= 24, "expected all goldens: {goldens:?}");

  for path in goldens {
    let source = std::fs::read_to_string(&path).expect("read golden");
    let file = syn::parse_file(&source).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
    for top in &file.items {
      let tokens = top.to_token_stream();
      let pass1 =
        item(top, &tokens, 0).unwrap_or_else(|| panic!("pass 1 failed in {}", path.display()));
      let reparsed = syn::parse_str::<Item>(&pass1)
        .unwrap_or_else(|e| panic!("reparse pass 1 in {}: {e}\n{pass1}", path.display()));
      let reparsed_tokens: proc_macro2::TokenStream = pass1
        .parse()
        .unwrap_or_else(|e| panic!("relex pass 1 in {}: {e}\n{pass1}", path.display()));
      let pass2 = item(&reparsed, &reparsed_tokens, 0)
        .unwrap_or_else(|| panic!("pass 2 failed in {}", path.display()));
      assert_eq!(
        pass1,
        pass2,
        "second pass changed output in {}",
        path.display()
      );
      assert_eq!(
        super::docs::rewrite(&reparsed_tokens).map(|t| t.to_string()),
        None,
        "second doc rewrite must be a no-op in {}",
        path.display()
      );
    }
  }
}

#[test]
fn a_joint_slash_before_a_star_is_no_source() {
  // A `/` joint to what follows, before `*`, which every writer writes as `/*`, the start of a
  // comment that rustc refuses or that swallows the macro's input.
  let slash = quote::quote!(/=).into_iter().next().expect("a slash");
  let probe: Item = parse_quote!(
    probe!(#slash *);
  );
  assert!(published(&probe, 0).is_none());
}

#[test]
fn prettyplease_on_an_opaque_attribute_is_refused_by_rustc() {
  // What prettyplease prints of an opaque attribute's `# "x"` and `name #arg`, which the boundary
  // never lets it print: a guarded string and a reserved prefix.
  let opaque = parsed("#[cfg_attr(any(), dummy(# \"x\", name #arg))] pub struct S;");
  let file = syn::File {
    shebang: None,
    frontmatter: None,
    attrs: Vec::new(),
    items: vec![opaque],
  };
  assert!(lexer::lex(&prettyplease::unparse(&file)).is_none());
}

#[test]
fn an_allowlisted_items_text_passes_rustcs_lexer() {
  // Each typed built-in among the attributes, and literals and lifetimes that hold `#`, `"` and `'`
  // themselves: whichever printer publishes each, its text passes rustc's lexer.
  for text in [
    "#[doc = \"a # \\\"b\\\" ## c\"] pub struct D;",
    "#[doc(alias = \"q#\")] pub struct A;",
    "#[derive(Debug, Clone)] #[repr(C, align(8))] pub struct R { a: u8 }",
    "#[cfg(all(feature = \"a\", not(feature = \"b\")))] pub struct F;",
    "#[allow(clippy::pedantic)] #[warn(missing_docs)] #[deny(unsafe_code)] #[forbid(unused)] \
     pub struct L;",
    "#[expect(dead_code, reason = \"x # y\")] #[deprecated(since = \"1\", note = \"z#\")] \
     pub struct E;",
    "#[must_use = \"use it\"] #[inline(always)] pub fn m() -> u8 { 1 }",
    "#[non_exhaustive] pub enum N { A }",
    "pub const S: &str = \"#\\\"\";",
    "pub const R: &str = r#\"x\"#;",
    "pub const B: &[u8] = br##\"y\"##;",
    "pub const C: char = '#';",
    "pub fn f<'a>(x: &'a u8) -> &'a u8 { 'outer: loop { break 'outer x; } }",
  ] {
    let one = parsed(text);
    assert!(printable(&one), "{text}");
    assert!(pretty(&one, 0).is_some(), "{text}");
    let printed = published(&one, 0).expect("a published text");
    assert!(lexer::lex(&printed).is_some(), "{printed}");
  }
}

#[test]
fn a_published_file_passes_rustcs_lexer() {
  // The golden, a whole file as morandi-codegen publishes it, no shebang before it.
  let golden = include_str!("../../tests/golden/empty.rs");
  assert!(!golden.starts_with("#!"));
  assert!(lexer::lex(golden).is_some());
}

#[test]
fn a_joint_mark_ending_an_items_stream_is_published() {
  use proc_macro2::{Punct, Spacing, TokenTree};
  // A hook's `Item::Verbatim` of `struct A` and a `;` held `Joint` that
  // nothing follows, where rustc hands a macro `Alone` and the published text reads `Alone`.
  let mut tokens = quote::quote!(struct A);
  tokens.extend([TokenTree::Punct(Punct::new(';', Spacing::Joint))]);
  let one = Item::Verbatim(tokens.clone());
  let text = item(&one, &tokens, 0).expect("the item is published");
  assert_eq!(text, "struct A;\n");
  let flat: Vec<_> = lexer::lex(&text)
    .expect("a lexed text")
    .into_iter()
    .map(|(flat, _)| flat)
    .collect();
  assert_eq!(flat.last(), Some(&lexer::Flat::Punct(';', false)));

  // A `Joint` mark before another mark is still exact: `=` `Joint` before `>` is not `= >`.
  let mut tokens = quote::quote!(struct A);
  tokens.extend([
    TokenTree::Punct(Punct::new('=', Spacing::Joint)),
    TokenTree::Punct(Punct::new('>', Spacing::Alone)),
  ]);
  let text = item(&Item::Verbatim(tokens.clone()), &tokens, 0).expect("published");
  assert_eq!(text, "struct A =>\n");
}

#[test]
fn an_ascii_identifier_never_reaches_the_nfc_check() {
  use super::{CHECKED, Unspellable, unspellable};
  let checked = || CHECKED.with(std::cell::Cell::get);
  let tokens = |text: &str| -> proc_macro2::TokenStream { text.parse().expect("tokens") };

  let before = checked();
  assert!(unspellable(&tokens("struct A<'a> { r#type: &'a B_2 }")).is_none());
  assert_eq!(
    checked(),
    before,
    "an ASCII name is NFC, and is not checked"
  );

  // A name with a character outside ASCII is checked: in NFC it is kept, and not, it is refused.
  assert!(unspellable(&tokens("struct caf\u{e9};")).is_none());
  assert_eq!(checked(), before + 1);
  assert!(matches!(
    unspellable(&tokens("m!(r#cafe\u{301});")),
    Some(Unspellable::NotNfc(name)) if name == "r#cafe\u{301}"
  ));
  assert!(matches!(
    unspellable(&tokens("m!('cafe\u{301});")),
    Some(Unspellable::NotNfc(_))
  ));
  assert_eq!(checked(), before + 3);
}

/// What a doc shows is judged as an item of the output is: prettyplease never sees what it may not print,
/// and what the base writes for the body is no reason to keep the rest from it.
#[cfg(feature = "resolver")]
#[test]
fn a_shown_item_passes_the_same_guard() {
  use super::{PRINTED, shown};
  let printed = || PRINTED.with(std::cell::Cell::get);

  let before = printed();
  let text = shown(&parse_quote!(
    impl A for S { fn a(&self) -> E<{ #[cfg(any())] macro_rules! m { x } 0 }> { todo!() } }
  ));
  assert!(text.contains("macro_rules"), "{text}");
  assert_eq!(printed(), before);

  let text = shown(&parse_quote!(impl A for S { async fn a(&self) -> E<{ 1 }> { todo!() } }));
  assert_eq!(
    text,
    "impl A for S {\n    async fn a(&self) -> E<{ 1 }> {\n        todo!()\n    }\n}\n"
  );
  assert_eq!(printed(), before + 1);
}
