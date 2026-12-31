use morandi_compiler::graphqlx::{Layout, Limits, Options, Package, SourceFile, Tier, schema};

use super::{inline_code_span, is_safe_rustdoc, rustdoc};
use crate::{Base, CodegenOptions, build::Schema};

#[test]
fn an_untagged_fence_is_tagged_text() {
  let input = "Example:\n\n```\nlet x = 1;\n```\n";
  assert_eq!(
    rustdoc(input),
    ["Example:", "", "```text", "let x = 1;", "```"]
  );
}

#[test]
fn an_indented_block_becomes_a_text_fence() {
  let input = "Intro:\n\n    let x = [a];\n    <b> https://x.y\n\nAfter.\n";
  assert_eq!(
    rustdoc(input),
    [
      "Intro:",
      "",
      "```text",
      "let x = [a];",
      "<b> https://x.y",
      "```",
      "",
      "After.",
    ]
  );

  // Indented lines immediately inside a paragraph are paragraph continuations, not a code block.
  let continuation = "A paragraph\n    with [high] indented.";
  assert_eq!(
    rustdoc(continuation),
    ["A paragraph", "    with \\[high] indented."]
  );
}

#[test]
fn a_fence_rustdoc_would_test_is_retagged_text() {
  for tag in [
    "rust",
    "ignore",
    "no_run",
    "should_panic",
    "compile_fail",
    "edition2021",
    "rust,ignore",
    "edition2024,no_run",
    "ignore-windows",
  ] {
    let input = format!("```{tag}\nfn main() {{}}\n```");
    assert_eq!(
      rustdoc(&input),
      ["```text", "fn main() {}", "```"],
      "tag `{tag}` should be retagged `text`"
    );
  }

  let json = "```json\n{\"a\": [1]}\n```";
  assert_eq!(rustdoc(json), ["```json", "{\"a\": [1]}", "```"]);
}

#[test]
fn a_bracket_that_opens_no_link_is_escaped() {
  assert_eq!(rustdoc("Priority [high]."), ["Priority \\[high]."]);
  assert_eq!(
    rustdoc("See [a](https://x.y) for details."),
    ["See [a](https://x.y) for details."]
  );
  assert_eq!(
    rustdoc("See [the user](User)."),
    ["See \\[the user](User)."]
  );
  assert_eq!(
    rustdoc("See [text][ref].\n\n[ref]: https://x.y"),
    ["See \\[text]\\[ref].", "", "\\[ref]: <https://x.y>"]
  );
}

#[test]
fn an_opening_angle_is_escaped_and_a_bare_url_is_wrapped() {
  assert_eq!(rustdoc("a <b> c"), ["a \\<b> c"]);
  assert_eq!(rustdoc("a </b> c"), ["a \\</b> c"]);
  assert_eq!(rustdoc("a < b and c <= d"), ["a < b and c <= d"]);
  assert_eq!(rustdoc("https://x.y/z"), ["<https://x.y/z>"]);
  assert_eq!(rustdoc("See (https://x.y/z)."), ["See (<https://x.y/z>)."]);
  assert_eq!(
    rustdoc("Already <https://x.y> here."),
    ["Already <https://x.y> here."]
  );
}

#[test]
fn code_spans_and_fences_are_left_as_written() {
  assert_eq!(
    rustdoc("Inline `[high] <b> https://x.y` and `` `Vec<T>` `` stay."),
    ["Inline `[high] <b> https://x.y` and `` `Vec<T>` `` stay."]
  );
  let fenced = "```json\n[high] <b> https://x.y\n```";
  assert_eq!(
    rustdoc(fenced),
    ["```json", "[high] <b> https://x.y", "```"]
  );
}

#[test]
fn tilde_fences_and_longer_fences_close_as_commonmark_says() {
  let tilde = "~~~rust\n```\nnot closed by backticks\n~~~\n[outside]";
  assert_eq!(
    rustdoc(tilde),
    [
      "~~~text",
      "```",
      "not closed by backticks",
      "~~~",
      "\\[outside]",
    ]
  );

  let longer = "````\n```\nstill inside [a] <b>\n````\n[after]";
  assert_eq!(
    rustdoc(longer),
    [
      "````text",
      "```",
      "still inside [a] <b>",
      "````",
      "\\[after]",
    ]
  );
}

#[test]
fn quoted_and_list_contained_fences_are_retagged_text() {
  let quoted = "> ```rust\n> this is not valid rust\n> ```\n> [after]";
  assert_eq!(
    rustdoc(quoted),
    [
      "> ```text",
      "> this is not valid rust",
      "> ```",
      "> \\[after]",
    ]
  );

  // When the blockquote prefix stops without a closing fence, CommonMark closes the fence too.
  let unclosed_quote = "> ```rust\n> not valid rust\nOutside [link].";
  assert_eq!(
    rustdoc(unclosed_quote),
    ["> ```text", "> not valid rust", "Outside \\[link]."]
  );

  // List-contained fences (on marker line and on indented continuation line).
  let bullet = "- ```rust\n  not valid rust\n  ```\n- [item]";
  assert_eq!(
    rustdoc(bullet),
    ["- ```text", "  not valid rust", "  ```", "- \\[item]"]
  );

  let ordered = "100. Intro\n\n     ```rust\n     not valid rust\n     ```\n\nAfter [x].";
  assert_eq!(
    rustdoc(ordered),
    [
      "100. Intro",
      "",
      "     ```text",
      "     not valid rust",
      "     ```",
      "",
      "After \\[x].",
    ]
  );

  // Indented code block inside a blockquote becomes a quoted text fence.
  let quoted_indented = ">     fn not_valid(\n>     let [x] = 1;";
  assert_eq!(
    rustdoc(quoted_indented),
    ["> ```text", "> fn not_valid(", "> let [x] = 1;", "> ```"]
  );

  // Blockquote nested inside a list item.
  let quote_in_list = "- > ```rust\n  > not valid rust\n  > ```\n- [after]";
  assert_eq!(
    rustdoc(quote_in_list),
    [
      "- > ```text",
      "  > not valid rust",
      "  > ```",
      "- \\[after]",
    ]
  );

  // Indented code block inside a list item (continuation and directly on the marker line).
  let list_indented = "- Intro\n\n      fn not_valid(\n      let [x] = 1;\n\n  [after]";
  assert_eq!(
    rustdoc(list_indented),
    [
      "- Intro",
      "",
      "  ```text",
      "  fn not_valid(",
      "  let [x] = 1;",
      "  ```",
      "",
      "  \\[after]",
    ]
  );

  let list_marker_indented = "-     fn not_valid(\n      let [x] = 1;";
  assert_eq!(
    rustdoc(list_marker_indented),
    ["- ```text", "  fn not_valid(", "  let [x] = 1;", "  ```"]
  );
}

#[test]
fn deeply_nested_and_unmatched_brackets_rewrite_iteratively_in_linear_time() {
  const N: usize = 10_000;
  let mut nested = String::with_capacity(N * 7 + 1);
  for _ in 0..N {
    nested.push('[');
  }
  nested.push('a');
  for _ in 0..N {
    nested.push_str("](x.y)");
  }

  let out = std::thread::Builder::new()
    .name(String::from("docs-nested-labels"))
    .stack_size(256 * 1024)
    .spawn(move || rustdoc(&nested))
    .expect("spawn 256 KiB thread")
    .join()
    .expect("rewrote 10,000 nested brackets iteratively without stack overflow");

  assert_eq!(out.len(), 1);
  let line = &out[0];
  let mut expected_prefix = String::with_capacity((N - 1) * 2 + 8);
  for _ in 0..(N - 1) {
    expected_prefix.push_str("\\[");
  }
  expected_prefix.push_str("[a](x.y)");
  assert!(line.starts_with(&expected_prefix));

  // Unmatched openers, backticks, angle brackets, and unclosed link destinations stay linear.
  let unmatched_brackets = "[".repeat(N);
  assert_eq!(rustdoc(&unmatched_brackets)[0], "\\[".repeat(N));

  let unmatched_angles = "<a".repeat(N);
  assert_eq!(rustdoc(&unmatched_angles)[0], "\\<a".repeat(N));

  let unmatched_dest = format!("{}a{}", "[".repeat(1_000), "](".repeat(1_000));
  let dest_out = rustdoc(&unmatched_dest);
  assert_eq!(dest_out.len(), 1);
  assert!(dest_out[0].starts_with("\\["));

  let repeated_bad_dest = format!("{})", "[a](x ".repeat(5_000));
  let bad_dest_out = rustdoc(&repeated_bad_dest);
  assert_eq!(bad_dest_out.len(), 1);
  assert!(bad_dest_out[0].starts_with("\\[a](x "));

  let trailing_parens_url = format!("https://example.com/{}", ")".repeat(10_000));
  let url_out = rustdoc(&trailing_parens_url);
  assert_eq!(url_out.len(), 1);
  assert!(url_out[0].starts_with("<https://example.com/>"));
}

#[test]
fn heading_followed_by_indented_code_and_entity_decoded_fence_tags_are_retagged() {
  // Indented code immediately after a heading is a code block, not a paragraph continuation.
  assert_eq!(
    rustdoc("# Heading\n    fn not_valid() {"),
    ["# Heading", "```text", "fn not_valid() {", "```"]
  );
  // Thematic breaks and setext headings also end paragraphs.
  assert_eq!(
    rustdoc("---\n    let x = ;"),
    ["---", "```text", "let x = ;", "```"]
  );
  // Entity-encoded and backslash-escaped fence tags decode to `rust` under CommonMark/rustdoc.
  for tag in [
    "r&#117;st",
    "&#x72;ust",
    "rust\\,no_run",
    "\\{.rust\\}",
    "{.rust}",
  ] {
    let input = format!("```{tag}\nfn not_valid() {{\n```");
    assert_eq!(
      rustdoc(&input),
      ["```text", "fn not_valid() {", "```"],
      "encoded tag `{tag}` must be retagged `text`"
    );
  }
}

#[test]
fn nested_brackets_inside_external_link_labels_escape_both_sides() {
  assert_eq!(
    rustdoc("[see [high risk]](https://example.org)"),
    ["[see \\[high risk\\]](https://example.org)"]
  );
  assert_eq!(
    rustdoc("[see [a] and [b]](https://example.org)"),
    ["[see \\[a\\] and \\[b\\]](https://example.org)"]
  );
  // Already-escaped brackets stay single-escaped.
  assert_eq!(
    rustdoc("[see \\[ok\\]](https://example.org)"),
    ["[see \\[ok\\]](https://example.org)"]
  );
}

#[test]
fn nested_lists_with_blank_lines_do_not_amplify_whitespace() {
  const N: usize = 500;
  let mut input = String::new();
  for _ in 0..N {
    input.push_str("- ");
  }
  input.push_str("    fn first(\n");
  for _ in 0..N {
    input.push('\n');
  }
  for _ in 0..(2 * N + 4) {
    input.push(' ');
  }
  input.push_str("fn second(");

  let out = rustdoc(&input);
  let total_bytes: usize = out.iter().map(|line| line.len() + 1).sum();
  assert!(
    total_bytes <= input.len() * 4,
    "expected linear output size, got {total_bytes} bytes for {} byte input",
    input.len()
  );
  assert!(out[0].ends_with("```text"), "{}", out[0]);
  assert!(out.last().is_some_and(|line| line.ends_with("```")));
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
    item
      .attrs
      .iter()
      .filter_map(|attr| match &attr.meta {
        syn::Meta::NameValue(pair) if pair.path.is_ident("doc") => match &pair.value {
          syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
          }) => Some(text.value().trim().to_owned()),
          _ => None,
        },
        _ => None,
      })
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
fn additional_doctest_fence_tags_and_indented_fences_are_retagged_text() {
  for tag in [
    ",",
    "{}",
    "()",
    "...",
    ";",
    "{ , }",
    "class=demo",
    "should_panic(expected = \"boom\")",
    "compile_fail,E0308",
    "no-run",
    "norun",
    "compile-fail",
    "should-panic",
    "test-harness",
    "standalone-crate",
    "allow-fail",
    "edition=2024",
    "{.no_run}",
    "json,ignore",
    "text,rust",
    "E0308",
    "e0308",
    "rust2015",
    "rust2018",
    "rust2021",
    "rust2024",
    "rustfuture",
    "shouldpanic",
    "compilefail",
    "testharness",
    "standalonecrate",
    "allowfail",
    "custom",
    "#",
    "+",
    "#a",
    "+a",
  ] {
    let input = format!("```{tag}\ncompile_error!(\"boom\");\n```");
    assert_eq!(
      rustdoc(&input),
      ["```text", "compile_error!(\"boom\");", "```"],
      "tag `{tag}` must be retagged `text`"
    );
  }

  // Up to three leading spaces before a fence are valid CommonMark fences and must keep their
  // opening delimiter intact when retagged.
  assert_eq!(
    rustdoc("   ```rust\n   compile_error!(\"boom\");\n   ```"),
    ["   ```text", "   compile_error!(\"boom\");", "   ```"]
  );
  assert_eq!(
    rustdoc("  ~~~edition2024\n  compile_error!(\"boom\");\n  ~~~"),
    ["  ~~~text", "  compile_error!(\"boom\");", "  ~~~"]
  );

  // Non-Rust languages stay untouched.
  for lang in ["json", "graphql", "sql", "yaml"] {
    let input = format!("```{lang}\nkey: [1]\n```");
    assert_eq!(
      rustdoc(&input),
      [format!("```{lang}"), "key: [1]".into(), "```".into()]
    );
  }
}

#[test]
fn exotic_html_blocks_do_not_expose_untagged_or_rust_code_blocks() {
  let cases = [
    "<!--\n```rust\ncompile_error!(\"comment-fence\");\n```\n-->",
    "<!--\n\n    compile_error!(\"comment-indented\");\n\n-->",
    "<pre>\n```rust\ncompile_error!(\"pre-fence\");\n```\n</pre>",
    "<script>\n\n    compile_error!(\"script-indented\");\n\n</script>",
    "<style>\n```\ncompile_error!(\"style-untagged\");\n```\n</style>",
    "<![CDATA[\n```rust\ncompile_error!(\"cdata-fence\");\n```\n]]>",
    "<?xml version=\"1.0\"?>\n```rust\ncompile_error!(\"pi-fence\");\n```\n?>",
    "<div>\n```rust\ncompile_error!(\"div-fence\");\n```\n</div>",
    "> <div>\n> ```rust\n> compile_error!(\"quoted-div-fence\");\n> ```\n> </div>",
  ];

  for case in cases {
    let out = rustdoc(case);
    let joined = out.join("\n");
    assert!(
      joined.contains("```text"),
      "HTML block case did not neutralize inner code block into a `text` fence:\ninput:\n{case}\noutput:\n{joined}"
    );
    assert!(
      !joined.contains("```rust"),
      "HTML block case left a `rust` fence exposed:\ninput:\n{case}\noutput:\n{joined}"
    );
    // Re-running on sanitized output must be idempotent.
    assert_eq!(rustdoc(&joined), out, "not idempotent on:\n{joined}");
  }
}

#[test]
fn deeply_nested_mixed_containers_and_link_label_edge_cases() {
  let nested_fence = "- > - > ```rust\n  >   > compile_error!(\"deep\");\n  >   > ```\n- [after]";
  assert_eq!(
    rustdoc(nested_fence),
    [
      "- > - > ```text",
      "  >   > compile_error!(\"deep\");",
      "  >   > ```",
      "- \\[after]",
    ]
  );

  let nested_indented = "> - Intro\n>\n>       compile_error!(\"nested\");";
  let nested_out = rustdoc(nested_indented);
  assert!(
    nested_out.iter().any(|line| line.ends_with("```text")),
    "nested indented block was not fenced: {nested_out:?}"
  );

  // Images nested inside external inline links.
  assert_eq!(
    rustdoc("[![alt [1]](https://example.org/a.png)](https://example.org)"),
    ["[![alt \\[1\\]](https://example.org/a.png)](https://example.org)"]
  );
  assert_eq!(
    rustdoc("[![alt](logo)](https://example.org)"),
    ["[!\\[alt\\](logo)](https://example.org)"]
  );

  // Code span containing `](`, escaped closing bracket, trailing escaped backslash, empty label,
  // bare URL in label, and title with brackets.
  assert_eq!(
    rustdoc("[`a](b`](https://example.org)"),
    ["[`a](b`](https://example.org)"]
  );
  assert_eq!(
    rustdoc("[see \\]](https://example.org)"),
    ["[see \\]](https://example.org)"]
  );
  assert_eq!(
    rustdoc("[path\\\\](https://example.org)"),
    ["[path\\\\](https://example.org)"]
  );
  assert_eq!(
    rustdoc("[](https://example.org)"),
    ["[](https://example.org)"]
  );
  assert_eq!(
    rustdoc("[https://example.org](https://example.org)"),
    ["[https://example.org](https://example.org)"]
  );
  assert_eq!(
    rustdoc("[docs](https://example.org \"see [a]\")"),
    ["[docs](https://example.org \"see [a]\")"]
  );

  // Collapsed reference links, unreferenced definitions, and footnotes.
  assert_eq!(
    rustdoc("See [ref][].\n\n[ref]: https://example.org"),
    ["See \\[ref]\\[].", "", "\\[ref]: <https://example.org>"]
  );
  assert_eq!(
    rustdoc("[unused]: https://example.org \"see <b> and [x]\""),
    ["\\[unused]: <https://example.org> \"see \\<b> and \\[x]\""]
  );
  assert_eq!(
    rustdoc("See[^note].\n\n[^note]: Details [here]."),
    ["See\\[^note].", "", "\\[^note]: Details \\[here]."]
  );
}

#[test]
fn end_to_end_generated_docs_pass_rustdoc_deny_warnings_and_run_zero_doctests() {
  use std::{fmt::Write as _, process::Command};

  let schema_text = r#"
"""
Tricky root description.

```
compile_error!("untagged");
```

```rust
compile_error!("rust");
```

```,
compile_error!("punct-comma");
```

```{}
compile_error!("punct-braces");
```

```class=demo
compile_error!("class-attr");
```

```no-run
compile_error!("hyphen-attr");
```

```edition=2024
compile_error!("edition-eq");
```

   ```rust
   compile_error!("indented-fence");
   ```

    compile_error!("top-indented");
"""
type Query {
  """
  HTML blocks with code inside:

  <!--
  ```rust
  compile_error!("html-comment-fence");
  ```
  -->

  <!--

      compile_error!("html-comment-indented");

  -->

  <pre>
  ```rust
  compile_error!("pre-fence");
  ```
  </pre>

  <script>

      compile_error!("script-indented");

  </script>

  <![CDATA[
  ```rust
  compile_error!("cdata-fence");
  ```
  ]]>

  <?xml version="1.0"?>
  ```rust
  compile_error!("pi-fence");
  ```
  ?>

  <div>
  ```rust
  compile_error!("div-fence");
  ```
  </div>
  """
  ok(
    """
    Link labels and inline edge cases:
    [high], [see [high risk]](https://example.org),
    [![alt [1]](https://example.org/a.png)](https://example.org),
    [![alt](logo)](https://example.org),
    [`a](b`](https://example.org),
    [see \]](https://example.org),
    [path\\](https://example.org),
    [https://example.org](https://example.org),
    [bare](NoSuchType),
    https://example.org/a_(b).,
    <span>[x]</span>, <Vec<T>>, See[^note].

    [^note]: Details [here].
    """
    arg: Status = ACTIVE
  ): Status
}

"""
Nested containers:

- > - > ```rust
  >   > compile_error!("nested-fence");
  >   > ```
- >     compile_error!("nested-indented");
"""
enum Status {
  """
  Entity tag:

  ```r&#117;st
  compile_error!("entity-rust");
  ```
  """
  ACTIVE

  """
  <!--
  ~~~text
  -->
  ~~~~text
  ~~~
  <!--
  ~~~text
  -->
  ~~~~text
  ~~~
  <!--
  ~~~rust
  assert!(false);
  ~~~
  -->
  """
  NESTED_COMMENTS

  """
  ~~~{.example}
  assert!(false);
  ~~~

  ~~~{.example}
  ~~~

  ~~~E0308
  assert!(false);
  ~~~

  ~~~rust2021
  assert!(false);
  ~~~

  ~~~shouldpanic
  assert!(false);
  ~~~

  ~~~#a
  assert!(false);
  ~~~

  ~~~+a
  assert!(false);
  ~~~
  """
  CSS_CLASS_FENCE

  """
  <pre>
  ~~~text
  [x]
  ~~~
  </pre>
  """
  PRE_FENCE

  """
  <!--a@b.c-->

  Inline <!--a@b.c--> and <[Missing]@a.b>.
  """
  ANGLE_EDGE_CASES
}
"#;

  let root: Package<&str> = Package::new("app", Layout::Flat, Tier::Std)
    .with_files([SourceFile::new("schema.graphqlx", schema_text)]);
  let generator =
    Base::new(CodegenOptions::new().with_arguments(Some(crate::ArgumentOptions::new())));
  let schema = Schema::new(&generator, &root, &[]);
  let output = schema.generate(&schema.analyze(&Limits::new(), &Options::new()));
  let file = output
    .file()
    .unwrap_or_else(|| panic!("no generated file: {:#?}", output.diagnostics()));

  let parsed = syn::parse_file(file).expect("generated file parses");

  fn doc_literals(attrs: &[syn::Attribute]) -> Vec<String> {
    attrs
      .iter()
      .filter_map(|attr| match &attr.meta {
        syn::Meta::NameValue(pair) if pair.path.is_ident("doc") => match &pair.value {
          syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(text),
            ..
          }) => Some(text.value()),
          _ => None,
        },
        _ => None,
      })
      .collect()
  }

  fn collect_docs(items: &[syn::Item], out: &mut Vec<Vec<String>>) {
    for item in items {
      match item {
        syn::Item::Mod(m) => {
          let docs = doc_literals(&m.attrs);
          if !docs.is_empty() {
            out.push(docs);
          }
          if let Some((_, inner)) = &m.content {
            collect_docs(inner, out);
          }
        }
        syn::Item::Struct(s) => {
          let docs = doc_literals(&s.attrs);
          if !docs.is_empty() {
            out.push(docs);
          }
          for field in &s.fields {
            let fdocs = doc_literals(&field.attrs);
            if !fdocs.is_empty() {
              out.push(fdocs);
            }
          }
        }
        syn::Item::Enum(e) => {
          let docs = doc_literals(&e.attrs);
          if !docs.is_empty() {
            out.push(docs);
          }
          for variant in &e.variants {
            let vdocs = doc_literals(&variant.attrs);
            if !vdocs.is_empty() {
              out.push(vdocs);
            }
          }
        }
        syn::Item::Impl(imp) => {
          for member in &imp.items {
            if let syn::ImplItem::Fn(method) = member {
              let mdocs = doc_literals(&method.attrs);
              if !mdocs.is_empty() {
                out.push(mdocs);
              }
            }
          }
        }
        _ => {}
      }
    }
  }

  let mut groups = Vec::new();
  collect_docs(&parsed.items, &mut groups);
  assert!(
    groups.len() >= 5,
    "expected generated doc blocks across query, fields, args, and enum, got {}",
    groups.len()
  );

  let mut crate_src = String::from("#![deny(warnings)]\n");
  for (idx, group) in groups.iter().enumerate() {
    for line in group {
      let _ = writeln!(crate_src, "#[doc = {line:?}]");
    }
    let _ = writeln!(crate_src, "pub struct DocItem{idx};\n");
  }

  struct TempDir(std::path::PathBuf);
  impl Drop for TempDir {
    fn drop(&mut self) {
      let _ = std::fs::remove_dir_all(&self.0);
    }
  }

  let unique = format!(
    "morandi-codegen-rustdoc-{}-{}",
    std::process::id(),
    std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .map_or(0, |d| d.as_nanos())
  );
  let dir = TempDir(std::env::temp_dir().join(unique));
  std::fs::create_dir_all(&dir.0).expect("create temp dir for rustdoc verification");
  let lib_rs = dir.0.join("lib.rs");
  let doc_out = dir.0.join("doc");
  std::fs::write(&lib_rs, &crate_src).expect("write generated rustdoc fixture");

  let rustdoc_bin = std::env::var_os("RUSTDOC").unwrap_or_else(|| "rustdoc".into());

  let doc_status = Command::new(&rustdoc_bin)
    .args([
      "--edition=2024",
      "--crate-name",
      "docs_sanitization_check",
      "--crate-type",
      "lib",
      "-D",
      "warnings",
      "-o",
    ])
    .arg(&doc_out)
    .arg(&lib_rs)
    .output()
    .expect("invoke rustdoc for -D warnings check");
  assert!(
    doc_status.status.success(),
    "rustdoc -D warnings failed:\nstdout:\n{}\nstderr:\n{}\nsource:\n{crate_src}",
    String::from_utf8_lossy(&doc_status.stdout),
    String::from_utf8_lossy(&doc_status.stderr)
  );

  let test_status = Command::new(&rustdoc_bin)
    .args([
      "--test",
      "--edition=2024",
      "--crate-name",
      "docs_sanitization_check",
    ])
    .arg(&lib_rs)
    .output()
    .expect("invoke rustdoc --test for doctest execution check");
  let test_stdout = String::from_utf8_lossy(&test_status.stdout);
  let test_stderr = String::from_utf8_lossy(&test_status.stderr);
  assert!(
    test_status.status.success(),
    "rustdoc --test failed:\nstdout:\n{test_stdout}\nstderr:\n{test_stderr}\nsource:\n{crate_src}"
  );
  assert!(
    test_stdout.contains("running 0 tests"),
    "expected zero doctests to execute, got:\nstdout:\n{test_stdout}\nstderr:\n{test_stderr}"
  );
}

#[test]
fn check_and_fallback_handle_nested_comments_css_fences_pre_and_angle_edges() {
  // 1. Multi-layer HTML comments hiding a `~~~rust` fence fall back to one verbatim tilde fence
  // longer than any tilde run in the input.
  let nested = "<!--\n~~~text\n-->\n~~~~text\n~~~\n<!--\n~~~text\n-->\n~~~~text\n~~~\n<!--\n~~~rust\nassert!(false);\n~~~\n-->";
  let nested_out = rustdoc(nested);
  let nested_joined = nested_out.join("\n");
  assert!(is_safe_rustdoc(&nested_joined), "{nested_joined}");
  assert_eq!(nested_out.first().map(String::as_str), Some("~~~~~text"));
  assert_eq!(nested_out.last().map(String::as_str), Some("~~~~~"));
  assert_eq!(nested_out[1..nested_out.len() - 1].join("\n"), nested);
  assert_eq!(rustdoc(&nested_joined), nested_out);

  // 2. Non-allowlisted fence info strings (such as CSS class `{.example}`, empty or non-empty)
  // are retagged `text`.
  let css_nonempty = "~~~{.example}\nassert!(false);\n~~~";
  assert_eq!(rustdoc(css_nonempty), ["~~~text", "assert!(false);", "~~~"]);
  let css_empty = "~~~{.example}\n~~~";
  assert_eq!(rustdoc(css_empty), ["~~~text", "~~~"]);
  assert!(is_safe_rustdoc(&rustdoc(css_nonempty).join("\n")));
  assert!(is_safe_rustdoc(&rustdoc(css_empty).join("\n")));

  // 3. `<pre>` wrapping a `text` fence escapes only the HTML tags and keeps `[x]` inside the
  // code block verbatim rather than `\[x]`.
  let pre_fence = "<pre>\n~~~text\n[x]\n~~~\n</pre>";
  let pre_out = rustdoc(pre_fence);
  assert_eq!(pre_out, ["\\<pre>", "~~~text", "[x]", "~~~", "\\</pre>"]);
  assert!(is_safe_rustdoc(&pre_out.join("\n")));
  assert_eq!(rustdoc(&pre_out.join("\n")), pre_out);

  // 4. `<!--a@b.c-->` is not an email autolink and is escaped as HTML.
  for comment in ["<!--a@b.c-->", "hi <!--a@b.c-->"] {
    let out = rustdoc(comment).join("\n");
    assert!(out.contains("\\<!--a@b.c-->"), "{out}");
    assert!(is_safe_rustdoc(&out), "{out}");
  }

  // 5. `<[Missing]@a.b>` is not an email autolink and escapes `[Missing]` so no intra-doc link
  // survives.
  let bracket_angle = rustdoc("<[Missing]@a.b>").join("\n");
  assert_eq!(bracket_angle, "<\\[Missing]@a.b>");
  assert!(is_safe_rustdoc(&bracket_angle), "{bracket_angle}");

  // Safe email autolinks and single-token language info strings still pass through unchanged.
  assert_eq!(rustdoc("Contact <a@b.c>."), ["Contact <a@b.c>."]);
  assert_eq!(
    rustdoc("```c++\nint x = 1;\n```"),
    ["```c++", "int x = 1;", "```"]
  );
  assert_eq!(
    rustdoc("```c#\nvar x = 1;\n```"),
    ["```c#", "var x = 1;", "```"]
  );
}

#[test]
fn seeded_adversarial_descriptions_always_pass_rustdoc_safety_check() {
  const PIECES: &[&str] = &[
    "<!--", "-->", "~~~", "~~~~", "```", "`", "[x]", "<a@b.c>", "{.x}", "rust", "    ", "<pre>",
    "</pre>", "> ", "- ", "\n", " ",
  ];

  let mut state: u64 = 0x5EED_D0C5_CAFE_BABE;
  let mut next = || -> usize {
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    state as usize
  };

  for case in 0..20_000 {
    let len = (next() % 12) + 1;
    let mut input = String::new();
    for i in 0..len {
      if i > 0 && (next() % 3) != 0 {
        input.push('\n');
      }
      input.push_str(PIECES[next() % PIECES.len()]);
    }
    let out = rustdoc(&input);
    let joined = out.join("\n");
    assert!(
      is_safe_rustdoc(&joined),
      "case {case} failed safety check\ninput:\n{input:?}\noutput:\n{joined:?}"
    );
  }
}
