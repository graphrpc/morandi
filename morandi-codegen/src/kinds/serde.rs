//! What serde's derives are told: the schema's names, an input's defaults, a generic item's bounds
//! and a union's tag.

use std::{
  collections::{BTreeMap, BTreeSet},
  fmt::Display,
  rc::Rc,
};

use morandi_compiler::graphqlx::{
  Collection, Cx, Def, DefKind, Diagnostic, MemberId, Model, Primitive, Root, RootOperation, TyId,
  TyKind, TypeExpr, is_text_integer, union_member_key,
};
use syn::{Attribute, ExprPath, Ident, ext::IdentExt, parse_quote};
use tokora::diagnostic::Location;
use vitrina_codegen::{FieldIdent, StructModel};

use crate::{
  CodegenOptions, DiagnosticKind, GenCx, SerdeOptions,
  cx::Reports,
  driver::Tables,
  kinds::ctor::Start,
  names::spelled,
  outline::{Whose, package_of},
  rust_type::{Leaf, Lower, RustType, Shape},
  types::{Reader, Seen, render::Render},
  values::holds_literal_at_param,
  walk::{Disposition, Kind},
};

/// The switch's options, when the output derives a trait of serde's.
pub(crate) fn switched(options: &CodegenOptions) -> Option<&SerdeOptions> {
  options
    .serde()
    .filter(|serde| serde.serialize() || serde.deserialize())
}

/// Reports each serde trait that `options.derives()` derives by hand while `SerdeOptions` has the
/// lowered form on and that trait's own switch off: the generated attributes would cover only the
/// other half, leaving the manual derive on the ordinary JSON form.
pub(crate) fn check_options(cx: &mut Cx<'_>, options: &CodegenOptions) {
  let Some(serde) = options.serde().filter(|serde| serde.lowered_form()) else {
    return;
  };
  let base: Vec<String> = serde
    .path()
    .segments
    .iter()
    .map(|segment| segment.ident.unraw().to_string())
    .collect();
  let derives = options.derives();
  let lists = [
    derives.structs(),
    derives.unit_enums(),
    derives.value_enums(),
  ];
  let at = crate::tree::package_source(cx.model(), cx.model().root_package());
  let kind = DiagnosticKind::ModelError;
  for (on, name, getter, setter) in [
    (
      serde.serialize(),
      "Serialize",
      "serialize",
      "with_serialize(true)",
    ),
    (
      serde.deserialize(),
      "Deserialize",
      "deserialize",
      "with_deserialize(true)",
    ),
  ] {
    if on {
      continue;
    }
    let manual = lists.iter().flatten().any(|derive| {
      crate::kinds::is_serde_derive(derive, name) || matches_custom_serde(derive, &base, name)
    });
    if manual {
      cx.report(
        Diagnostic::builder(kind.code(), at)
          .severity(kind.severity())
          .message(format!(
            "`Derives` adds `{name}` while `SerdeOptions::with_lowered_form(true)` is on and \
             `SerdeOptions::{getter}` is off"
          ))
          .help(format!(
            "turn it on with `SerdeOptions::{setter}`, or remove `{name}` from `Derives`"
          ))
          .build(),
      );
    }
  }
}

/// Whether `derive` has the same unraw segments as `base` followed by `name`.
fn matches_custom_serde(derive: &syn::Path, base: &[String], name: &str) -> bool {
  derive.segments.len() == base.len() + 1
    && derive
      .segments
      .iter()
      .take(base.len())
      .zip(base)
      .all(|(segment, expected)| segment.ident.unraw() == expected)
    && derive
      .segments
      .last()
      .is_some_and(|last| last.ident.unraw() == name)
}

/// serde's path, when it is not `::serde`: all that an item with no type parameter of its own is told.
pub(crate) fn crate_attr(cx: &GenCx<'_, '_>) -> Option<Attribute> {
  let path = tight(&switched(cx.options())?.path());
  (path != "::serde").then(|| parse_quote!(#[serde(crate = #path)]))
}

/// The attributes of `whose` item: [`crate_attr`], and, on a generic item, its bounds.
pub(crate) fn item_attrs(cx: &GenCx<'_, '_>, whose: Whose) -> Vec<Attribute> {
  let bounds = match whose {
    Whose::Def(def) => {
      let def = cx.model().def(def);
      switched(cx.options()).and_then(|serde| bounds(cx, def, serde, &tight(&serde.path())))
    }
    // The type that declares the field may have type parameters, and this struct has none.
    Whose::Arguments(_) => None,
  };
  crate_attr(cx).into_iter().chain(bounds).collect()
}

/// The bounds of the impls of the generic item of `def`, written for each parameter; `None` for an
/// item with none. A written bound replaces all that serde would infer, which would ask a field's
/// whole type and so, of a type that holds itself through a list, ask itself.
fn bounds(cx: &GenCx<'_, '_>, def: Def<'_>, serde: &SerdeOptions, path: &str) -> Option<Attribute> {
  let generics = cx.tables().generics();
  let (mut serialize, mut deserialize) = (Vec::new(), Vec::new());
  for param in def.type_params() {
    #[cfg(test)]
    crate::steps::tick();
    let name = cx.tables().names().type_param(def.id(), param.index())?;
    let mut keys = String::new();
    if generics.is_hash_keyed(def.id(), param.index()) {
      keys.push_str(" + ::core::cmp::Eq + ::core::hash::Hash");
    }
    if generics.is_ord_keyed(def.id(), param.index()) {
      keys.push_str(" + ::core::cmp::Ord");
    }
    let mut of = vec![name.to_string()];
    if generics.is_bounded(def.id(), param.index()) {
      of.push(format!("{name}::NonNull"));
    }
    let serialize_keys = if serde.lowered_form() {
      keys.as_str()
    } else {
      ""
    };
    for of in of {
      serialize.push(format!("{of}: {path}::Serialize{serialize_keys}"));
      deserialize.push(format!("{of}: {path}::Deserialize<'de>{keys}"));
    }
  }
  if serialize.is_empty() {
    return None;
  }
  let (serialize, deserialize) = (serialize.join(", "), deserialize.join(", "));
  Some(match (serde.serialize(), serde.deserialize()) {
    (true, true) => {
      parse_quote!(#[serde(bound(serialize = #serialize, deserialize = #deserialize))])
    }
    (true, false) => parse_quote!(#[serde(bound(serialize = #serialize))]),
    _ => parse_quote!(#[serde(bound(deserialize = #deserialize))]),
  })
}

/// The attribute that renames a field or a variant Rust calls `rust` to the schema's `schema`,
/// when serde would write another name.
pub(crate) fn rename(schema: &str, rust: &Ident) -> Option<Attribute> {
  (rust.unraw() != schema).then(|| parse_quote!(#[serde(rename = #schema)]))
}

/// How serde tells the members of a union apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
  /// By the `__typename` in the map of the object it holds, as a result has it.
  Tagged,
  /// By the one key of a map, whose value is the member's, as the OneOf input object that the union
  /// stands for has it.
  Keyed,
}

/// The help of a union that serde's derives cannot write.
const UNION_HELP: &str = "write the union's enum, and how serde tags it, in the `union` hook";

/// The form of the union `def` under the switch, by its members alone, or `None` with the switch off and
/// after a report.
pub(crate) fn union_form(cx: &mut GenCx<'_, '_>, def: Def<'_>) -> Option<Form> {
  switched(cx.options())?;
  let model = cx.model();
  let (mut inputs, mut lone, mut nested) = (false, true, false);
  for &member in def.union_members() {
    #[cfg(test)]
    crate::steps::tick();
    let written = model.type_expr(member);
    // By its type: a member may be written through an alias.
    match model.ty(written.ty()).kind() {
      TyKind::Named(named) => match model.def(named.def()).kind() {
        DefKind::Scalar | DefKind::Enum => {}
        DefKind::InputObject => {
          inputs = true;
          lone = false;
        }
        DefKind::Union => {
          nested = true;
          refuse(
            cx,
            written.location(),
            format!(
              "`{}` is a union in the union `{}`: GraphQL's form is flat, and names the member \
               that a value is of and no union between",
              spelled(model, member),
              def.name()
            ),
            "write the members of that union in this one, or write the enum in the `union` hook",
          );
        }
        _ => lone = false,
      },
      TyKind::List(_) => {}
      _ => lone = false,
    }
  }
  if nested {
    return None;
  }
  if lone {
    refuse(
      cx,
      def.location(),
      format!(
        "a union with no object and no input object has one form in an input and another in a \
         result, and nothing in `{}` says which this is",
        def.name()
      ),
      UNION_HELP,
    );
    return None;
  }
  if !inputs {
    check_members(cx, def);
    return Some(Form::Tagged);
  }
  let mut keys = BTreeSet::new();
  for &member in def.union_members() {
    let written = model.type_expr(member);
    match union_member_key(model, member) {
      Some(key) => distinct(
        cx,
        &mut keys,
        key,
        written.location(),
        &format!("two members of the union `{}`", def.name()),
        UNION_HELP,
      ),
      None => refuse(
        cx,
        written.location(),
        format!(
          "`{}` has no key of its own beside an input object",
          spelled(model, member)
        ),
        UNION_HELP,
      ),
    }
  }
  Some(Form::Keyed)
}

/// The attribute that tags a union, or an interface's value enum, by the name of the object it
/// holds.
pub(crate) fn tag() -> Attribute {
  parse_quote!(#[serde(tag = "__typename")])
}

/// The attribute that leaves a generic struct's marker field out.
pub(crate) fn skip() -> Attribute {
  parse_quote!(#[serde(skip)])
}

/// The schema name of the object that `member` of a union holds, when a tag of `__typename` can
/// name it: an object with no type parameter, held as its own struct.
pub(crate) fn tagged_object<'a>(cx: &GenCx<'_, 'a>, member: TypeExpr<'a>) -> Option<&'a str> {
  let TyKind::Named(named) = cx.model().ty(member.ty()).kind() else {
    return None;
  };
  let id = named.def();
  let def = cx.model().def(id);
  let object = matches!(
    cx.tables().disposition(id),
    Disposition::Emit(Kind::Object) | Disposition::Extern(Kind::Object)
  );
  if !object || def.type_params().next().is_some() {
    return None;
  }
  let mut lower: &Lower = cx.union_type(member.id())?.lower();
  while let Lower::Box(inner) = lower {
    lower = inner;
  }
  // A route holds another Rust type, which is not known to make a map for the tag to stand in.
  matches!(
    lower,
    Lower::Leaf(Leaf::Generated { .. } | Leaf::ExternGeneric { .. })
  )
  .then(|| def.name())
}

/// Reports each member of the union `def` that a tag of `__typename` cannot tell from another, or
/// cannot be written beside: serde writes the tag into the map that the variant's payload makes.
fn check_members(cx: &mut GenCx<'_, '_>, def: Def<'_>) {
  let model = cx.model();
  let mut tags = BTreeSet::new();
  for &member in def.union_members() {
    #[cfg(test)]
    crate::steps::tick();
    let written = model.type_expr(member);
    match tagged_object(cx, written) {
      Some(name) => distinct(
        cx,
        &mut tags,
        name,
        written.location(),
        &format!("two members of the union `{}`", def.name()),
        UNION_HELP,
      ),
      None => refuse(
        cx,
        written.location(),
        String::from(
          "a union tagged by `__typename` holds object types with no type parameter alone",
        ),
        UNION_HELP,
      ),
    }
  }
}

/// Reports each object after the first of its schema name among those that one value enum of the
/// interface `def` holds, at that object, or at the interface where the object is another tree's.
pub(crate) fn check_implementors(cx: &mut GenCx<'_, '_>, def: Def<'_>) {
  let (model, tables) = (cx.model(), cx.tables());
  let mut tags = BTreeSet::new();
  let enums = tables.interfaces().enums(def.id());
  let held = enums.flat_map(|(at, instance)| {
    let objects = instance.implementors.iter();
    objects.map(move |&(object, _)| (at, object))
  });
  let mut current = 0;
  for (at, object) in held {
    #[cfg(test)]
    crate::steps::tick();
    if at != current {
      tags.clear();
      current = at;
    }
    let held = model.def(object);
    let at = match tables.disposition(object) {
      Disposition::Emit(_) => held.location(),
      _ => def.location(),
    };
    distinct(
      cx,
      &mut tags,
      held.name(),
      at,
      &format!("two implementors of the interface `{}`", def.name()),
      "write the interface's value enum in the `interface` hook, or write none with \
       `InterfaceOptions::with_value_enum(false)`",
    );
  }
}

/// The one rule of a tag, for both enums that have one: each variant's is its object's schema name,
/// and serde reads two of one tag as the first of them. Adds `name` to `tags`, and reports at `at`
/// that `two` are tagged by it when it is there already.
fn distinct<N: Ord + Clone + Display>(
  cx: &mut GenCx<'_, '_>,
  tags: &mut BTreeSet<N>,
  name: N,
  at: Location,
  two: &str,
  help: &'static str,
) {
  if !tags.insert(name.clone()) {
    refuse(cx, at, format!("{two} are tagged `{name}`"), help);
  }
}

/// Reports `message` at `at`: a shape that serde's derives cannot tag.
fn refuse(cx: &mut GenCx<'_, '_>, at: Location, message: String, help: &'static str) {
  let kind = DiagnosticKind::Unsupported;
  cx.report(
    Diagnostic::builder(kind.code(), at)
      .severity(kind.severity())
      .message(message)
      .help(help)
      .build(),
  );
}

/// Adds to `model`, `whose` struct, whose first fields are those of `members`, in order, each field's name
/// in the schema and, to one that holds what a client writes, what a missing one reads as.
///
/// An object's field gets no default: an absent field of a result means null or not selected.
pub(crate) fn fields(
  cx: &mut GenCx<'_, '_>,
  whose: Whose,
  model: &mut StructModel,
  members: &[MemberId],
) {
  let Some(serde) = switched(cx.options()).cloned() else {
    return;
  };
  let input = serde.deserialize() && whose.is_input(cx.model());
  for (index, &id) in members.iter().enumerate() {
    #[cfg(test)]
    crate::steps::tick();
    let member = cx.model().member(id);
    let mut attrs = Vec::new();
    if let Some(FieldIdent::Named(name)) = model.fields().get(index).map(|field| field.ident()) {
      attrs.extend(rename(member.name(), name));
    }
    let missing = if input {
      missing(cx, whose, model, index, id)
    } else {
      None
    };
    let ty = cx.field_type(id).cloned();
    let form = ty
      .as_ref()
      .and_then(|ty| lowered_form(cx, ty, member.location()));
    match missing {
      Some(Missing::Reads(function)) => {
        attrs.push(parse_quote!(#[serde(default = #function)]));
      }
      // The function of a form does that too, and serde takes one for a field.
      Some(Missing::IsAnError) if form.is_none() => {
        let with = format!("{}::Deserialize::deserialize", tight(&serde.path()));
        attrs.push(parse_quote!(#[serde(deserialize_with = #with)]));
      }
      Some(Missing::IsAnError) => {}
      // serde reads a missing `Option` as none only where it reads the field itself.
      None => {
        let option = ty.is_some_and(|ty| matches!(ty.shape(), Shape::Option { .. }));
        if form.is_some() && serde.deserialize() && option {
          attrs.push(parse_quote!(#[serde(default)]));
        }
      }
    }
    attrs.extend(form);
    if let Some(field) = model.fields_mut().get_mut(index) {
      for attr in attrs {
        field.push_attr(attr);
      }
    }
  }
}

/// The attribute that gives a field or a variant whose type is `ty`, defined at `at`, its form in the
/// JSON of the lowered schema: `None` where serde writes that form itself, with the switch off, and
/// after a report.
pub(crate) fn lowered_form(
  cx: &mut GenCx<'_, '_>,
  ty: &RustType,
  at: Location,
) -> Option<Attribute> {
  let serde = switched(cx.options()).filter(|serde| serde.lowered_form())?;
  let (serialize, deserialize) = (serde.serialize(), serde.deserialize());
  let wire = format!("{}::wire", tight(&cx.options().client()));
  let form = match spelled_form(&cx.render(), &wire, ty.lower()) {
    Ok(form) => format!("{wire}::As::<{}>", form?),
    Err(Hidden) => {
      refuse_hidden(cx, at);
      return None;
    }
  };
  Some(match (serialize, deserialize) {
    (true, true) => parse_quote!(#[serde(with = #form)]),
    (true, false) => {
      let with = format!("{form}::serialize");
      parse_quote!(#[serde(serialize_with = #with)])
    }
    _ => {
      let with = format!("{form}::deserialize");
      parse_quote!(#[serde(deserialize_with = #with)])
    }
  })
}

/// Reports a generic instantiation whose type argument has a lowered JSON form that the generic
/// item's own derives cannot see.
fn refuse_hidden(cx: &mut GenCx<'_, '_>, at: Location) {
  refuse(
    cx,
    at,
    String::from(
      "a type argument has another form in the lowered schema than serde writes, and the generic \
       type that takes it cannot know",
    ),
    "write a type of its own for this argument, or leave the lowered form off with \
     `SerdeOptions::with_lowered_form(false)`",
  );
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum TyForm {
  Plain,
  Form,
  Hides,
}

/// Checks operation roots, alias bodies, and type-parameter defaults for lowered-form arguments
/// hidden inside a generic type.
pub(crate) fn check_instantiations(
  cx: &mut Cx<'_>,
  tables: &Tables,
  options: &CodegenOptions,
  reports: &Reports,
) {
  if switched(options).is_none_or(|serde| !serde.lowered_form()) {
    return;
  }
  let routes = tables.routes().seen_by(Reader::Run);
  let mut memo = BTreeMap::new();
  let mut refused = Vec::new();
  let model = cx.model();
  let mut check = |expr_id, params: &[TyForm], any_form: bool| -> TyForm {
    let expr = model.type_expr(expr_id);
    let form = schema_form(model, routes, &mut memo, params, expr.ty());
    if form == TyForm::Hides || (any_form && form == TyForm::Form) {
      refused.push(expr.location());
    }
    form
  };
  for operation in [
    RootOperation::Query,
    RootOperation::Mutation,
    RootOperation::Subscription,
  ] {
    let Some(Root::Written(expr_id)) = model.schema().root(operation) else {
      continue;
    };
    check(expr_id, &[], false);
  }
  for id in model.defs() {
    let def = model.def(id);
    if tables.outline().is_elsewhere(package_of(model, def)) {
      continue;
    }
    let disposition = tables.disposition(id);
    if !matches!(
      disposition,
      Disposition::Emit(Kind::Object | Kind::InputObject { .. } | Kind::Union | Kind::Alias)
    ) {
      continue;
    }
    if disposition == Disposition::Emit(Kind::Alias) {
      // An alias is expanded at every use, so a parameter default with a form hides nothing on
      // its own; refuse the default only if it hides a form itself, and judge the body with each
      // parameter read as the form of its default.
      let mut defaults = Vec::new();
      for param in def.type_params() {
        let form = match param.default() {
          Some(expr_id) => match check(expr_id, &defaults, false) {
            TyForm::Hides => TyForm::Plain,
            form => form,
          },
          None => TyForm::Plain,
        };
        defaults.push(form);
      }
      if let Some(expr_id) = def.aliased() {
        check(expr_id, &defaults, false);
      }
      continue;
    }
    for param in def.type_params() {
      let Some(expr_id) = param.default() else {
        continue;
      };
      check(expr_id, &[], true);
    }
  }
  let mut gen_cx = GenCx::new(cx, tables, options, None, reports);
  for at in refused {
    refuse_hidden(&mut gen_cx, at);
  }
}

/// Classifies `id` in the schema graph, memoizing each [`TyId`] once so shared generic defaults
/// are not re-expanded. Type parameters resolve to their entry in `params`, which is empty
/// outside alias checks where each parameter is read as the form of its default.
fn schema_form(
  model: &Model,
  routes: Seen<'_>,
  memo: &mut BTreeMap<TyId, TyForm>,
  params: &[TyForm],
  id: TyId,
) -> TyForm {
  use TyForm::{Form, Hides, Plain};
  if let Some(&form) = memo.get(&id) {
    return form;
  }
  #[cfg(test)]
  crate::steps::tick();
  let form = match model.ty(id).kind() {
    TyKind::Param(param) => params.get(param.index() as usize).copied().unwrap_or(Plain),
    TyKind::List(elem) => schema_form(model, routes, memo, params, elem),
    TyKind::Named(named) => {
      let (def_id, args) = (named.def(), named.args());
      let (def, routed) = (model.def(def_id), routes.is_routed(def_id));
      if routed && !routes.is_generic_routed(def_id) {
        Plain
      } else {
        let mut inner = Plain;
        for &arg in args {
          inner = inner.max(schema_form(model, routes, memo, params, arg));
        }
        let text_int = |d| matches!(model.def(d).intrinsic(), Some(Primitive::Int(i)) if is_text_integer(i.is_signed(), i.width()));
        let builtins = model.builtins();
        if routed || routes.is_builtin_collection(def_id) {
          match def.collection() {
            Some(Collection::Map) => inner.max(Form),
            Some(Collection::Set) => inner,
            None if routed && def.kind() != DefKind::Scalar && inner != Plain => Hides,
            _ => Plain,
          }
        } else if text_int(def_id)
          || def_id == builtins.bytes()
          || (def_id == builtins.non_zero()
            && matches!(args.first().map(|&a| model.ty(a).kind()), Some(TyKind::Named(i)) if text_int(i.def())))
        {
          Form
        } else if inner == Plain {
          Plain
        } else {
          match def.kind() {
            DefKind::Object | DefKind::InputObject | DefKind::Enum | DefKind::Union => Hides,
            DefKind::Interface if !def.is_marker() && inner == Hides => Hides,
            _ => Plain,
          }
        }
      }
    }
    _ => Plain,
  };
  memo.insert(id, form);
  form
}

/// A form in an argument of a generic item, whose own impls cannot see it.
struct Hidden;

/// How the client crate's module `wire` spells the form of `lower`: in the shape of the type, with
/// `Text` for an integer that a double does not hold, `Base64` for a byte string, `Entries` for a
/// map, `Members` for a set whose elements carry a form, and `Same` for what serde writes itself;
/// `None` where all of it is that.
fn spelled_form(render: &Render<'_>, wire: &str, lower: &Lower) -> Result<Option<String>, Hidden> {
  #[cfg(test)]
  crate::steps::tick();
  let part = |lower: &Lower| spelled_form(render, wire, lower);
  let same = || format!("{wire}::Same");
  let entries = |key: &Lower, value: &Lower| -> Result<Option<String>, Hidden> {
    let (key, value) = (part(key)?, part(value)?);
    let (key, value) = (key.unwrap_or_else(same), value.unwrap_or_else(same));
    Ok(Some(format!("{wire}::Entries<{key},{value}>")))
  };
  let members = |member: &Lower| -> Result<Option<String>, Hidden> {
    Ok(part(member)?.map(|form| format!("{wire}::Members<{form}>")))
  };
  // Nothing, where none of `args` has a form of its own.
  let hidden = |args: &[Rc<Lower>]| -> Result<Option<String>, Hidden> {
    for arg in args {
      if part(arg)?.is_some() {
        return Err(Hidden);
      }
    }
    Ok(None)
  };
  match lower {
    // The wrapper's own path: `Option`, `Vec`, `Box` or vitrina's `Presence`.
    Lower::Option(inner) | Lower::Presence(inner) | Lower::Box(inner) | Lower::Vec(inner) => {
      let form = part(inner)?;
      Ok(form.and_then(|form| Some(format!("{}<{form}>", tight(&render.applied(lower)?.0)))))
    }
    Lower::Leaf(leaf) => match leaf {
      Leaf::Int { signed, width } | Leaf::NonZero { signed, width } => {
        Ok(is_text_integer(*signed, *width).then(|| format!("{wire}::Text")))
      }
      Leaf::Bytes => Ok(Some(format!("{wire}::Base64"))),
      Leaf::Map { key, value, .. } => entries(key, value),
      Leaf::Set { member, .. } => members(member),
      Leaf::ExternGeneric {
        def,
        collection,
        args,
        ..
      } => match (collection, &args[..]) {
        (Some(Collection::Map), [key, value]) => entries(key, value),
        (Some(Collection::Set), [member]) => members(member),
        (None, _) if render.model.def(*def).kind() == DefKind::Scalar => Ok(None),
        _ => hidden(args),
      },
      Leaf::Generated { args, .. } => hidden(args),
      // The value enum is of one instantiation, and its objects have no type parameter.
      Leaf::Interface { .. }
      | Leaf::Bool
      | Leaf::Char
      | Leaf::Float(_)
      | Leaf::String
      | Leaf::Id
      | Leaf::Param { .. }
      | Leaf::Routed(_) => Ok(None),
    },
  }
}

/// What serde does with a field of an input that is missing, where its type does not say it.
enum Missing {
  /// It reads what this function answers.
  Reads(String),
  /// It is an error, though the field is an `Option`.
  IsAnError,
}

/// What the input field or the argument `id`, at `index` of `model`, reads when it is missing: the default of the
/// schema or of `@rust`, by the function the struct has for it; an error, for a field whose default
/// no Rust expression can give; and `None` for what serde says by itself.
fn missing(
  cx: &mut GenCx<'_, '_>,
  whose: Whose,
  model: &StructModel,
  index: usize,
  id: MemberId,
) -> Option<Missing> {
  let member = cx.model().member(id);
  let schema_default = member.default();
  let ctors = cx.tables().ctors();
  match ctors.start(id)? {
    Start::Param if cx.tables().members().is_bare_param(id) => {
      schema_default.map(|_| Missing::IsAnError)
    }
    Start::Rust
      if schema_default.is_some_and(|value| holds_literal_at_param(cx.model(), value)) =>
    {
      Some(Missing::IsAnError)
    }
    start @ (Start::Rust | Start::Schema(_)) => {
      // A default that was refused writes no file, and was reported.
      if matches!(start, Start::Schema(_)) && !matches!(ctors.default(id), Some(Ok(_))) {
        return None;
      }
      let function = host(cx, whose)
        .and_then(|host| model.default_sources_for(index, &host))
        .and_then(|sources| sources.function().map(tight));
      let Some(function) = function else {
        let kind = DiagnosticKind::ModelError;
        cx.report(
          Diagnostic::builder(kind.code(), member.location())
            .severity(kind.severity())
            .message(format!(
              "the field `{}` of `{}` has a default and no function that gives it, so serde \
               would read a missing value as no value",
              member.name(),
              whose.shown(cx.model())
            ))
            .help("leave the field's default to the base: a hook may not take its function away")
            .build(),
        );
        return None;
      };
      Some(Missing::Reads(function))
    }
    _ => None,
  }
}

/// The path of `whose` item, with its parameters, as the derives beside it name it: serde's
/// own `Self` is its visitor.
fn host(cx: &GenCx<'_, '_>, whose: Whose) -> Option<ExprPath> {
  let def = match whose {
    Whose::Def(def) => cx.model().def(def),
    Whose::Arguments(field) => return syn::parse_str(&tight(&cx.arguments_path(field)?)).ok(),
  };
  let mut text = tight(&cx.path_to(def.id())?);
  let params: Vec<String> = def
    .type_params()
    .filter_map(|param| {
      let name = cx.tables().names().type_param(def.id(), param.index())?;
      Some(name.to_string())
    })
    .collect();
  if !params.is_empty() {
    text.push_str("::<");
    text.push_str(&params.join(","));
    text.push('>');
  }
  syn::parse_str(&text).ok()
}

/// `tokens`' text with no space, which a path or a list of paths has no need of.
fn tight(tokens: &impl quote::ToTokens) -> String {
  tokens.to_token_stream().to_string().replace(' ', "")
}

#[cfg(test)]
mod tests;
