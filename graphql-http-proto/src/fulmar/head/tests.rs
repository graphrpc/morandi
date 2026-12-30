use ::fulmar::proto::h1::{Connection, General, Item, MAX_HEAD_BYTES, MAX_HEADERS, Server};

use super::RequestHead;

/// The head a server connection reads out of `input`, kept.
fn kept(input: &[u8]) -> RequestHead {
  let mut connection = Connection::<Server, General>::new();
  let mut items = connection.handle(input);
  let Some(Item::Head { view, .. }) = items.next().unwrap() else {
    panic!("the request head comes first");
  };
  RequestHead::keep(&view)
}

#[test]
fn a_kept_head_outlives_its_input() {
  let input = b"POST /graphql?x=1 HTTP/1.1\r\nHost: h\r\nContent-Type: application/json\r\n\
                Content-Length: 0\r\nX-Twice: a\r\nx-twice: b\r\n\r\n"
    .to_vec();
  let head = kept(&input);
  drop(input);

  assert_eq!(head.header("content-type"), Some(&b"application/json"[..]));
  assert_eq!(head.header("CONTENT-TYPE"), Some(&b"application/json"[..]));
  assert_eq!(head.header("absent"), None);
  let twice: Vec<&[u8]> = head.headers("X-TWICE").collect();
  assert_eq!(twice, [&b"a"[..], &b"b"[..]]);
  assert_eq!(head.method(), "POST");
  assert_eq!(head.path_and_query(), Some("/graphql?x=1"));
}

#[test]
fn a_kept_heads_view_answers_what_the_head_does() {
  let head = kept(b"GET / HTTP/1.1\r\nHost: h\r\nAccept: */*\r\n\r\n");
  assert_eq!(head.view().header("accept"), head.header("accept"));
  assert_eq!(head.view().field_count(), 2);
}

#[test]
fn a_kept_heads_debug_prints_no_value() {
  let head = kept(
    b"GET /graphql?token=hunter2 HTTP/1.1\r\nHost: secret-host\r\n\
      Authorization: Bearer s3cret\r\nCookie: session=abc\r\n\r\n",
  );
  let printed = format!("{head:?}");
  for value in [
    "s3cret",
    "Bearer",
    "session=abc",
    "secret-host",
    "hunter2",
    "token",
  ] {
    assert!(!printed.contains(value), "`{value}` appears in {printed}");
  }
  assert!(printed.contains("GET"), "{printed}");
  assert!(printed.contains("/graphql"), "{printed}");
}

#[test]
fn path_and_query_is_none_for_asterisk_form() {
  let asterisk = kept(b"OPTIONS * HTTP/1.1\r\nHost: h\r\n\r\n");
  assert_eq!(asterisk.method(), "OPTIONS");
  assert_eq!(asterisk.path_and_query(), None);

  let absolute = kept(b"GET http://x HTTP/1.1\r\nHost: x\r\n\r\n");
  assert_eq!(absolute.path_and_query(), Some(""));

  let origin = kept(b"GET /a?b HTTP/1.1\r\nHost: x\r\n\r\n");
  assert_eq!(origin.path_and_query(), Some("/a?b"));
}

/// Whether `head` answers what its view answers by a walk of the block, for each of `names`, both
/// with the lines that were found when it was kept and without memory for them.
#[track_caller]
fn assert_answers_as_the_view(mut head: RequestHead, names: &[&str]) {
  assert!(head.fields.is_some());
  let copy = head.clone();
  assert!(copy.fields.is_some());
  let view = copy.view();
  for is_found in [true, false] {
    for name in names {
      let walked: Vec<&[u8]> = view.header_all(name).collect();
      assert_eq!(head.headers(name).collect::<Vec<_>>(), walked, "{name}");
      assert_eq!(head.header(name), walked.first().copied(), "{name}");
      assert_eq!(copy.header(name), walked.first().copied(), "{name}");
    }
    if is_found {
      head.fields = None;
    }
  }
}

#[test]
fn a_kept_head_answers_as_a_walk_does() {
  const NAMES: [&str; 8] = [
    "Accept",
    "ACCEPT",
    "accept-",
    "Origin",
    "origiN",
    "X",
    "x-Long-Name-Of-A-Field",
    "Cookie",
  ];
  const VALUES: [&str; 7] = ["", "a", "a, b", ": x: ", "  \t", "accept", "caf\u{e9}"];
  let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
  let mut below = |n: usize| {
    seed ^= seed << 13;
    seed ^= seed >> 7;
    seed ^= seed << 17;
    usize::try_from(seed % u64::try_from(n).unwrap()).unwrap()
  };
  for _ in 0..500 {
    let mut request = b"GET / HTTP/1.1\r\nHost: h\r\n".to_vec();
    for _ in 0..below(20) {
      let name = NAMES[below(NAMES.len())];
      let value = VALUES[below(VALUES.len())].repeat(1 + below(90));
      request.extend_from_slice(format!("{name}:{value}\r\n").as_bytes());
    }
    request.extend_from_slice(b"\r\n");
    let mut names = NAMES.to_vec();
    names.extend(["Host", "Absent", ""]);
    assert_answers_as_the_view(kept(&request), &names);
  }
}

#[test]
fn a_kept_head_holds_the_largest_that_is_read() {
  let mut most = b"GET / HTTP/1.1\r\nHost: h\r\n".to_vec();
  for at in 1..MAX_HEADERS {
    most.extend_from_slice(format!("X-{at}: {at}\r\n").as_bytes());
  }
  most.extend_from_slice(b"\r\n");
  let head = kept(&most);
  assert_eq!(head.header("x-63"), Some(&b"63"[..]));
  assert_answers_as_the_view(head, &["X-1", "x-40", "X-63", "X-64", "Host"]);

  for (before, after) in [("X: ", ""), ("", ": v")] {
    let start = format!("GET / HTTP/1.1\r\nHost: h\r\n{before}");
    let end = format!("{after}\r\n\r\n");
    let long = "a".repeat(MAX_HEAD_BYTES - start.len() - end.len());
    let head = kept(format!("{start}{long}{end}").as_bytes());
    assert_answers_as_the_view(head, &["X", &long, "Host"]);
  }
}
