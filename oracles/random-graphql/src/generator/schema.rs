//! Seeded GraphQL schema generator.

use crate::{
  model::{
    DirectiveDef, EnumDef, FieldDef, InputFieldDef, InputObjectDef, InterfaceDef, NamedType,
    ObjectDef, SchemaSpec, TypeRef, UnionDef,
  },
  rng::Rng,
};

fn inp_field(
  name: &str,
  ty: TypeRef,
  default_sdl: Option<&str>,
  dep: Option<&str>,
) -> InputFieldDef {
  InputFieldDef {
    name: name.to_owned(),
    ty,
    default_sdl: default_sdl.map(str::to_owned),
    deprecated: dep.map(str::to_owned),
  }
}

fn field_def(name: &str, args: Vec<InputFieldDef>, ty: TypeRef, dep: Option<&str>) -> FieldDef {
  FieldDef {
    name: name.to_owned(),
    args,
    ty,
    deprecated: dep.map(str::to_owned),
  }
}

/// Generates a guaranteed-valid schema with randomized optional features (second enum, `@oneOf`
/// input object, transitive interface `Named implements Node`, overlapping interface `Tagged`,
/// `@deprecated` markers, nested input defaults, Mutation, Subscription).
pub(super) fn gen_schema(
  rng: &mut Rng,
  force_mutation: Option<bool>,
  force_subscription: Option<bool>,
  force_one_of: bool,
  force_named_iface: bool,
) -> SchemaSpec {
  let has_role = rng.gen_bool(1, 2);
  let has_one_of = force_one_of || rng.gen_bool(3, 5);
  let has_named_iface = force_named_iface || rng.gen_bool(1, 2);
  let has_deprecated = rng.gen_bool(1, 2);
  let has_nested_patch_default = rng.gen_bool(2, 5);
  let has_mutation = force_mutation.unwrap_or_else(|| rng.gen_bool(3, 4));
  let has_subscription = force_subscription.unwrap_or_else(|| rng.gen_bool(2, 3));

  let mut status_vals = vec!["OPEN".to_owned(), "CLOSED".to_owned(), "PENDING".to_owned()];
  let mut status_dep = Vec::new();
  if has_deprecated {
    status_vals.push("LEGACY".to_owned());
    status_dep.push(("LEGACY".to_owned(), "old status".to_owned()));
  }
  let mut enums = vec![EnumDef {
    name: "Status".to_owned(),
    values: status_vals,
    deprecated_values: status_dep,
  }];
  if has_role {
    enums.push(EnumDef {
      name: "Role".to_owned(),
      values: vec!["ADMIN".to_owned(), "USER".to_owned(), "GUEST".to_owned()],
      deprecated_values: Vec::new(),
    });
  }

  let mut patch_fields = vec![
    inp_field(
      "note",
      TypeRef::named(NamedType::String),
      Some("\"def\""),
      None,
    ),
    inp_field("weight", TypeRef::named(NamedType::Int), None, None),
  ];
  if has_deprecated {
    patch_fields.push(inp_field(
      "oldNote",
      TypeRef::named(NamedType::String),
      None,
      Some("use note"),
    ));
  }
  let patch_input = InputObjectDef {
    name: "Patch".to_owned(),
    one_of: false,
    fields: patch_fields,
  };

  let filter_input = InputObjectDef {
    name: "Filter".to_owned(),
    one_of: false,
    fields: vec![
      inp_field(
        "req",
        TypeRef::non_null(TypeRef::named(NamedType::Int)),
        None,
        None,
      ),
      inp_field(
        "tag",
        TypeRef::named(NamedType::String),
        Some("\"any\""),
        None,
      ),
      inp_field(
        "status",
        TypeRef::named(NamedType::Enum("Status".to_owned())),
        Some("OPEN"),
        None,
      ),
      inp_field(
        "nums",
        TypeRef::list(TypeRef::non_null(TypeRef::named(NamedType::Int))),
        None,
        None,
      ),
      inp_field(
        "patch",
        TypeRef::named(NamedType::InputObject("Patch".to_owned())),
        has_nested_patch_default.then_some("{ note: \"fdef\" }"),
        None,
      ),
    ],
  };

  let mut input_objects = vec![patch_input, filter_input];
  if has_one_of {
    input_objects.push(InputObjectDef {
      name: "Choice".to_owned(),
      one_of: true,
      fields: vec![
        inp_field("byId", TypeRef::named(NamedType::Id), None, None),
        inp_field("byTag", TypeRef::named(NamedType::String), None, None),
        inp_field("byCode", TypeRef::named(NamedType::Int), None, None),
      ],
    });
  }

  let directives = vec![
    DirectiveDef {
      name: "tag".to_owned(),
      repeatable: false,
      args: vec![
        inp_field(
          "label",
          TypeRef::named(NamedType::String),
          Some("\"d\""),
          None,
        ),
        inp_field("flag", TypeRef::named(NamedType::Boolean), None, None),
      ],
      locations: vec![
        "FIELD".to_owned(),
        "FRAGMENT_SPREAD".to_owned(),
        "INLINE_FRAGMENT".to_owned(),
      ],
    },
    DirectiveDef {
      name: "mark".to_owned(),
      repeatable: true,
      args: vec![inp_field(
        "n",
        TypeRef::non_null(TypeRef::named(NamedType::Int)),
        None,
        None,
      )],
      locations: vec![
        "FIELD".to_owned(),
        "QUERY".to_owned(),
        "MUTATION".to_owned(),
        "SUBSCRIPTION".to_owned(),
        "FRAGMENT_DEFINITION".to_owned(),
        "VARIABLE_DEFINITION".to_owned(),
      ],
    },
  ];

  let mut meta_args = vec![inp_field(
    "k",
    TypeRef::named(NamedType::String),
    Some("\"x\""),
    None,
  )];
  if has_deprecated {
    meta_args.push(inp_field(
      "old",
      TypeRef::named(NamedType::Int),
      None,
      Some("use k"),
    ));
  }

  let node_fields = vec![
    field_def(
      "id",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::Id)),
      None,
    ),
    field_def("label", vec![], TypeRef::named(NamedType::String), None),
    field_def("meta", meta_args, TypeRef::named(NamedType::String), None),
  ];

  let tagged_fields = vec![field_def(
    "tag",
    vec![],
    TypeRef::named(NamedType::String),
    None,
  )];

  let mut interfaces = vec![
    InterfaceDef {
      name: "Node".to_owned(),
      implements: vec![],
      fields: node_fields.clone(),
    },
    InterfaceDef {
      name: "Tagged".to_owned(),
      implements: vec![],
      fields: tagged_fields.clone(),
    },
  ];

  if has_named_iface {
    let mut named_fields = node_fields.clone();
    named_fields.push(field_def(
      "title",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::String)),
      None,
    ));
    interfaces.push(InterfaceDef {
      name: "Named".to_owned(),
      implements: vec!["Node".to_owned()],
      fields: named_fields,
    });
  }

  let mut echo_args = vec![
    inp_field("i", TypeRef::named(NamedType::Int), Some("7"), None),
    inp_field(
      "reqDef",
      TypeRef::non_null(TypeRef::named(NamedType::Int)),
      Some("5"),
      None,
    ),
    inp_field("s", TypeRef::named(NamedType::String), None, None),
    inp_field("fl", TypeRef::named(NamedType::Float), None, None),
    inp_field("ok", TypeRef::named(NamedType::Boolean), Some("true"), None),
    inp_field(
      "st",
      TypeRef::named(NamedType::Enum("Status".to_owned())),
      Some("OPEN"),
      None,
    ),
    inp_field(
      "list",
      TypeRef::list(TypeRef::non_null(TypeRef::named(NamedType::Int))),
      None,
      None,
    ),
    inp_field(
      "nestedList",
      TypeRef::list(TypeRef::list(TypeRef::named(NamedType::Int))),
      None,
      None,
    ),
    inp_field(
      "filter",
      TypeRef::named(NamedType::InputObject("Filter".to_owned())),
      None,
      None,
    ),
  ];
  if has_one_of {
    echo_args.push(inp_field(
      "choice",
      TypeRef::named(NamedType::InputObject("Choice".to_owned())),
      None,
      None,
    ));
  }

  let mut alpha_fields = node_fields.clone();
  if has_named_iface {
    alpha_fields.push(field_def(
      "title",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::String)),
      None,
    ));
  }
  if has_deprecated {
    alpha_fields.push(field_def(
      "legacy",
      vec![],
      TypeRef::named(NamedType::String),
      Some("use label"),
    ));
  }
  alpha_fields.extend([
    field_def(
      "num",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::Int)),
      None,
    ),
    field_def("ratio", vec![], TypeRef::named(NamedType::Float), None),
    field_def(
      "status",
      vec![],
      TypeRef::named(NamedType::Enum("Status".to_owned())),
      None,
    ),
    field_def("conflict", vec![], TypeRef::named(NamedType::Int), None),
    field_def(
      "scores",
      vec![],
      TypeRef::list(TypeRef::non_null(TypeRef::named(NamedType::Int))),
      None,
    ),
    field_def(
      "optGrid",
      vec![],
      TypeRef::list(TypeRef::list(TypeRef::non_null(TypeRef::named(
        NamedType::Int,
      )))),
      None,
    ),
    field_def(
      "echo",
      echo_args.clone(),
      TypeRef::named(NamedType::String),
      None,
    ),
    field_def(
      "child",
      vec![],
      TypeRef::named(NamedType::Object("Beta".to_owned())),
      None,
    ),
    field_def(
      "peer",
      vec![],
      TypeRef::named(NamedType::Interface("Node".to_owned())),
      None,
    ),
  ]);

  let mut beta_fields = node_fields;
  beta_fields.extend(tagged_fields.clone());
  beta_fields.extend([
    field_def(
      "flag",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::Boolean)),
      None,
    ),
    field_def("score", vec![], TypeRef::named(NamedType::Float), None),
    field_def("conflict", vec![], TypeRef::named(NamedType::String), None),
    field_def(
      "items",
      vec![],
      TypeRef::list(TypeRef::named(NamedType::Object("Alpha".to_owned()))),
      None,
    ),
    field_def(
      "strictItems",
      vec![],
      TypeRef::non_null(TypeRef::list(TypeRef::non_null(TypeRef::named(
        NamedType::Object("Alpha".to_owned()),
      )))),
      None,
    ),
    field_def(
      "any",
      vec![],
      TypeRef::named(NamedType::Union("SearchResult".to_owned())),
      None,
    ),
  ]);

  let mut gamma_fields = tagged_fields;
  gamma_fields.extend([
    field_def(
      "id",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::Id)),
      None,
    ),
    field_def(
      "code",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::Int)),
      None,
    ),
    field_def("note", vec![], TypeRef::named(NamedType::String), None),
    field_def(
      "tags",
      vec![],
      TypeRef::list(TypeRef::non_null(TypeRef::named(NamedType::String))),
      None,
    ),
    field_def(
      "alpha",
      vec![],
      TypeRef::named(NamedType::Object("Alpha".to_owned())),
      None,
    ),
  ]);

  let objects = vec![
    ObjectDef {
      name: "Alpha".to_owned(),
      implements: if has_named_iface {
        vec!["Node".to_owned(), "Named".to_owned()]
      } else {
        vec!["Node".to_owned()]
      },
      fields: alpha_fields,
    },
    ObjectDef {
      name: "Beta".to_owned(),
      implements: vec!["Node".to_owned(), "Tagged".to_owned()],
      fields: beta_fields,
    },
    ObjectDef {
      name: "Gamma".to_owned(),
      implements: vec!["Tagged".to_owned()],
      fields: gamma_fields,
    },
  ];

  let unions = vec![UnionDef {
    name: "SearchResult".to_owned(),
    members: vec!["Alpha".to_owned(), "Beta".to_owned(), "Gamma".to_owned()],
  }];

  let mut query_fields = vec![
    field_def("ping", vec![], TypeRef::named(NamedType::String), None),
    field_def(
      "count",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::Int)),
      None,
    ),
    field_def("ratio", vec![], TypeRef::named(NamedType::Float), None),
    field_def(
      "active",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::Boolean)),
      None,
    ),
    field_def(
      "status",
      vec![],
      TypeRef::named(NamedType::Enum("Status".to_owned())),
      None,
    ),
    field_def("echo", echo_args, TypeRef::named(NamedType::String), None),
    field_def(
      "need",
      vec![
        inp_field(
          "req",
          TypeRef::non_null(TypeRef::named(NamedType::Int)),
          None,
          None,
        ),
        inp_field(
          "opt",
          TypeRef::named(NamedType::String),
          Some("\"def\""),
          None,
        ),
        inp_field(
          "filter",
          TypeRef::non_null(TypeRef::named(NamedType::InputObject("Filter".to_owned()))),
          None,
          None,
        ),
      ],
      TypeRef::named(NamedType::String),
      None,
    ),
    field_def(
      "alpha",
      vec![],
      TypeRef::named(NamedType::Object("Alpha".to_owned())),
      None,
    ),
    field_def(
      "alphaReq",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::Object("Alpha".to_owned()))),
      None,
    ),
    field_def(
      "beta",
      vec![],
      TypeRef::named(NamedType::Object("Beta".to_owned())),
      None,
    ),
    field_def(
      "node",
      vec![],
      TypeRef::named(NamedType::Interface("Node".to_owned())),
      None,
    ),
    field_def(
      "nodes",
      vec![],
      TypeRef::list(TypeRef::non_null(TypeRef::named(NamedType::Interface(
        "Node".to_owned(),
      )))),
      None,
    ),
    field_def(
      "tagged",
      vec![],
      TypeRef::named(NamedType::Interface("Tagged".to_owned())),
      None,
    ),
    field_def(
      "result",
      vec![],
      TypeRef::named(NamedType::Union("SearchResult".to_owned())),
      None,
    ),
    field_def(
      "results",
      vec![],
      TypeRef::list(TypeRef::named(NamedType::Union("SearchResult".to_owned()))),
      None,
    ),
    field_def(
      "matrix",
      vec![],
      TypeRef::list(TypeRef::list(TypeRef::non_null(TypeRef::named(
        NamedType::Int,
      )))),
      None,
    ),
    field_def(
      "strictGrid",
      vec![],
      TypeRef::non_null(TypeRef::list(TypeRef::non_null(TypeRef::list(
        TypeRef::non_null(TypeRef::named(NamedType::Int)),
      )))),
      None,
    ),
    field_def(
      "boom",
      vec![],
      TypeRef::non_null(TypeRef::named(NamedType::String)),
      None,
    ),
    field_def("softBoom", vec![], TypeRef::named(NamedType::String), None),
  ];
  if has_role {
    query_fields.push(field_def(
      "role",
      vec![],
      TypeRef::named(NamedType::Enum("Role".to_owned())),
      None,
    ));
  }

  let mutation_fields = has_mutation.then(|| {
    vec![
      field_def(
        "stepA",
        vec![inp_field(
          "n",
          TypeRef::named(NamedType::Int),
          Some("1"),
          None,
        )],
        TypeRef::named(NamedType::Int),
        None,
      ),
      field_def(
        "stepB",
        vec![inp_field(
          "tag",
          TypeRef::named(NamedType::String),
          Some("\"b\""),
          None,
        )],
        TypeRef::non_null(TypeRef::named(NamedType::String)),
        None,
      ),
      field_def(
        "stepC",
        vec![inp_field("x", TypeRef::named(NamedType::Int), None, None)],
        TypeRef::named(NamedType::Int),
        None,
      ),
      field_def(
        "touch",
        vec![],
        TypeRef::named(NamedType::Object("Alpha".to_owned())),
        None,
      ),
    ]
  });

  let subscription_fields = has_subscription.then(|| {
    vec![
      field_def(
        "events",
        vec![inp_field(
          "topic",
          TypeRef::named(NamedType::String),
          Some("\"all\""),
          None,
        )],
        TypeRef::named(NamedType::Object("Alpha".to_owned())),
        None,
      ),
      field_def(
        "ticks",
        vec![],
        TypeRef::non_null(TypeRef::named(NamedType::Int)),
        None,
      ),
    ]
  });

  SchemaSpec {
    enums,
    input_objects,
    interfaces,
    objects,
    unions,
    directives,
    query_fields,
    mutation_fields,
    subscription_fields,
  }
}
