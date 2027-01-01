use std::{fmt::Write as _, process::Command};

use morandi_compiler::graphqlx::{Def, Layout, Limits, Options, Package, SourceFile, Tier, schema};
use quote::ToTokens;
use syn::parse_quote;
use vitrina_codegen::{FieldIdent, FieldModel, StructModel, StructShape};

use super::{attribute, inline_code_span, is_plain, lines};
use crate::{
  Accessor, ArgumentOptions, Base, CodegenOptions, GenCx, Generator, Item, Items, TypeFacts,
  build::Schema,
};

/// Extracts the single string literal inside `#[cfg_attr(not(doctest), doc = "…")]` (or `#![…]`).
fn cfg_attr_doc_literal(attrs: &[syn::Attribute]) -> Option<String> {
  attrs.iter().find_map(|attr| {
    let syn::Meta::List(list) = &attr.meta else {
      return None;
    };
    if !list.path.is_ident("cfg_attr") {
      return None;
    }
    let args = list
      .parse_args_with(syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated)
      .ok()?;
    let mut iter = args.iter();
    let _pred = iter.next()?;
    let syn::Meta::NameValue(nv) = iter.next()? else {
      return None;
    };
    if !nv.path.is_ident("doc") {
      return None;
    }
    match &nv.value {
      syn::Expr::Lit(syn::ExprLit {
        lit: syn::Lit::Str(s),
        ..
      }) => Some(s.value()),
      _ => None,
    }
  })
}

/// Extracts all plain `#[doc = "…"]` (or `#![doc = "…"]`) literal values.
fn plain_doc_literals(attrs: &[syn::Attribute]) -> Vec<String> {
  attrs
    .iter()
    .filter_map(|attr| match &attr.meta {
      syn::Meta::NameValue(nv) if nv.path.is_ident("doc") => match &nv.value {
        syn::Expr::Lit(syn::ExprLit {
          lit: syn::Lit::Str(s),
          ..
        }) => Some(s.value()),
        _ => None,
      },
      _ => None,
    })
    .collect()
}

/// Counts `#[allow(rustdoc::all)]` / `#![allow(rustdoc::all)]` attributes on `attrs`.
fn rustdoc_allow_count(attrs: &[syn::Attribute]) -> usize {
  attrs
    .iter()
    .filter(|attr| {
      let syn::Meta::List(list) = &attr.meta else {
        return false;
      };
      list.path.is_ident("allow") && list.tokens.to_string().replace(' ', "") == "rustdoc::all"
    })
    .count()
}

#[test]
fn is_plain_classifies_every_trigger() {
  for plain in [
    "",
    "\n",
    "Plain prose.",
    "Line one.\n\nLine two.",
    "Inline `code` and `` `nested` ``.",
    "Two  spaces are plain.",
    "  Two leading spaces.",
    "a:b / c and a:/b",
    "caf\u{e9} \u{2014} \u{2026}",
    "It's fine.",
  ] {
    assert!(is_plain(plain), "expected plain: {plain:?}");
  }

  for non_plain in [
    "```",
    "a```b",
    "~~~",
    "a~~~b",
    "\t",
    "a\tb",
    "   ",
    "a   b",
    "Intro\n\n   assert!(false);",
    "\r",
    "a\r\nb",
    "a\u{00A0}b",
    "a\u{2003}b",
    "a\u{000B}b",
    "a\u{000C}b",
    "a\u{3000}b",
    " ",
    "trailing ",
    "line \nnext",
    "line\n ",
    "[link]",
    "a<b",
    "a|b",
    "http://example.org",
    "xhttps://example.org",
    "://",
    ":://",
    "safe\u{202e}unsafe",
    "isolate \u{2066}x\u{2069}",
  ] {
    assert!(!is_plain(non_plain), "expected non-plain: {non_plain:?}");
  }
}

#[test]
fn inline_code_span_neutralizes_newlines_and_backticks() {
  assert_eq!(inline_code_span("10"), "`10`");
  assert_eq!(inline_code_span("`a`"), "`` `a` ``");
  let multiline = "\"\"\"\n```rust\ncompile_error!(\"boom\");\n```\n\"\"\"";
  let encoded = inline_code_span(multiline);
  assert!(!encoded.contains('\n'), "{encoded}");
  assert!(!encoded.contains('\r'), "{encoded}");
  assert!(
    encoded.starts_with("````") && encoded.ends_with("````"),
    "{encoded}"
  );
}

#[test]
fn an_item_says_where_it_is_defined() {
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new(
      "schema.graphqlx",
      "\"A root type.\"\ntype Described { a: Int }\ntype Bare { a: Int }\n",
    )])
    .with_dependencies(["geo"]);
  let geo: Package<&str> =
    Package::new("geo", Layout::Flat, Tier::Std).with_files([SourceFile::new(
      "schema.graphqlx",
      "\"A point.\"\ntype Point { x: Int }\ntype Line { y: Int }\n",
    )]);
  let generator =
    Base::new(CodegenOptions::new().with_waived([schema::MISSING_QUERY_ROOT_OPERATION_TYPE]));
  let schema = Schema::new(&generator, &root, core::slice::from_ref(&geo));
  let output = schema.generate(&schema.analyze(&Limits::new(), &Options::new()));
  let file = output
    .file()
    .unwrap_or_else(|| panic!("no file: {:#?}", output.diagnostics()));

  let file = syn::parse_file(file).expect("the file parses");
  let structs: Vec<&syn::ItemStruct> = file
    .items
    .iter()
    .filter_map(|item| match item {
      syn::Item::Mod(module) => module.content.as_ref(),
      _ => None,
    })
    .flat_map(|(_, items)| items)
    .filter_map(|item| match item {
      syn::Item::Struct(item) => Some(item),
      _ => None,
    })
    .collect();
  let docs = |name: &str| -> Vec<String> {
    let item = structs
      .iter()
      .find(|item| item.ident == name)
      .unwrap_or_else(|| panic!("no struct `{name}`"));
    plain_doc_literals(&item.attrs)
      .into_iter()
      .map(|s| s.trim().to_owned())
      .collect()
  };
  assert_eq!(
    docs("Described"),
    ["A root type.", "", "Defined at `schema.graphqlx:2:6`."]
  );
  assert_eq!(docs("Bare"), ["Defined at `schema.graphqlx:3:6`."]);
  assert_eq!(
    docs("Point"),
    [
      "A point.",
      "",
      "Defined at `schema.graphqlx:2:6` in package `geo`."
    ]
  );
  assert_eq!(
    docs("Line"),
    ["Defined at `schema.graphqlx:3:6` in package `geo`."]
  );
}

#[test]
fn linear_time_on_adversarial_nested_inputs() {
  const N: usize = 2_000;
  // Nested quoted lists: previously quadratic under Markdown rewriting.
  let mut quoted_lists = String::from("> ");
  for _ in 0..N {
    quoted_lists.push_str("- ");
  }
  quoted_lists.push_str("    first\n");
  for _ in 0..N {
    quoted_lists.push_str(">\n");
  }
  quoted_lists.push_str("> ");
  for _ in 0..(2 * N + 4) {
    quoted_lists.push(' ');
  }
  quoted_lists.push_str("last");

  // Repeated code spans inside external links.
  let repeated_links = "[`x`](https://example.org) ".repeat(5_000);

  // Deeply nested brackets.
  let nested_brackets = format!("{}a{}", "[".repeat(10_000), "](https://x.y)".repeat(10_000));

  for input in [quoted_lists, repeated_links, nested_brackets] {
    let expected = input.clone();
    let printed = std::thread::Builder::new()
      .name(String::from("docs-linear-scan"))
      .stack_size(256 * 1024)
      .spawn(move || {
        assert!(!is_plain(&input));
        let attrs: Vec<syn::Attribute> = lines(&input).iter().map(|l| attribute(l)).collect();
        let item = syn::Item::Struct(syn::ItemStruct {
          attrs,
          vis: syn::Visibility::Public(Default::default()),
          struct_token: Default::default(),
          ident: syn::Ident::new("S", proc_macro2::Span::call_site()),
          generics: Default::default(),
          fields: syn::Fields::Unit,
          semi_token: Some(Default::default()),
        });
        let tokens = item.to_token_stream();
        crate::print::item(&item, &tokens, 0).expect("prints")
      })
      .expect("spawn 256 KiB thread")
      .join()
      .expect("completed in linear time without stack overflow");

    assert!(
      printed.len() <= expected.len() * 2 + 256,
      "expected linear output size, got {} bytes for {} byte input",
      printed.len(),
      expected.len()
    );
    let reparsed: syn::ItemStruct = syn::parse_str(&printed).expect("reparse");
    assert_eq!(
      cfg_attr_doc_literal(&reparsed.attrs).as_deref(),
      Some(expected.as_str())
    );
    assert_eq!(rustdoc_allow_count(&reparsed.attrs), 1);
  }
}

/// Minimal `vitrina` runtime stub so generated trees compile and pass `rustdoc` verbatim in a
/// single self-contained file without external crate artifacts.
const VITRINA_STUB: &str = r#"
#[allow(missing_docs)]
pub mod vitrina_stub {
  pub trait Nullness<Scope> {
    type NonNull;
  }
  impl<Scope> Nullness<Scope> for i32 { type NonNull = Self; }
  impl<Scope> Nullness<Scope> for bool { type NonNull = Self; }
  impl<Scope, T: Nullness<Scope>> Nullness<Scope> for Option<T> { type NonNull = T::NonNull; }

  pub trait Viewable {
    type View<'a> where Self: 'a;
    type Ref<'a> where Self: 'a;
    fn view(&self) -> Self::View<'_>;
    fn view_ref(&self) -> Self::Ref<'_>;
  }
  pub trait ViewableMut: Viewable {
    type ViewMut<'a> where Self: 'a;
    type RefMut<'a> where Self: 'a;
    fn view_mut(&mut self) -> Self::ViewMut<'_>;
    fn view_ref_mut(&mut self) -> Self::RefMut<'_>;
  }
  pub trait ConstViewable: Viewable {
    type Viewer;
    const VIEWER: Self::Viewer;
  }
  pub trait ConstViewableMut: ViewableMut {
    type ViewerMut;
    const VIEWER_MUT: Self::ViewerMut;
  }
  pub trait ConstOptionViewable: Viewable {
    type OptionViewer;
    const OPTION_VIEWER: Self::OptionViewer;
  }
  pub trait ConstOptionViewableMut: ViewableMut {
    type OptionViewerMut;
    const OPTION_VIEWER_MUT: Self::OptionViewerMut;
  }

  pub struct CopyViewer<T>(core::marker::PhantomData<T>);
  impl<T> CopyViewer<T> { pub const fn new() -> Self { Self(core::marker::PhantomData) } }
  pub struct RefViewer<T>(core::marker::PhantomData<T>);
  impl<T> RefViewer<T> { pub const fn new() -> Self { Self(core::marker::PhantomData) } }
  pub struct RefMutViewer<T>(core::marker::PhantomData<T>);
  impl<T> RefMutViewer<T> { pub const fn new() -> Self { Self(core::marker::PhantomData) } }
  pub struct OptionCopyViewer<T>(core::marker::PhantomData<T>);
  impl<T> OptionCopyViewer<T> { pub const fn new() -> Self { Self(core::marker::PhantomData) } }
  pub struct OptionRefViewer<T>(core::marker::PhantomData<T>);
  impl<T> OptionRefViewer<T> { pub const fn new() -> Self { Self(core::marker::PhantomData) } }
  pub struct OptionRefMutViewer<T>(core::marker::PhantomData<T>);
  impl<T> OptionRefMutViewer<T> { pub const fn new() -> Self { Self(core::marker::PhantomData) } }

  pub mod __private {
    pub struct Cow<'a, T: ?Sized>(&'a T);
    pub fn cow_as_str<'a>(c: &Cow<'a, str>) -> &'a str { c.0 }
    pub fn into_owned_str(_: Cow<'_, str>) -> Cow<'static, str> { Cow("") }
    pub fn take_default<T: Default>(slot: &mut T) -> T {
      core::mem::replace(slot, T::default())
    }
    pub const fn __assert_optional<T>() {}
  }
}
"#;

/// Encodes `s` as a GraphQL single-line string literal so every control/whitespace character
/// reaches the schema parser verbatim.
fn gql_str(s: &str) -> String {
  let mut out = String::with_capacity(s.len() + 2);
  out.push('"');
  for ch in s.chars() {
    match ch {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      c if c.is_control() || (c as u32) >= 0x80 => {
        let code = c as u32;
        if code <= 0xFFFF {
          let _ = write!(out, "\\u{code:04X}");
        } else {
          let _ = write!(out, "\\u{{{code:X}}}");
        }
      }
      c => out.push(c),
    }
  }
  out.push('"');
  out
}

struct TempDir(std::path::PathBuf);

impl TempDir {
  fn new(prefix: &str) -> Self {
    let unique = format!(
      "{prefix}-{}-{}",
      std::process::id(),
      std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
    );
    let path = std::env::temp_dir().join(unique);
    std::fs::create_dir_all(&path).expect("create temp dir");
    Self(path)
  }
}

impl Drop for TempDir {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.0);
  }
}

/// Custom generator adding hook-supplied `r#doc` field attributes and a generic function with
/// inner `#![doc = ...]` attributes beside the base items.
struct HookedBase {
  base: Base,
}

impl Generator for HookedBase {
  type Options = CodegenOptions;

  fn options(&self) -> &CodegenOptions {
    self.base.options()
  }

  fn field(
    &self,
    cx: &mut GenCx<'_, '_>,
    owner: Def<'_>,
    field: morandi_compiler::graphqlx::Member<'_>,
  ) -> Option<FieldModel> {
    let mut model = self.base.field(cx, owner, field)?;
    if field.name() == "rawDocPlain" {
      model.push_attr(parse_quote!(#[r#doc = " Extra"]));
    } else if field.name() == "rawDocNonPlain" {
      model.push_attr(parse_quote!(#[r#doc = " [broken]"]));
    }
    Some(model)
  }

  fn extra_items(&self, cx: &mut GenCx<'_, '_>, def: Def<'_>) -> Items {
    let mut items = self.base.extra_items(cx, def);
    if def.name() == "Query" {
      let at = def.location();
      items.push(Item::syn(
        at,
        parse_quote! {
          #[doc = " Intro"]
          pub fn hook_plain_inner<A, B>() {
            #![doc = " Extra"]
          }
        },
      ));
      items.push(Item::syn(
        at,
        parse_quote! {
          #[doc = " Intro"]
          pub fn hook_nonplain_inner<A, B>() {
            #![doc = " See [broken]\n\n```rust\nassert!(false);\n```"]
          }
        },
      ));
      items.push(Item::syn(
        at,
        parse_quote! {
          #[warn(rustdoc::broken_intra_doc_links)]
          #[doc = " See [broken_warn]"]
          pub struct HookWarned;
        },
      ));
      items.push(Item::syn(
        at,
        parse_quote! {
          #[doc = " first"]
          #[doc = " [Missing]"]
          #[doc = "tail"]
          pub struct HookTail;
        },
      ));
    }
    items
  }
}

#[test]
fn end_to_end_verbatim_docs_pass_rustdoc_deny_warnings_and_run_zero_doctests() {
  // Adversarial CommonMark, whitespace, link, HTML, table, and attribute-mixing descriptions
  // placed on items, fields (including vitrina accessors and TypeFacts/hook attrs), variants,
  // and modules in one generated file so rustdoc runs twice total (-D warnings and --test).
  let nested_quoted_lists = {
    let n = 40;
    let mut s = String::from("> ");
    for _ in 0..n {
      s.push_str("- ");
    }
    s.push_str("    first\n");
    for _ in 0..n {
      s.push_str(">\n");
    }
    s.push_str("> ");
    for _ in 0..(2 * n + 4) {
      s.push(' ');
    }
    s.push_str("last");
    s
  };
  let repeated_links = "[`x`](https://example.org) ".repeat(100);

  let cases: Vec<(&str, String)> = vec![
    // Whitespace, tables, URLs, indented code, links, raw/inner docs, and language fences:
    ("c01_nbsp_indent", "Intro\n\n   \u{00A0}\n    assert!(false);".into()),
    ("c02_nbsp_tilde", "~~~text\n~~~\u{00A0}\n~~~rust\nassert!(false);\n~~~".into()),
    ("c03_typefacts_shift", "Intro\n\n   assert!(false);".into()),
    ("c04_table_url", "| URL |\n| --- |\n|https://example.org|".into()),
    ("c05_table_excess", "| Value |\n| --- |\n| first | second |".into()),
    ("c06_bare_url_prefix", "xhttps://example.org".into()),
    ("c07_nested_quoted_lists", nested_quoted_lists),
    ("c08_indented_code", "    # example\n    *literal*".into()),
    (
      "c09_links",
      "[guide](./guide.html) [site](HTTPS://example.org) <ftp://example.org/file>\n\n[guide][g]\n\n[g]: https://example.org".into(),
    ),
    ("c10_raw_doc_plain", "Intro".into()),
    ("c11_raw_doc_nonplain", "Intro\n\n   assert!(false);".into()),
    ("c12_repeated_links", repeated_links),
    ("c13_tilde_json", "~~~json\n{\"a\":1}\n~~~".into()),
    // Fences, HTML blocks, nested containers, bidi controls, and mailto/fragment links:
    (
      "e01_fences",
      "```\ncompile_error!(\"untagged\");\n```\n\n```rust\ncompile_error!(\"rust\");\n```\n\n```,\ncompile_error!(\"comma\");\n```\n\n```{}\ncompile_error!(\"braces\");\n```\n\n```class=demo\ncompile_error!(\"class\");\n```\n\n```no-run\ncompile_error!(\"hyphen\");\n```\n\n```edition=2024\ncompile_error!(\"edition\");\n```\n\n   ```rust\n   compile_error!(\"indented-fence\");\n   ```\n\n    compile_error!(\"top-indented\");".into(),
    ),
    (
      "e02_html_blocks",
      "<!--\n```rust\ncompile_error!(\"comment-fence\");\n```\n-->\n\n<!--\n\n    compile_error!(\"comment-indented\");\n\n-->\n\n<pre>\n```rust\ncompile_error!(\"pre-fence\");\n```\n</pre>\n\n<script>\n\n    compile_error!(\"script-indented\");\n\n</script>\n\n<![CDATA[\n```rust\ncompile_error!(\"cdata-fence\");\n```\n]]>\n\n<?xml version=\"1.0\"?>\n```rust\ncompile_error!(\"pi-fence\");\n```\n?>\n\n<div>\n```rust\ncompile_error!(\"div-fence\");\n```\n</div>".into(),
    ),
    (
      "e03_inline_links",
      "[high], [see [high risk]](https://example.org), [![alt [1]](https://example.org/a.png)](https://example.org), [![alt](logo)](https://example.org), [`a](b`](https://example.org), [see \\]](https://example.org), [path\\\\](https://example.org), [https://example.org](https://example.org), [bare](NoSuchType), https://example.org/a_(b)., <span>[x]</span>, <Vec<T>>, See[^note].\n\n[^note]: Details [here].".into(),
    ),
    ("e04_right_shift_apos", "Intro\n\n   assert!(false); // it's indented!".into()),
    ("e05_right_shift_bidi", "Intro\n\n   assert!(false); // \u{202e}bidi".into()),
    ("e06_left_shift_apos", "It's fine\n    ~~~rust\n    assert!(false);\n    ~~~".into()),
    ("e07_left_shift_bidi", "\u{202e}Intro\n    ~~~rust\n    assert!(false);\n    ~~~".into()),
    (
      "e08_nested_containers",
      "- > - > ```rust\n  >   > compile_error!(\"nested-fence\");\n  >   > ```\n- >     compile_error!(\"nested-indented\");".into(),
    ),
    ("e09_entity_tag", "```r&#117;st\ncompile_error!(\"entity-rust\");\n```".into()),
    (
      "e10_nested_comments",
      "<!--\n~~~text\n-->\n~~~~text\n~~~\n<!--\n~~~text\n-->\n~~~~text\n~~~\n<!--\n~~~rust\nassert!(false);\n~~~\n-->".into(),
    ),
    (
      "e11_css_and_exotic_fences",
      "~~~{.example}\nassert!(false);\n~~~\n\n~~~E0308\nassert!(false);\n~~~\n\n~~~rust2021\nassert!(false);\n~~~\n\n~~~shouldpanic\nassert!(false);\n~~~\n\n~~~#a\nassert!(false);\n~~~\n\n~~~+a\nassert!(false);\n~~~\n\n~~~E+123\nassert!(false);\n~~~\n\n~~~standalone\nx\n~~~".into(),
    ),
    ("e12_pre_fence", "<pre>\n~~~text\n[x]\n~~~\n</pre>".into()),
    ("e13_angle_edges", "<!--a@b.c-->\n\nInline <!--a@b.c--> and <[Missing]@a.b>.".into()),
    ("e14_indented_fence", " Intro\n    ~~~rust\n    assert!(false);\n    ~~~".into()),
    ("e15_fragment_link", "[see](Missing#section.one)".into()),
    (
      "e16_mailto",
      "[c](mailto:) [c](mailto:x) [c](mailto:a@b) [c](mailto:a:b) [c](mailto:a@b.c) [c](mailto:a@b.c?x=1)".into(),
    ),
    ("e17_crlf_and_trailing_space", "First line.\r\nSecond line ".into()),
  ];

  let mut schema_text = String::from(
    "use ^::codegen::rust\n\
     scalar Noted @extern(lang: \"rust\", type: \"i32\") @rust(copy: true)\n\n",
  );

  // Item docs (struct, alias, const, interface), field + accessor docs, argument docs:
  let _ = writeln!(schema_text, "{}", gql_str(&cases[0].1));
  schema_text.push_str("type Query {\n");
  schema_text.push_str("  \"Plain field description.\"\n  plainField: Int!\n");
  // Case 3: TypeFacts::with_field_attr("#[doc = \"Note\"]") on Noted scalar field
  let _ = writeln!(schema_text, "  {}", gql_str(&cases[2].1));
  schema_text.push_str("  notedField: Noted!\n");
  // Case 10: r#doc neighboring plain and non-plain
  schema_text.push_str("  \"Intro\"\n  rawDocPlain: Int!\n");
  let _ = writeln!(schema_text, "  {}", gql_str(&cases[10].1));
  schema_text.push_str("  rawDocNonPlain: Int!\n");
  // Field with arguments carrying a non-plain argument description
  let _ = writeln!(schema_text, "  {}", gql_str(&cases[14].1));
  let _ = writeln!(
    schema_text,
    "  withArg({} arg: Status = V_0): Status!",
    gql_str(&cases[15].1)
  );
  for (idx, (_, desc)) in cases.iter().enumerate() {
    let _ = writeln!(schema_text, "  {}", gql_str(desc));
    let _ = writeln!(schema_text, "  f_{idx}: Int!");
  }
  schema_text.push_str("}\n\n");

  // Enum + variants (every case on a variant, plus a plain variant)
  let _ = writeln!(schema_text, "{}", gql_str(&cases[1].1));
  schema_text.push_str("enum Status {\n");
  schema_text.push_str("  \"Plain variant.\"\n  PLAIN\n");
  for (idx, (_, desc)) in cases.iter().enumerate() {
    let _ = writeln!(schema_text, "  {}", gql_str(desc));
    let _ = writeln!(schema_text, "  V_{idx}");
  }
  schema_text.push_str("}\n\n");

  // @oneOf input object (value enum variants)
  let _ = writeln!(schema_text, "{}", gql_str(&cases[3].1));
  schema_text.push_str("input Pick @oneOf {\n");
  let _ = writeln!(schema_text, "  {}", gql_str(&cases[4].1));
  schema_text.push_str("  a: Int\n");
  let _ = writeln!(schema_text, "  {}", gql_str(&cases[8].1));
  schema_text.push_str("  b: Boolean\n");
  schema_text.push_str("}\n\n");

  // Interface + trait method doc
  let _ = writeln!(schema_text, "{}", gql_str(&cases[5].1));
  schema_text.push_str("interface Node {\n");
  let _ = writeln!(schema_text, "  {}", gql_str(&cases[6].1));
  schema_text.push_str("  id: Int!\n");
  schema_text.push_str("}\n\n");

  // Type alias and constant
  let _ = writeln!(schema_text, "{}", gql_str(&cases[7].1));
  schema_text.push_str("type AliasInt = Int!\n\n");
  let _ = writeln!(schema_text, "{}", gql_str(&cases[12].1));
  schema_text.push_str("const LIMIT: Int! = 7\n\n");

  // Modules: one plain module plus one module per case (items + modules!)
  schema_text.push_str(
    "\"Plain module.\"\nmod m_plain {\n  \"Plain item.\"\n  type PlainItem { x: Int! }\n}\n\n",
  );
  for (idx, (_, desc)) in cases.iter().enumerate() {
    let _ = writeln!(schema_text, "{}", gql_str(desc));
    let _ = writeln!(schema_text, "mod m_{idx} {{");
    let _ = writeln!(schema_text, "  {}", gql_str(desc));
    let _ = writeln!(schema_text, "  type Item_{idx} {{ x: Int! }}");
    schema_text.push_str("}\n");
  }

  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("schema.graphqlx", schema_text.as_str())]);
  let options = CodegenOptions::new()
    .with_vitrina(parse_quote!(crate::vitrina_stub))
    .with_arguments(Some(ArgumentOptions::new()))
    .with_accessors([Accessor::Set, Accessor::With])
    .with_type_facts([TypeFacts::of("i32").with_field_attr("#[doc = \"Note\"]")]);
  let generator = HookedBase {
    base: Base::new(options),
  };
  let schema = Schema::new(&generator, &root, &[]);
  let output = schema.generate(&schema.analyze(&Limits::new(), &Options::new()));
  let generated = output
    .file()
    .unwrap_or_else(|| panic!("no generated file: {:#?}", output.diagnostics()));

  // Plain items/fields/variants/modules stay `///`, while non-plain modules use outer
  // `#[cfg_attr(not(doctest), doc = ...)]` followed by `#[allow(rustdoc::all)]` before `pub mod`.
  assert!(
    generated.contains("/// Plain field description."),
    "{generated}"
  );
  assert!(generated.contains("/// Plain variant."), "{generated}");
  assert!(
    generated.contains("    /// Plain module.\n    pub mod m_plain {"),
    "{generated}"
  );
  assert!(
    generated.contains("#[allow(rustdoc::all)]\n    pub mod m_0 {"),
    "{generated}"
  );
  assert!(!crate::print::holds_controls(generated));
  assert!(crate::print::lexer::lex(generated).is_some());

  // Verify the printed file compiles and passes rustdoc -D warnings and rustdoc --test in ONE file.
  let dir = TempDir::new("morandi-codegen-verbatim-rustdoc");
  let gen_rs = dir.0.join("generated.rs");
  let lib_rs = dir.0.join("lib.rs");
  let rlib = dir.0.join("libverbatim_check.rlib");
  let doc_out = dir.0.join("doc");
  std::fs::write(&gen_rs, generated).expect("write generated.rs");

  let crate_src = format!(
    "#![deny(warnings)]\n\
     //! Verbatim rustdoc verification crate.\n\
     {VITRINA_STUB}\n\
     #[allow(dead_code, unused_qualifications, clippy::all)]\n\
     pub mod generated {{\n\
       include!(\"generated.rs\");\n\
     }}\n"
  );
  std::fs::write(&lib_rs, &crate_src).expect("write lib.rs");

  let rustc_bin = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
  let rustdoc_bin = std::env::var_os("RUSTDOC").unwrap_or_else(|| "rustdoc".into());

  let compile = Command::new(&rustc_bin)
    .args([
      "--edition=2024",
      "--crate-name",
      "verbatim_check",
      "--crate-type",
      "lib",
      "-o",
    ])
    .arg(&rlib)
    .arg(&lib_rs)
    .output()
    .expect("invoke rustc");
  assert!(
    compile.status.success(),
    "rustc failed:\nstdout:\n{}\nstderr:\n{}",
    String::from_utf8_lossy(&compile.stdout),
    String::from_utf8_lossy(&compile.stderr)
  );

  let doc_status = Command::new(&rustdoc_bin)
    .args([
      "--edition=2024",
      "--crate-name",
      "verbatim_check",
      "--crate-type",
      "lib",
      "-D",
      "warnings",
      "-o",
    ])
    .arg(&doc_out)
    .arg(&lib_rs)
    .output()
    .expect("invoke rustdoc -D warnings");
  assert!(
    doc_status.status.success(),
    "rustdoc -D warnings failed:\nstdout:\n{}\nstderr:\n{}",
    String::from_utf8_lossy(&doc_status.stdout),
    String::from_utf8_lossy(&doc_status.stderr)
  );

  let test_status = Command::new(&rustdoc_bin)
    .args([
      "--test",
      "--edition=2024",
      "--crate-name",
      "verbatim_check",
      "-D",
      "warnings",
      "--extern",
    ])
    .arg(format!("verbatim_check={}", rlib.display()))
    .arg(&lib_rs)
    .output()
    .expect("invoke rustdoc --test");
  let test_stdout = String::from_utf8_lossy(&test_status.stdout);
  let test_stderr = String::from_utf8_lossy(&test_status.stderr);
  assert!(
    test_status.status.success(),
    "rustdoc --test failed:\nstdout:\n{test_stdout}\nstderr:\n{test_stderr}"
  );
  assert!(
    test_stdout.contains("running 0 tests"),
    "expected zero doctests to execute, got:\nstdout:\n{test_stdout}\nstderr:\n{test_stderr}"
  );
}

#[test]
fn deny_missing_docs_crate_passes_rustc_rustdoc_and_rustdoc_test() {
  let schema_text = concat!(
    "\"Plain query.\"\n",
    "type Query {\n",
    "  \"Plain field.\"\n",
    "  ok: Int!\n",
    "  \"Non-plain [link]\\n\\n```rust\\nassert!(false);\\n```\"\n",
    "  tricky: Status!\n",
    "}\n",
    "\"Non-plain enum <tag>\"\n",
    "enum Status {\n",
    "  \"Plain variant.\"\n",
    "  GOOD\n",
    "  \"Non-plain variant | pipe https://example.org\"\n",
    "  OTHER\n",
    "}\n",
    "\"Non-plain module [broken]\\n\\n```rust\\nassert!(false);\\n```\"\n",
    "mod sub {\n",
    "  \"Non-plain item <x>\"\n",
    "  type Child { \"Field [y]\" n: Int! }\n",
    "}\n",
    "\"Plain module.\"\n",
    "mod plain_mod {\n",
    "  \"Plain item.\"\n",
    "  type Leaf { \"Plain field.\" n: Int! }\n",
    "}\n",
  );
  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("schema.graphqlx", schema_text)]);
  let options = CodegenOptions::new()
    .with_vitrina(parse_quote!(crate::vitrina_stub))
    .with_accessors([Accessor::Set, Accessor::With]);
  let generator = Base::new(options);
  let schema = Schema::new(&generator, &root, &[]);
  let output = schema.generate(&schema.analyze(&Limits::new(), &Options::new()));
  let generated = output
    .file()
    .unwrap_or_else(|| panic!("no generated file: {:#?}", output.diagnostics()));

  let dir = TempDir::new("morandi-codegen-missing-docs");
  let gen_rs = dir.0.join("generated.rs");
  let lib_rs = dir.0.join("lib.rs");
  let rlib = dir.0.join("libmissing_docs_check.rlib");
  let doc_out = dir.0.join("doc");
  std::fs::write(&gen_rs, generated).expect("write generated.rs");

  // Re-export every generated public item under `#![deny(missing_docs)]` (wrapping the package
  // module `app`, which has no GraphQL description, privately).
  let crate_src = format!(
    "#![deny(missing_docs)]\n\
     #![deny(warnings)]\n\
     //! Crate verifying `#![deny(missing_docs)]` with verbatim non-plain docs.\n\
     {VITRINA_STUB}\n\
     #[allow(dead_code, unused_qualifications, clippy::all)]\n\
     mod schema_tree {{\n\
       include!(\"generated.rs\");\n\
     }}\n\
     pub use schema_tree::Scope;\n\
     pub use schema_tree::app::{{Query, Status, plain_mod, sub}};\n"
  );
  std::fs::write(&lib_rs, &crate_src).expect("write lib.rs");

  let rustc_bin = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
  let rustdoc_bin = std::env::var_os("RUSTDOC").unwrap_or_else(|| "rustdoc".into());

  let compile = Command::new(&rustc_bin)
    .args([
      "--edition=2024",
      "--crate-name",
      "missing_docs_check",
      "--crate-type",
      "lib",
      "-o",
    ])
    .arg(&rlib)
    .arg(&lib_rs)
    .output()
    .expect("invoke rustc");
  assert!(
    compile.status.success(),
    "rustc failed under #![deny(missing_docs)]:\nstdout:\n{}\nstderr:\n{}",
    String::from_utf8_lossy(&compile.stdout),
    String::from_utf8_lossy(&compile.stderr)
  );

  let doc_status = Command::new(&rustdoc_bin)
    .args([
      "--edition=2024",
      "--crate-name",
      "missing_docs_check",
      "--crate-type",
      "lib",
      "-D",
      "warnings",
      "-o",
    ])
    .arg(&doc_out)
    .arg(&lib_rs)
    .output()
    .expect("invoke rustdoc");
  assert!(
    doc_status.status.success(),
    "rustdoc -D warnings failed:\nstdout:\n{}\nstderr:\n{}",
    String::from_utf8_lossy(&doc_status.stdout),
    String::from_utf8_lossy(&doc_status.stderr)
  );

  let test_status = Command::new(&rustdoc_bin)
    .args([
      "--test",
      "--edition=2024",
      "--crate-name",
      "missing_docs_check",
      "-D",
      "warnings",
      "--extern",
    ])
    .arg(format!("missing_docs_check={}", rlib.display()))
    .arg(&lib_rs)
    .output()
    .expect("invoke rustdoc --test");
  let test_stdout = String::from_utf8_lossy(&test_status.stdout);
  let test_stderr = String::from_utf8_lossy(&test_status.stderr);
  assert!(
    test_status.status.success(),
    "rustdoc --test failed under #![deny(missing_docs)]:\nstdout:\n{test_stdout}\nstderr:\n{test_stderr}"
  );
  assert!(
    test_stdout.contains("running 0 tests"),
    "expected zero doctests, got:\nstdout:\n{test_stdout}\nstderr:\n{test_stderr}"
  );
}

#[test]
fn derive_form_runs_zero_doctests_under_rustdoc_test() {
  // Verifies that `cfg_attr(not(doctest), doc = ...)` is resolved before a derive macro sees
  // the field, so under `rustdoc --test` the derive receives no doc attribute and runs no test.
  let dir = TempDir::new("morandi-codegen-derive-doctest");
  let pm_rs = dir.0.join("pm.rs");
  let pm_ext = if cfg!(target_os = "macos") {
    "dylib"
  } else if cfg!(target_os = "windows") {
    "dll"
  } else {
    "so"
  };
  let pm_lib = dir.0.join(format!("libpm.{pm_ext}"));
  let pm_src = r#"extern crate proc_macro;
use proc_macro::{Delimiter, Group, TokenStream, TokenTree};

#[proc_macro_derive(CopyDoc)]
pub fn copy_doc(input: TokenStream) -> TokenStream {
  let mut iter = input.into_iter().peekable();
  let mut name = None;
  let mut doc_attrs: Vec<TokenTree> = Vec::new();
  while let Some(tt) = iter.next() {
    match tt {
      TokenTree::Ident(id) if id.to_string() == "struct" => {
        name = iter.next();
      }
      TokenTree::Group(g) if g.delimiter() == Delimiter::Brace => {
        let mut inner = g.stream().into_iter().peekable();
        while let Some(t) = inner.next() {
          if let TokenTree::Punct(ref p) = t
            && p.as_char() == '#'
            && let Some(next) = inner.next()
            && let TokenTree::Group(ref ag) = next
            && ag.stream().to_string().starts_with("doc")
          {
            doc_attrs.push(t);
            doc_attrs.push(next);
          }
        }
      }
      _ => {}
    }
  }
  let name = name.expect("struct ident");
  let mut body = TokenStream::new();
  body.extend(doc_attrs);
  body.extend("pub fn f(&self) -> i32 { self.f }".parse::<TokenStream>().unwrap());
  let mut out: TokenStream = "impl ".parse().unwrap();
  out.extend([name, TokenTree::Group(Group::new(Delimiter::Brace, body))]);
  out
}
"#;
  std::fs::write(&pm_rs, pm_src).expect("write proc-macro");

  let rustc_bin = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
  let rustdoc_bin = std::env::var_os("RUSTDOC").unwrap_or_else(|| "rustdoc".into());

  let pm_build = Command::new(&rustc_bin)
    .args([
      "--edition=2024",
      "--crate-type=proc-macro",
      "--crate-name=pm",
      "-o",
    ])
    .arg(&pm_lib)
    .arg(&pm_rs)
    .output()
    .expect("compile proc-macro");
  assert!(
    pm_build.status.success(),
    "proc-macro build failed:\n{}",
    String::from_utf8_lossy(&pm_build.stderr)
  );

  // Print the struct through morandi-codegen's own item printer.
  let doc_attrs: Vec<syn::Attribute> =
    lines("```rust\nassert!(false);\n```\n\n    assert!(false);")
      .iter()
      .map(|l| attribute(l))
      .collect();
  let item: syn::Item = parse_quote! {
    #[derive(pm::CopyDoc)]
    pub struct Derived {
      #(#doc_attrs)*
      pub f: i32,
    }
  };
  let tokens = item.to_token_stream();
  let printed = crate::print::item(&item, &tokens, 0).expect("printed struct");
  assert!(printed.contains("#[allow(rustdoc::all)]"), "{printed}");
  assert!(printed.contains("cfg_attr("), "{printed}");

  let lib_rs = dir.0.join("lib.rs");
  let rlib = dir.0.join("libderive_check.rlib");
  std::fs::write(&lib_rs, format!("extern crate pm;\n{printed}")).expect("write lib.rs");

  let compile = Command::new(&rustc_bin)
    .args([
      "--edition=2024",
      "--crate-type=lib",
      "--crate-name=derive_check",
      "--extern",
    ])
    .arg(format!("pm={}", pm_lib.display()))
    .arg("-L")
    .arg(format!("dependency={}", dir.0.display()))
    .arg("-o")
    .arg(&rlib)
    .arg(&lib_rs)
    .output()
    .expect("compile derive_check");
  assert!(
    compile.status.success(),
    "compile derive_check failed:\n{}",
    String::from_utf8_lossy(&compile.stderr)
  );

  let test_status = Command::new(&rustdoc_bin)
    .args([
      "--test",
      "--edition=2024",
      "--crate-name=derive_check",
      "--extern",
    ])
    .arg(format!("derive_check={}", rlib.display()))
    .arg("--extern")
    .arg(format!("pm={}", pm_lib.display()))
    .arg("-L")
    .arg(format!("dependency={}", dir.0.display()))
    .arg(&lib_rs)
    .output()
    .expect("invoke rustdoc --test on derive_check");
  let test_stdout = String::from_utf8_lossy(&test_status.stdout);
  let test_stderr = String::from_utf8_lossy(&test_status.stderr);
  assert!(
    test_status.status.success(),
    "rustdoc --test failed on derive_check:\nstdout:\n{test_stdout}\nstderr:\n{test_stderr}"
  );
  assert!(
    test_stdout.contains("running 0 tests"),
    "expected zero doctests under derive form, got:\nstdout:\n{test_stdout}\nstderr:\n{test_stderr}"
  );
}

#[test]
fn seeded_adversarial_descriptions_preserve_exact_description_verbatim() {
  fn struct_with_docs(attrs: Vec<syn::Attribute>) -> syn::Item {
    syn::Item::Struct(syn::ItemStruct {
      attrs,
      vis: syn::Visibility::Public(Default::default()),
      struct_token: Default::default(),
      ident: syn::Ident::new("S", proc_macro2::Span::call_site()),
      generics: Default::default(),
      fields: syn::Fields::Unit,
      semi_token: Some(Default::default()),
    })
  }

  fn reconstruct_plain(attrs: &[syn::Attribute]) -> String {
    let raw = plain_doc_literals(attrs);
    let strip = !raw.is_empty()
      && raw
        .iter()
        .all(|l| !l.contains('\n') && (l.is_empty() || l.starts_with(' ')));
    raw
      .iter()
      .map(|l| {
        if strip {
          l.strip_prefix(' ').unwrap_or(l)
        } else {
          l.as_str()
        }
      })
      .collect::<Vec<_>>()
      .join("\n")
  }

  const PIECES: &[&str] = &[
    "<!--",
    "-->",
    "~~~",
    "~~~~",
    "```",
    "`",
    "[x]",
    "(Missing#a.b)",
    "<a@b.c>",
    "{.x}",
    "rust",
    "E+123",
    "standalone",
    "'",
    "\u{202e}",
    "\u{00a0}",
    "\r",
    "|",
    "://",
    "https://example.org",
    " ",
    "  ",
    "   ",
    "    ",
    "\t",
    "<pre>",
    "</pre>",
    "> ",
    "- ",
    "\n",
    "plain",
    "word.",
  ];

  let mut state: u64 = 0x5EED_D0C5_CAFE_BABE;
  let mut next = || -> usize {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    state as usize
  };

  let mut saw_plain = 0usize;
  let mut saw_non_plain = 0usize;

  for case in 0..20_000 {
    let len = (next() % 12) + 1;
    let mut input = String::new();
    for i in 0..len {
      if i > 0 && (next() % 3) != 0 {
        input.push('\n');
      }
      input.push_str(PIECES[next() % PIECES.len()]);
    }

    let plain = is_plain(&input);
    if plain {
      saw_plain += 1;
    } else {
      saw_non_plain += 1;
    }

    let doc_lines = lines(&input);

    // Exercise both direct `docs::attribute` items and `vitrina_codegen::StructModel::emit_item`.
    let item = if case % 4 == 0 {
      let mut model = StructModel::new(
        syn::Ident::new("S", proc_macro2::Span::call_site()),
        StructShape::Named,
      )
      .with_vis(parse_quote!(pub));
      model.set_docs(doc_lines.clone());
      model.push_field(
        FieldModel::new(
          FieldIdent::Named(syn::Ident::new("x", proc_macro2::Span::call_site())),
          parse_quote!(i32),
        )
        .with_docs(doc_lines.clone()),
      );
      let tokens = model.emit_item().expect("vitrina emits struct");
      let file: syn::File = syn::parse2(tokens).expect("parse vitrina items");
      file.items.into_iter().next().expect("struct item")
    } else {
      let attrs: Vec<syn::Attribute> = doc_lines.iter().map(|line| attribute(line)).collect();
      struct_with_docs(attrs)
    };

    let tokens = item.to_token_stream();
    let printed = crate::print::item(&item, &tokens, 0)
      .unwrap_or_else(|| panic!("case {case} failed to print\ninput:\n{input:?}"));
    assert!(
      !crate::print::holds_controls(&printed),
      "case {case}: {printed}"
    );
    assert!(
      crate::print::lexer::lex(&printed).is_some(),
      "case {case} failed lexer:\n{printed}"
    );

    let reparsed: syn::ItemStruct =
      syn::parse_str(&printed).unwrap_or_else(|e| panic!("case {case} parse: {e}\n{printed}"));
    if plain {
      assert_eq!(
        rustdoc_allow_count(&reparsed.attrs),
        0,
        "case {case}: {printed}"
      );
      assert!(
        cfg_attr_doc_literal(&reparsed.attrs).is_none(),
        "case {case}: {printed}"
      );
      assert_eq!(reconstruct_plain(&reparsed.attrs), input, "case {case}");
    } else {
      assert_eq!(
        rustdoc_allow_count(&reparsed.attrs),
        1,
        "case {case}: {printed}"
      );
      assert!(
        plain_doc_literals(&reparsed.attrs).is_empty(),
        "case {case}: {printed}"
      );
      assert!(!printed.contains("///"), "case {case}: {printed}");
      let literal = cfg_attr_doc_literal(&reparsed.attrs)
        .unwrap_or_else(|| panic!("case {case} missing cfg_attr doc:\n{printed}"));
      assert_eq!(
        literal, input,
        "case {case} literal did not unescape to exact description"
      );
      if let syn::Fields::Named(fields) = &reparsed.fields {
        let field = fields.named.first().expect("field x");
        assert_eq!(
          cfg_attr_doc_literal(&field.attrs).as_deref(),
          Some(input.as_str()),
          "case {case} vitrina field literal mismatch"
        );
      }
    }

    // Exercise outer module docs too (plain `///` or non-plain `#[cfg_attr(...)]` + `#[allow(...)]`
    // before `pub mod`).
    let module_docs = crate::print::write_module_docs("", &input);
    let wrapped_mod = format!("{module_docs}pub mod m {{}}\n");
    assert!(
      !crate::print::holds_controls(&wrapped_mod),
      "case {case}: {wrapped_mod}"
    );
    assert!(
      crate::print::lexer::lex(&wrapped_mod).is_some(),
      "case {case} module failed lexer:\n{wrapped_mod}"
    );
    let parsed_mod: syn::ItemMod =
      syn::parse_str(&wrapped_mod).unwrap_or_else(|e| panic!("case {case} mod parse: {e}"));
    if plain {
      assert_eq!(
        rustdoc_allow_count(&parsed_mod.attrs),
        0,
        "case {case}: {wrapped_mod}"
      );
      assert!(
        cfg_attr_doc_literal(&parsed_mod.attrs).is_none(),
        "case {case}: {wrapped_mod}"
      );
      assert!(!module_docs.contains("//!"), "case {case}: {wrapped_mod}");
      assert_eq!(
        reconstruct_plain(&parsed_mod.attrs),
        input,
        "case {case} mod"
      );
    } else {
      assert_eq!(
        rustdoc_allow_count(&parsed_mod.attrs),
        1,
        "case {case}: {wrapped_mod}"
      );
      assert!(
        plain_doc_literals(&parsed_mod.attrs).is_empty(),
        "case {case}: {wrapped_mod}"
      );
      assert!(!module_docs.contains("///"), "case {case}: {wrapped_mod}");
      let literal = cfg_attr_doc_literal(&parsed_mod.attrs)
        .unwrap_or_else(|| panic!("case {case} mod missing cfg_attr doc:\n{wrapped_mod}"));
      assert_eq!(
        literal, input,
        "case {case} module literal did not unescape to exact description"
      );
    }
  }

  assert!(
    saw_plain > 0 && saw_non_plain > 0,
    "plain={saw_plain}, non_plain={saw_non_plain}"
  );
}
