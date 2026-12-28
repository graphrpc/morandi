use core::num::NonZeroU32;
use std::{
  string::{String, ToString as _},
  vec::Vec,
};

use morandi_parser::graphql::Syntactic;

use super::{RequestErrors, clip};
use crate::{Limits, RequestErrorResult};

fn messages(errors: &RequestErrorResult<()>) -> Vec<String> {
  errors.errors().map(|error| error.to_string()).collect()
}

#[test]
fn a_message_is_cut_between_two_characters() {
  let room = |bytes| {
    let bytes = NonZeroU32::new(bytes).unwrap();
    Limits::new().with_max_request_error_message_bytes(bytes)
  };
  assert_eq!(clip(&room(2), format_args!("a\u{e9}\u{e9}")), "a");
  assert_eq!(clip(&room(3), format_args!("a\u{e9}\u{e9}")), "a\u{e9}");
  let cut = RequestErrorResult::from_message(&room(1), format_args!("the document is empty"));
  assert_eq!(messages(&cut), ["t"]);
}

#[test]
fn a_step_lists_what_it_finds_or_is_said_otherwise() {
  let limits = Limits::new();
  let mut errors = RequestErrors::<()>::new(&limits);
  let parsed = Syntactic::new().executable_document("{ hello(", &mut errors);
  assert!(parsed.is_err());
  let listed = errors.finish("the document has a syntax error");
  assert_eq!(messages(&listed), ["unclosed `(`"]);
  assert_eq!(listed.errors().next().unwrap().locations().len(), 1);

  let silent = RequestErrors::<()>::new(&limits);
  let otherwise = silent.finish("the document is not valid");
  assert_eq!(messages(&otherwise), ["the document is not valid"]);
}
