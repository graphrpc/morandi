//! Macros (`object!`, `union!`, `input!`, `arguments!`, `enumeration!`) with empty unions and
//! schema-defined names matching every parameter or local variable name a macro might introduce.

use morandi_resolver::{
  Arguments, Fields, Input, Local, Output, OutputKind, Shared, Type, Written, arguments,
  enumeration, input, object, union,
};

#[derive(Debug)]
pub enum EmptyNode {}

union!(EmptyNode = "Node" {});

#[derive(Debug)]
pub struct K {
  pub row: i32,
}

object!(K = "K");

#[derive(Debug)]
pub enum U {
  K(K),
}

union!(U = "U" { K(K) = "K" });

#[derive(Debug, PartialEq)]
pub struct KInput {
  pub written: i32,
  pub input: i32,
}

input!(KInput = "KInput" { written: "written", input: "input" });

#[derive(Debug, PartialEq)]
pub struct KArgs {
  pub written: i32,
  pub args: i32,
}

arguments!(KArgs {
  written: "written",
  args: "args"
});

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KEnum {
  Value,
  Read,
  Name,
  Wanted,
}

enumeration!(KEnum = "KEnum" {
  Value = "VALUE",
  Read = "READ",
  Name = "NAME",
  Wanted = "WANTED",
});

// Separate module where the input, arguments, enum, and union types themselves are literally named `K`.
mod input_k {
  use morandi_resolver::input;

  #[derive(Debug, PartialEq)]
  pub struct K {
    pub written: i32,
  }

  input!(K = "K" { written: "written" });
}

mod args_k {
  use morandi_resolver::arguments;

  #[derive(Debug, PartialEq)]
  pub struct K {
    pub args: i32,
  }

  arguments!(K { args: "args" });
}

mod enum_k {
  use morandi_resolver::enumeration;

  #[derive(Debug, Clone, Copy, PartialEq)]
  pub enum K {
    A,
  }

  enumeration!(K = "K" { A = "A" });
}

mod union_k {
  use morandi_resolver::{object, union};

  #[derive(Debug)]
  pub struct Row;

  object!(Row = "Row");

  #[derive(Debug)]
  pub enum K {
    Row(Row),
  }

  union!(K = "K" { Row(Row) = "Row" });
}

mod object_str {
  use morandi_resolver::object;

  #[allow(non_camel_case_types)]
  #[derive(Debug)]
  pub struct str {
    pub value: i32,
  }

  object!(self::str = "Row");
}

#[test]
fn empty_union_implements_output() {
  assert_eq!(
    <EmptyNode as Output<Shared>>::describe(),
    Type::Named("Node")
  );
  assert_eq!(
    <EmptyNode as Output<Shared>>::__kind(),
    Some(OutputKind::Abstract)
  );
  assert_eq!(
    <EmptyNode as Output<Local>>::describe(),
    Type::Named("Node")
  );
  assert_eq!(
    <EmptyNode as Output<Local>>::__kind(),
    Some(OutputKind::Abstract)
  );
}

#[test]
fn macros_accept_type_named_k_and_local_names() {
  assert_eq!(<K as Output<Shared>>::describe(), Type::Named("K"));
  assert_eq!(<U as Output<Shared>>::describe(), Type::Named("U"));
  assert_eq!(<input_k::K as Input<Shared>>::describe(), Type::Named("K"));
  assert_eq!(<enum_k::K as Input<Shared>>::describe(), Type::Named("K"));
  assert_eq!(<enum_k::K as Output<Shared>>::describe(), Type::Named("K"));
  assert_eq!(<union_k::K as Output<Shared>>::describe(), Type::Named("K"));
  assert_eq!(<args_k::K as Arguments<Shared>>::describe().len(), 1);
  assert_eq!(<KArgs as Arguments<Shared>>::describe().len(), 2);

  let written = Written::<Shared>::Object(Fields::from_iter([
    ("written".into(), Written::Int(1)),
    ("input".into(), Written::Int(2)),
  ]));
  assert_eq!(
    KInput::read(&written).unwrap(),
    KInput {
      written: 1,
      input: 2
    }
  );

  let input_k_written =
    Written::<Shared>::Object(Fields::from_iter([("written".into(), Written::Int(3))]));
  assert_eq!(
    input_k::K::read(&input_k_written).unwrap(),
    input_k::K { written: 3 }
  );

  let args_k_fields = Fields::<Shared>::from_iter([("args".into(), Written::Int(4))]);
  assert_eq!(
    args_k::K::read(&args_k_fields).unwrap(),
    args_k::K { args: 4 }
  );

  let k_args_fields = Fields::<Shared>::from_iter([
    ("written".into(), Written::Int(5)),
    ("args".into(), Written::Int(6)),
  ]);
  assert_eq!(
    KArgs::read(&k_args_fields).unwrap(),
    KArgs {
      written: 5,
      args: 6
    }
  );

  let enum_val = Written::<Shared>::Enum("VALUE".into());
  assert_eq!(KEnum::read(&enum_val).unwrap(), KEnum::Value);
  assert_eq!(
    enum_k::K::read(&Written::<Shared>::Enum("A".into())).unwrap(),
    enum_k::K::A
  );

  let _ = <U as Output<Shared>>::into_value(U::K(K { row: 7 }));
  let _ = <union_k::K as Output<Shared>>::into_value(union_k::K::Row(union_k::Row));
  assert_eq!(
    <object_str::str as morandi_resolver::ObjectType>::NAME,
    "Row"
  );
  let row = object_str::str { value: 9 };
  assert_eq!(row.value, 9);
  let _ = <object_str::str as Output<Shared>>::into_value(row);
}
