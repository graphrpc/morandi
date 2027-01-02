//! Resolving GraphQL September 2025 §2.14 schema coordinates against a compiled [`Schema`].
//!
//! Resolution runs solely over [`Schema`]'s indexed tables (`NameIndex` symbol lookup plus binary
//! search over each sym-sorted table group) with zero linear scans and zero heap allocations.
//!
//! Every miss returns a [`CoordinateError`] naming the exact missing or wrong-kind part and
//! distinguishing a missing leaf ([`CoordinateError::is_missing_leaf`]) from a missing or
//! incompatible containing element ([`CoordinateError::is_missing_container`]), matching §2.14's
//! leaf-vs-container semantics.

use core::fmt;

use derive_more::IsVariant;
use morandi_parser::graphql::coordinate::{CoordinateName, SchemaCoordinate};
use tokora::SimpleSpan;

use super::{
  DirectiveDef, FieldDef, FieldRow, InputValueDef, Schema, Sym, TypeDef, TypeId, TypeKind,
};

/// A schema element resolved from a [`SchemaCoordinate`] against a compiled [`Schema`].
///
/// Covers all seven element kinds of GraphQL §2.14: named type, field, input field, enum value,
/// field argument, directive, and directive argument. Each variant carries the schema indices
/// needed to read metadata or defaults directly without another lookup.
#[derive(Debug, Clone, Copy, IsVariant)]
#[non_exhaustive]
pub enum SchemaElement<'a> {
  /// A named type (`Type`).
  Type {
    /// The resolved type's id in the schema.
    id: TypeId,
    /// The resolved type definition.
    def: &'a TypeDef,
  },
  /// A field on an object or interface type (`Type.field`).
  Field {
    /// The containing object or interface type's id.
    type_id: TypeId,
    /// The field's global row in [`Schema::field_at`].
    row: FieldRow,
    /// The field's position in [`Schema::fields_of`] and [`Schema::field_meta_of`].
    index: usize,
    /// The resolved field definition.
    def: &'a FieldDef,
  },
  /// An input field on an input object type (`InputType.field`).
  InputField {
    /// The containing input object type's id.
    type_id: TypeId,
    /// The field's position in [`Schema::input_fields_of`], [`Schema::input_field_meta_of`], and
    /// [`Schema::input_field_default`].
    index: usize,
    /// The resolved input field definition.
    def: &'a InputValueDef,
  },
  /// A value on an enum type (`EnumType.VALUE`).
  EnumValue {
    /// The containing enum type's id.
    type_id: TypeId,
    /// The value's position in [`Schema::enum_values_of`] and [`Schema::enum_value_meta_of`].
    index: usize,
    /// The interned enum value name.
    value: Sym,
  },
  /// An argument on an object or interface field (`Type.field(arg:)`).
  FieldArgument {
    /// The containing object or interface type's id.
    type_id: TypeId,
    /// The containing field's global row in [`Schema::field_at`].
    field_row: FieldRow,
    /// The containing field's position in [`Schema::fields_of`] and [`Schema::field_meta_of`].
    field_index: usize,
    /// The containing field definition.
    field: &'a FieldDef,
    /// The argument's position in [`Schema::inputs`], [`Schema::input_meta`], and
    /// [`Schema::input_default`] for `field.args()`.
    index: usize,
    /// The resolved argument definition.
    def: &'a InputValueDef,
  },
  /// A directive definition (`@directive`).
  Directive {
    /// The directive's position in [`Schema::directives`] and [`Schema::directive_meta`].
    index: usize,
    /// The resolved directive definition.
    def: &'a DirectiveDef,
  },
  /// An argument on a directive definition (`@directive(arg:)`).
  DirectiveArgument {
    /// The containing directive's position in [`Schema::directives`] and [`Schema::directive_meta`].
    directive_index: usize,
    /// The containing directive definition.
    directive: &'a DirectiveDef,
    /// The argument's position in [`Schema::inputs`], [`Schema::input_meta`], and
    /// [`Schema::input_default`] for `directive.args()`.
    index: usize,
    /// The resolved argument definition.
    def: &'a InputValueDef,
  },
}

impl SchemaElement<'_> {
  /// Returns the containing or resolved [`TypeId`] for type, field, input-field, enum-value, and
  /// field-argument elements, or `None` for directives and directive arguments.
  #[inline]
  pub const fn type_id(&self) -> Option<TypeId> {
    match self {
      Self::Type { id, .. } => Some(*id),
      Self::Field { type_id, .. }
      | Self::InputField { type_id, .. }
      | Self::EnumValue { type_id, .. }
      | Self::FieldArgument { type_id, .. } => Some(*type_id),
      Self::Directive { .. } | Self::DirectiveArgument { .. } => None,
    }
  }
}

impl PartialEq for SchemaElement<'_> {
  #[inline]
  fn eq(&self, other: &Self) -> bool {
    match (self, other) {
      (Self::Type { id: a, def: da }, Self::Type { id: b, def: db }) => {
        a == b && da.name() == db.name() && da.kind() == db.kind()
      }
      (
        Self::Field {
          type_id: ta,
          row: ra,
          index: ia,
          def: da,
        },
        Self::Field {
          type_id: tb,
          row: rb,
          index: ib,
          def: db,
        },
      ) => ta == tb && ra == rb && ia == ib && da.name() == db.name(),
      (
        Self::InputField {
          type_id: ta,
          index: ia,
          def: da,
        },
        Self::InputField {
          type_id: tb,
          index: ib,
          def: db,
        },
      ) => ta == tb && ia == ib && da.name() == db.name(),
      (
        Self::EnumValue {
          type_id: ta,
          index: ia,
          value: va,
        },
        Self::EnumValue {
          type_id: tb,
          index: ib,
          value: vb,
        },
      ) => ta == tb && ia == ib && va == vb,
      (
        Self::FieldArgument {
          type_id: ta,
          field_row: ra,
          field_index: fia,
          field: fa,
          index: ia,
          def: da,
        },
        Self::FieldArgument {
          type_id: tb,
          field_row: rb,
          field_index: fib,
          field: fb,
          index: ib,
          def: db,
        },
      ) => {
        ta == tb
          && ra == rb
          && fia == fib
          && fa.name() == fb.name()
          && ia == ib
          && da.name() == db.name()
      }
      (Self::Directive { index: ia, def: da }, Self::Directive { index: ib, def: db }) => {
        ia == ib && da.name() == db.name()
      }
      (
        Self::DirectiveArgument {
          directive_index: dia,
          directive: dfa,
          index: ia,
          def: da,
        },
        Self::DirectiveArgument {
          directive_index: dib,
          directive: dfb,
          index: ib,
          def: db,
        },
      ) => dia == dib && dfa.name() == dfb.name() && ia == ib && da.name() == db.name(),
      _ => false,
    }
  }
}

impl Eq for SchemaElement<'_> {}

/// Why [`Schema::resolve_coordinate`] did not find a schema element.
///
/// Every variant identifies the exact missing or incompatible segment of the coordinate together
/// with its byte span. Under GraphQL §2.14, a missing leaf yields no element without error
/// ([`is_missing_leaf`](Self::is_missing_leaf)), whereas a missing or wrong-kind containing
/// element is a resolution error ([`is_missing_container`](Self::is_missing_container)).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, IsVariant)]
#[non_exhaustive]
pub enum CoordinateError<'a> {
  /// The named type does not exist in the schema.
  ///
  /// `is_container` is `false` for `Type` (missing leaf) and `true` for `Type.member` or
  /// `Type.field(arg:)` (missing containing type).
  UnknownType {
    /// The missing type name and its span in the coordinate.
    name: CoordinateName<'a>,
    /// Whether the missing type was a containing element rather than the leaf.
    is_container: bool,
  },
  /// A member coordinate (`Type.member`) named a type that has no members (`Scalar` or `Union`).
  TypeHasNoMembers {
    /// The resolved type's id.
    type_id: TypeId,
    /// The type name and its span in the coordinate.
    name: CoordinateName<'a>,
    /// The type's kind (`TypeKind::Scalar` or `TypeKind::Union`).
    kind: TypeKind,
  },
  /// An argument coordinate (`Type.field(arg:)`) named a type that has no fields (`Scalar`,
  /// `Union`, `Enum`, or `InputObject`).
  TypeHasNoFields {
    /// The resolved type's id.
    type_id: TypeId,
    /// The type name and its span in the coordinate.
    name: CoordinateName<'a>,
    /// The type's kind.
    kind: TypeKind,
  },
  /// The named field does not exist on the object or interface type.
  ///
  /// `is_container` is `false` for `Type.field` (missing leaf) and `true` for `Type.field(arg:)`
  /// (missing containing field).
  UnknownField {
    /// The containing object or interface type's id.
    type_id: TypeId,
    /// The containing type name.
    type_name: CoordinateName<'a>,
    /// The missing field name and its span in the coordinate.
    field: CoordinateName<'a>,
    /// Whether the missing field was a containing element rather than the leaf.
    is_container: bool,
  },
  /// The named input field does not exist on the input object type (`InputType.field`).
  UnknownInputField {
    /// The containing input object type's id.
    type_id: TypeId,
    /// The containing input object type name.
    type_name: CoordinateName<'a>,
    /// The missing input field name and its span in the coordinate.
    field: CoordinateName<'a>,
  },
  /// The named value does not exist on the enum type (`EnumType.VALUE`).
  UnknownEnumValue {
    /// The containing enum type's id.
    type_id: TypeId,
    /// The containing enum type name.
    type_name: CoordinateName<'a>,
    /// The missing enum value name and its span in the coordinate.
    value: CoordinateName<'a>,
  },
  /// The named argument does not exist on the field (`Type.field(arg:)`).
  UnknownFieldArgument {
    /// The containing object or interface type's id.
    type_id: TypeId,
    /// The containing type name.
    type_name: CoordinateName<'a>,
    /// The containing field's global row in the schema.
    field_row: FieldRow,
    /// The containing field name.
    field: CoordinateName<'a>,
    /// The missing argument name and its span in the coordinate.
    argument: CoordinateName<'a>,
  },
  /// The named directive does not exist in the schema.
  ///
  /// `is_container` is `false` for `@directive` (missing leaf) and `true` for `@directive(arg:)`
  /// (missing containing directive).
  UnknownDirective {
    /// The missing directive name and its span in the coordinate.
    name: CoordinateName<'a>,
    /// Whether the missing directive was a containing element rather than the leaf.
    is_container: bool,
  },
  /// The named argument does not exist on the directive (`@directive(arg:)`).
  UnknownDirectiveArgument {
    /// The containing directive's position in [`Schema::directives`].
    directive_index: usize,
    /// The containing directive name.
    directive: CoordinateName<'a>,
    /// The missing argument name and its span in the coordinate.
    argument: CoordinateName<'a>,
  },
}

impl CoordinateError<'_> {
  /// Returns the byte span in the coordinate of the missing or wrong-kind segment.
  #[inline]
  pub const fn span(&self) -> SimpleSpan {
    match self {
      Self::UnknownType { name, .. }
      | Self::TypeHasNoMembers { name, .. }
      | Self::TypeHasNoFields { name, .. }
      | Self::UnknownDirective { name, .. } => name.span(),
      Self::UnknownField { field, .. } | Self::UnknownInputField { field, .. } => field.span(),
      Self::UnknownEnumValue { value, .. } => value.span(),
      Self::UnknownFieldArgument { argument, .. }
      | Self::UnknownDirectiveArgument { argument, .. } => argument.span(),
    }
  }

  /// Returns `true` when a non-leaf containing element is missing or has an incompatible type
  /// kind — the error condition specified by GraphQL §2.14.
  #[inline]
  pub const fn is_missing_container(&self) -> bool {
    match self {
      Self::UnknownType { is_container, .. }
      | Self::UnknownField { is_container, .. }
      | Self::UnknownDirective { is_container, .. } => *is_container,
      Self::TypeHasNoMembers { .. } | Self::TypeHasNoFields { .. } => true,
      Self::UnknownInputField { .. }
      | Self::UnknownEnumValue { .. }
      | Self::UnknownFieldArgument { .. }
      | Self::UnknownDirectiveArgument { .. } => false,
    }
  }

  /// Returns `true` when every containing element exists with a compatible kind and only the leaf
  /// element is absent from the schema.
  #[inline]
  pub const fn is_missing_leaf(&self) -> bool {
    !self.is_missing_container()
  }
}

impl fmt::Display for CoordinateError<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::UnknownType { name, .. } => {
        write!(f, "type `{name}` is not defined in the schema")
      }
      Self::TypeHasNoMembers { name, kind, .. } => {
        write!(f, "type `{name}` ({kind}) has no members")
      }
      Self::TypeHasNoFields { name, kind, .. } => {
        write!(f, "type `{name}` ({kind}) has no fields")
      }
      Self::UnknownField {
        type_name, field, ..
      } => {
        write!(f, "field `{field}` is not defined on type `{type_name}`")
      }
      Self::UnknownInputField {
        type_name, field, ..
      } => {
        write!(
          f,
          "input field `{field}` is not defined on input object `{type_name}`"
        )
      }
      Self::UnknownEnumValue {
        type_name, value, ..
      } => {
        write!(
          f,
          "enum value `{value}` is not defined on enum `{type_name}`"
        )
      }
      Self::UnknownFieldArgument {
        type_name,
        field,
        argument,
        ..
      } => {
        write!(
          f,
          "argument `{argument}` is not defined on field `{type_name}.{field}`"
        )
      }
      Self::UnknownDirective { name, .. } => {
        write!(f, "directive `@{name}` is not defined in the schema")
      }
      Self::UnknownDirectiveArgument {
        directive,
        argument,
        ..
      } => {
        write!(
          f,
          "argument `{argument}` is not defined on directive `@{directive}`"
        )
      }
    }
  }
}

impl core::error::Error for CoordinateError<'_> {}

impl Schema {
  /// Resolves a parsed GraphQL §2.14 [`SchemaCoordinate`] against this compiled schema.
  ///
  /// Uses only the schema's symbol index and sorted table groups (no linear scans, no heap
  /// allocations). Built-in scalars (`Int`, `Float`, `String`, `Boolean`, `ID`) and built-in
  /// directives (`@skip`, `@include`, `@deprecated`, `@specifiedBy`, `@oneOf`) live in those
  /// tables and resolve alongside user definitions.
  ///
  /// Member coordinates reject `Scalar` and `Union` types (including union meta-fields such as
  /// `MyUnion.__typename`), and argument coordinates reject every type kind other than `Object`
  /// and `Interface`, per §2.14.
  ///
  /// On a miss, [`CoordinateError`] identifies the exact missing or incompatible part and whether
  /// it was a leaf ([`CoordinateError::is_missing_leaf`]) or a containing element
  /// ([`CoordinateError::is_missing_container`]).
  ///
  /// ```
  /// use morandi_compiler::schema::{Schema, SchemaElement};
  /// use morandi_parser::graphql::{
  ///   parse_schema_coordinate,
  ///   syntactic::{self, type_system_document},
  /// };
  ///
  /// let sdl = "type Query { search(query: String!): [String] }";
  /// let doc = syntactic::parse(type_system_document, sdl).unwrap();
  /// let schema = Schema::build(&doc).unwrap();
  ///
  /// let coord = parse_schema_coordinate("Query.search(query:)").unwrap();
  /// let elem = schema.resolve_coordinate(&coord).unwrap();
  /// assert!(matches!(elem, SchemaElement::FieldArgument { .. }));
  /// ```
  pub fn resolve_coordinate<'s, 'a>(
    &'s self,
    coordinate: &SchemaCoordinate<'a>,
  ) -> Result<SchemaElement<'s>, CoordinateError<'a>> {
    match coordinate {
      SchemaCoordinate::Type(coord) => {
        let name = coord.name();
        let Some(id) = self.sym(name.as_bytes()).and_then(|s| self.type_of_sym(s)) else {
          return Err(CoordinateError::UnknownType {
            name,
            is_container: false,
          });
        };
        Ok(SchemaElement::Type {
          id,
          def: self.type_def(id),
        })
      }
      SchemaCoordinate::Member(coord) => {
        let type_name = coord.type_name();
        let Some(type_id) = self
          .sym(type_name.as_bytes())
          .and_then(|s| self.type_of_sym(s))
        else {
          return Err(CoordinateError::UnknownType {
            name: type_name,
            is_container: true,
          });
        };
        let type_def = self.type_def(type_id);
        let member = coord.member_name();

        match type_def.kind() {
          TypeKind::Scalar | TypeKind::Union => Err(CoordinateError::TypeHasNoMembers {
            type_id,
            name: type_name,
            kind: type_def.kind(),
          }),
          TypeKind::Enum => {
            let Some(sym) = self.sym(member.as_bytes()) else {
              return Err(CoordinateError::UnknownEnumValue {
                type_id,
                type_name,
                value: member,
              });
            };
            let values = self.enum_values_of(type_id);
            let Ok(index) = values.binary_search_by_key(&sym.get(), Sym::get) else {
              return Err(CoordinateError::UnknownEnumValue {
                type_id,
                type_name,
                value: member,
              });
            };
            Ok(SchemaElement::EnumValue {
              type_id,
              index,
              value: values[index],
            })
          }
          TypeKind::InputObject => {
            let Some(sym) = self.sym(member.as_bytes()) else {
              return Err(CoordinateError::UnknownInputField {
                type_id,
                type_name,
                field: member,
              });
            };
            let fields = self.input_fields_of(type_id);
            let Ok(index) = fields.binary_search_by_key(&sym.get(), |f| f.name().get()) else {
              return Err(CoordinateError::UnknownInputField {
                type_id,
                type_name,
                field: member,
              });
            };
            Ok(SchemaElement::InputField {
              type_id,
              index,
              def: &fields[index],
            })
          }
          TypeKind::Object | TypeKind::Interface => {
            let Some(sym) = self.sym(member.as_bytes()) else {
              return Err(CoordinateError::UnknownField {
                type_id,
                type_name,
                field: member,
                is_container: false,
              });
            };
            let Some((row, def)) = self.field_row(type_id, sym) else {
              return Err(CoordinateError::UnknownField {
                type_id,
                type_name,
                field: member,
                is_container: false,
              });
            };
            let index = (row.get() - type_def.fields().start()) as usize;
            Ok(SchemaElement::Field {
              type_id,
              row,
              index,
              def,
            })
          }
        }
      }
      SchemaCoordinate::Argument(coord) => {
        let type_name = coord.type_name();
        let Some(type_id) = self
          .sym(type_name.as_bytes())
          .and_then(|s| self.type_of_sym(s))
        else {
          return Err(CoordinateError::UnknownType {
            name: type_name,
            is_container: true,
          });
        };
        let type_def = self.type_def(type_id);
        match type_def.kind() {
          TypeKind::Object | TypeKind::Interface => {}
          kind => {
            return Err(CoordinateError::TypeHasNoFields {
              type_id,
              name: type_name,
              kind,
            });
          }
        }

        let field_name = coord.field_name();
        let Some((field_row, field)) = self
          .sym(field_name.as_bytes())
          .and_then(|s| self.field_row(type_id, s))
        else {
          return Err(CoordinateError::UnknownField {
            type_id,
            type_name,
            field: field_name,
            is_container: true,
          });
        };
        let field_index = (field_row.get() - type_def.fields().start()) as usize;

        let arg_name = coord.argument_name();
        let Some(arg_sym) = self.sym(arg_name.as_bytes()) else {
          return Err(CoordinateError::UnknownFieldArgument {
            type_id,
            type_name,
            field_row,
            field: field_name,
            argument: arg_name,
          });
        };
        let args = self.inputs(field.args());
        let Ok(index) = args.binary_search_by_key(&arg_sym.get(), |a| a.name().get()) else {
          return Err(CoordinateError::UnknownFieldArgument {
            type_id,
            type_name,
            field_row,
            field: field_name,
            argument: arg_name,
          });
        };
        Ok(SchemaElement::FieldArgument {
          type_id,
          field_row,
          field_index,
          field,
          index,
          def: &args[index],
        })
      }
      SchemaCoordinate::Directive(coord) => {
        let name = coord.name();
        let Some(sym) = self.sym(name.as_bytes()) else {
          return Err(CoordinateError::UnknownDirective {
            name,
            is_container: false,
          });
        };
        let directives = self.directives();
        let Ok(index) = directives.binary_search_by_key(&sym.get(), |d| d.name().get()) else {
          return Err(CoordinateError::UnknownDirective {
            name,
            is_container: false,
          });
        };
        Ok(SchemaElement::Directive {
          index,
          def: &directives[index],
        })
      }
      SchemaCoordinate::DirectiveArgument(coord) => {
        let directive_name = coord.directive_name();
        let Some(dir_sym) = self.sym(directive_name.as_bytes()) else {
          return Err(CoordinateError::UnknownDirective {
            name: directive_name,
            is_container: true,
          });
        };
        let directives = self.directives();
        let Ok(directive_index) =
          directives.binary_search_by_key(&dir_sym.get(), |d| d.name().get())
        else {
          return Err(CoordinateError::UnknownDirective {
            name: directive_name,
            is_container: true,
          });
        };
        let directive = &directives[directive_index];

        let arg_name = coord.argument_name();
        let Some(arg_sym) = self.sym(arg_name.as_bytes()) else {
          return Err(CoordinateError::UnknownDirectiveArgument {
            directive_index,
            directive: directive_name,
            argument: arg_name,
          });
        };
        let args = self.inputs(directive.args());
        let Ok(index) = args.binary_search_by_key(&arg_sym.get(), |a| a.name().get()) else {
          return Err(CoordinateError::UnknownDirectiveArgument {
            directive_index,
            directive: directive_name,
            argument: arg_name,
          });
        };
        Ok(SchemaElement::DirectiveArgument {
          directive_index,
          directive,
          index,
          def: &args[index],
        })
      }
      _ => unreachable!("all SchemaCoordinate variants are handled"),
    }
  }
}

#[cfg(test)]
mod tests;
