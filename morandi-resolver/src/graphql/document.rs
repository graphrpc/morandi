//! A document that a program has checked, and that is asked again and again.

use core::{error::Error, fmt, ops::ControlFlow};
use std::sync::Arc;

use morandi_proto::RequestErrors;
use morandi_compiler::{
  graphql::{Diagnostic, Scratch, Sink, validate_executable},
  schema::Schema,
};
use morandi_parser::{
  graphql::{Syntactic, ast::ExecutableDocument},
  lexer::tokora::utils::IntoComponents as _,
};

use super::{Operation, Program, Response};
use crate::{Held, Holds, Kind, Resolver, Shared, Utf8Bytes};

/// A document that a [`Program`] has checked, which [`Program::prepare`] makes. It is asked as often
/// as somebody wants, and nothing of it is parsed or validated again.
///
/// It holds its program, with the limits that the program had. So no program of another schema can
/// run it. A clone is a count, and in a [`Shared`] program it goes to every thread.
pub struct Document<R: Resolver, K: Kind = Shared>(Arc<Checked<R, K>>);

/// What a [`Document`] is made of.
pub(super) struct Checked<R: Resolver, K: Kind> {
  pub(super) program: Program<R, K>,
  pub(super) document: Arc<ExecutableDocument<Utf8Bytes>>,
  /// The text that the document was made of. The places of an error are counted in it, and nobody
  /// reads it for anything else.
  pub(super) text: Utf8Bytes,
}

impl<R: Resolver, K: Kind> Document<R, K> {
  /// Out of a document that the schema of `program` allows. Whoever calls this has seen to that, and
  /// nothing behind it asks where the document comes from.
  ///
  /// `text` is what the document was made of. Over another one, or over none, the places in an error
  /// are wrong, and nothing else is.
  fn new(program: Program<R, K>, document: ExecutableDocument<Utf8Bytes>, text: Utf8Bytes) -> Self {
    Self(Arc::new(Checked {
      program,
      document: Arc::new(document),
      text,
    }))
  }

  pub(super) fn checked(&self) -> &Checked<R, K> {
    &self.0
  }

  /// One operation of it, which `context` asks. Nothing runs until it is awaited.
  pub fn call(&self, context: R::Context) -> Operation<R, K>
  where
    K: Holds<R::Context>,
  {
    Operation::new(self.clone(), Held::new(context))
  }
}

impl<R: Resolver, K: Kind> Clone for Document<R, K> {
  fn clone(&self) -> Self {
    Self(Arc::clone(&self.0))
  }
}

/// Prints its text.
impl<R: Resolver, K: Kind> fmt::Debug for Document<R, K> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_tuple("Document").field(&self.0.text).finish()
  }
}

impl<R: Resolver, K: Kind> Program<R, K> {
  /// Parses and validates `text`, a document of GraphQL. A program does so once for each document,
  /// where it starts, and [calls](Document::call) what this gives.
  ///
  /// It is the door for a query that nobody knows when the program is compiled: one of a tool, of a
  /// client, or of a test. The typed way, for a query that is known then, comes from the code
  /// generator.
  ///
  /// How deep `text` nests is bounded, and its length is not: whoever takes it from a client bounds
  /// that.
  ///
  /// # Errors
  ///
  /// [`PrepareError`], which says all that the parser or the validator has found, as far as the program's
  /// limits have room for it.
  pub fn prepare(&self, text: &str) -> Result<Document<R, K>, PrepareError> {
    let text = Utf8Bytes::copy_from_str(text);
    let parts = self.parts();
    let (schema, limits) = (&*parts.table.schema, &parts.limits);

    let mut errors = RequestErrors::new(limits);
    let parsed = Syntactic::new().executable_document(&text, &mut errors);
    let Ok(parsed) = parsed else {
      let errors = errors.finish("the document has a syntax error");
      return Err(PrepareError(Response::refused::<K>(&errors, &text)));
    };
    let document = parsed.into_components().document;
    let mut errors = Violations {
      schema,
      errors: RequestErrors::new(limits),
    };
    let mut scratch = Scratch::new();
    let valid = validate_executable(schema, &document, &mut scratch, &parts.budget, &mut errors);
    if valid.is_err() {
      let errors = errors.errors.finish("the document is not valid");
      return Err(PrepareError(Response::refused::<K>(&errors, &text)));
    }
    Ok(Document::new(self.clone(), document, text))
  }
}

/// The request errors that a validator finds, which read as text beside a schema alone.
struct Violations<'l, V> {
  schema: &'l Schema,
  errors: RequestErrors<'l, V>,
}

impl<S: AsRef<[u8]>, V> Sink<S> for Violations<'_, V> {
  fn diagnostic(&mut self, diagnostic: Diagnostic<S>) -> ControlFlow<()> {
    self.errors.list(&diagnostic.display(self.schema))
  }
}

/// Why a document is refused: it does not parse, or the schema does not allow it.
///
/// It prints what a client would read who has sent the document: each error, and where it stands.
#[derive(Clone, PartialEq, Eq)]
pub struct PrepareError(Response);

impl PrepareError {
  /// The response to a client who has sent the document.
  pub fn into_response(self) -> Response {
    self.0
  }
}

impl fmt::Display for PrepareError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(&self.0, f)
  }
}

impl fmt::Debug for PrepareError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(self, f)
  }
}

impl Error for PrepareError {}
