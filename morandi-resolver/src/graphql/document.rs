//! A document that a program has checked, and that is asked again and again.

use core::{
  error::Error,
  fmt::{self, Write as _},
  ops::ControlFlow,
};
use std::{string::String, sync::Arc};

use morandi_compiler::{
  graphql::{Diagnostic, Scratch, Sink, validate_executable},
  schema::{Schema, diagnostic::Diagnose},
};
use morandi_parser::{
  graphql::{Syntactic, ast::ExecutableDocument},
  layer::Report,
  lexer::{limits::SyntacticLimits, tokora::utils::IntoComponents as _},
};
use morandi_proto::{RequestErrors, json::Lines};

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
  ///
  /// No server is there to hand work to another thread. An answer that [blocks](crate::blocking), of a
  /// query too, and a [source](crate::blocking_source) that does, hold the thread that polls the
  /// operation for as long as they take. On a thread of a runtime that holds up all else that runs there.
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

/// The schema that `text` states, in GraphQL's language for schemas: what [`Answers::check`] compares
/// answers with. A build writes such a text beside the types of a schema.
///
/// [`Answers::check`]: crate::Answers::check
///
/// ```
/// use morandi_resolver::graphql::schema;
///
/// let shop = schema("type Query { name: String! }").unwrap();
/// assert!(shop.root(morandi_compiler::schema::RootOperation::Query).is_some());
///
/// let wrong = schema("type Query { name: Text! }").unwrap_err();
/// assert!(wrong.to_string().starts_with("1:"), "{wrong}");
/// ```
///
/// # Errors
///
/// [`SchemaError`]: it does not parse, or it is no schema.
pub fn schema(text: &str) -> Result<Arc<Schema>, SchemaError> {
  parsed(text, SyntacticLimits::new())
}

/// [`schema`], with a text that nests as deep as `limits` say.
pub(super) fn parsed(text: &str, limits: SyntacticLimits) -> Result<Arc<Schema>, SchemaError> {
  let mut errors = Found {
    lines: Lines::of(text),
    errors: String::new(),
  };
  let Ok(parsed) = Syntactic::with_limits(limits).type_system_document(text, &mut errors) else {
    return Err(SchemaError(errors.errors));
  };
  match Schema::build(parsed.document()) {
    Ok(schema) => Ok(Arc::new(schema)),
    Err(refused) => {
      for error in refused.errors() {
        errors.add(error.span().start(), error);
      }
      Err(SchemaError(errors.errors))
    }
  }
}

/// What is wrong with a schema's text: a line for each error, which begins with its line and column.
struct Found<'t> {
  lines: Lines<'t>,
  errors: String,
}

impl Found<'_> {
  fn add(&mut self, at: usize, error: &(impl fmt::Display + ?Sized)) {
    if !self.errors.is_empty() {
      self.errors.push('\n');
    }
    if let Some((line, column)) = self.lines.at(at) {
      let _ = write!(self.errors, "{line}:{column}: ");
    }
    let _ = write!(self.errors, "{error}");
  }
}

impl<E: Diagnose + ?Sized> Report<E> for Found<'_> {
  fn error(&mut self, error: &E) -> ControlFlow<()> {
    let at = error.primary().span().map_or(0, |span| span.start());
    self.add(at, error);
    ControlFlow::Continue(())
  }
}

/// Why a text is no schema: all that the parser or the check of it has found.
#[derive(Clone, PartialEq, Eq)]
pub struct SchemaError(String);

impl fmt::Display for SchemaError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.0)
  }
}

impl fmt::Debug for SchemaError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.0)
  }
}

impl Error for SchemaError {}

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
