//! What a schema holds, as a table is compared with it.

use std::{borrow::ToOwned, boxed::Box};

use morandi_compiler::schema::{
  InputValueDef, PackedType, RootOperation, Schema, TypeId, TypeKind,
};

use crate::table::check::{Of, Served, ServedField, ServedInput, ServedType};

impl From<&Schema> for Served {
  fn from(schema: &Schema) -> Self {
    let name = |id: TypeId| schema.name(schema.type_def(id).name()).to_owned();
    let inputs = |inputs: &[InputValueDef]| {
      let input = |input: &InputValueDef| ServedInput {
        name: schema.name(input.name()).to_owned(),
        ty: served_type(schema, input.ty()),
      };
      inputs.iter().map(input).collect()
    };
    let is_root = |id| {
      let mut operations = RootOperation::ALL.iter();
      operations.any(|&operation| schema.root(operation) == Some(id))
    };
    let of = |id: TypeId, kind| match kind {
      TypeKind::Object => Of::Object {
        is_root: is_root(id),
        gives_events: schema.root(RootOperation::Subscription) == Some(id),
        fields: schema
          .field_rows(id)
          .map(|(row, field)| ServedField {
            number: row.get(),
            name: schema.name(field.name()).to_owned(),
            ty: served_type(schema, field.ty()),
            takes: inputs(schema.inputs(field.args())),
          })
          .collect(),
      },
      TypeKind::Interface | TypeKind::Union => {
        Of::Abstract(schema.possible_object_ids(id).map(name).collect())
      }
      TypeKind::InputObject => Of::Input(inputs(schema.input_fields_of(id))),
      TypeKind::Enum => {
        let values = schema.enum_values_of(id).iter();
        Of::Enum(values.map(|&value| schema.name(value).to_owned()).collect())
      }
      TypeKind::Scalar => Of::Scalar,
    };
    let types = schema.types().iter().zip(0..);
    Self {
      types: types
        .map(|(ty, id)| {
          (
            schema.name(ty.name()).to_owned(),
            of(TypeId::new(id), ty.kind()),
          )
        })
        .collect(),
    }
  }
}

fn served_type(schema: &Schema, ty: PackedType) -> ServedType {
  if ty.is_non_null() {
    return ServedType::NonNull(Box::new(served_type(schema, ty.nullable())));
  }
  match ty.list_item() {
    Some(item) => ServedType::List(Box::new(served_type(schema, item))),
    None => ServedType::Named(schema.name(ty.base()).to_owned()),
  }
}
