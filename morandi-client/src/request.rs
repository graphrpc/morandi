//! What goes to a GraphQL server.

use serde::{Serialize, Serializer, ser::SerializeStruct as _};

use crate::Operation;

/// A request to a GraphQL server: serde writes it as `{"query", "operationName", "variables"}`, the body
/// that GraphQL over HTTP and `graphql-transport-ws` have.
///
/// ```
/// use morandi_client::{Operation, OperationKind, Request};
///
/// struct TeaQuery;
/// impl Operation for TeaQuery {
///   type Variables = ();
///   const NAME: &'static str = "Tea";
///   const KIND: OperationKind = OperationKind::Query;
///   const TEXT: &'static str = "query Tea{tea}";
/// }
///
/// let body = serde_json::to_string(&Request::of::<TeaQuery>(&())).unwrap();
/// assert_eq!(body, r#"{"query":"query Tea{tea}","operationName":"Tea","variables":null}"#);
/// ```
///
/// Of an operation without variables they are a null, which says the same as leaving them out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request<'a, V> {
  query: &'a str,
  operation_name: Option<&'a str>,
  variables: Option<&'a V>,
}

impl<'a, V> Request<'a, V> {
  /// A request for `query`, a document in standard GraphQL, with neither a name nor variables.
  pub const fn new(query: &'a str) -> Self {
    Self {
      query,
      operation_name: None,
      variables: None,
    }
  }

  /// The request for the operation `O` with `variables`.
  pub const fn of<O: Operation<Variables = V>>(variables: &'a V) -> Self {
    Self {
      query: O::TEXT,
      operation_name: Some(O::NAME),
      variables: Some(variables),
    }
  }

  /// The same request, for the operation of the document that is called `name`.
  #[must_use]
  pub const fn with_operation_name(mut self, name: &'a str) -> Self {
    self.operation_name = Some(name);
    self
  }

  /// The same request, with `variables`.
  #[must_use]
  pub const fn with_variables(mut self, variables: &'a V) -> Self {
    self.variables = Some(variables);
    self
  }

  /// The document.
  pub const fn query(&self) -> &'a str {
    self.query
  }

  /// The name of the operation that is asked for.
  pub const fn operation_name(&self) -> Option<&'a str> {
    self.operation_name
  }

  /// The variables.
  pub const fn variables(&self) -> Option<&'a V> {
    self.variables
  }
}

impl<V: Serialize> Serialize for Request<'_, V> {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    let len =
      1 + usize::from(self.operation_name.is_some()) + usize::from(self.variables.is_some());
    let mut body = serializer.serialize_struct("Request", len)?;
    body.serialize_field("query", self.query)?;
    match self.operation_name {
      Some(name) => body.serialize_field("operationName", name)?,
      None => body.skip_field("operationName")?,
    }
    match self.variables {
      Some(variables) => body.serialize_field("variables", variables)?,
      None => body.skip_field("variables")?,
    }
    body.end()
  }
}
