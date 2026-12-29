//! What a run writes for the resolvers of a schema: the traits, and what the table reads.

use std::collections::{BTreeMap, BTreeSet};

use quote::{ToTokens, format_ident, quote};
use morandi_compiler::graphqlx::{Def, DefId, DefKind, Member, MemberId, TyKind, TypeExprId};
use syn::{
  GenericArgument, Ident, Path, PathArguments, Type, ext::IdentExt, visit::Visit,
  visit_mut::VisitMut,
};
use tokora::diagnostic::Location;
use vitrina_codegen::FieldIdent;

use super::{Calls, Resolvers, Way, report};
use crate::{
  DefItem, DiagnosticKind, Item, Items, PluginCx, RustType, Shape, VariantOf, docs, facts,
  proc_macro2::TokenStream,
  rust_type::{FloatWidth, Leaf, Lower, MapKind, SetKind},
  types::route::Target as RouteTarget,
};

/// How many fields the word about a missing trait names.
const NAMED: usize = 8;

/// The items of the file that `tokens` are, for the definition at `at`.
fn parsed(at: Location, tokens: TokenStream, out: &mut Items) {
  let file: syn::File = syn::parse_quote!(#tokens);
  for item in file.items {
    out.push(Item::syn(at, item));
  }
}

/// What stands beside the item of `def`.
pub(super) fn items(all: &Resolvers, cx: &mut PluginCx<'_, '_>, def: Def<'_>) -> Items {
  let mut out = Items::new();
  let Some(name) = cx.rust_name(def.id()).cloned() else {
    return out;
  };
  let served = def.name();
  let tokens = match def.kind() {
    DefKind::Enum => cx.item(def.id()).map(|item| {
      let values = pairs(item.variants().map(|variant| {
        let member = variant.member().map(|member| member.name().to_owned());
        (variant.model().ident().clone(), member)
      }));
      unnamed(quote!(::morandi_resolver::enumeration!(self::#name = #served { #values });))
    }),
    DefKind::InputObject => cx
      .item(def.id())
      .map(|item| input(cx, item, &name, served, &cx.options().vitrina())),
    DefKind::Interface => cx.value_enum(def.id()).map(|item| {
      let value = item.ident();
      let members = variants(cx, item, def.location());
      let context = context(&name);
      let union = unnamed(quote!(::morandi_resolver::union!(self::#value = #served { #members });));
      quote!(#union #context)
    }),
    DefKind::Union => cx.item(def.id()).map(|item| {
      let members = variants(cx, item, def.location());
      let context = context(&name);
      let union = unnamed(quote!(::morandi_resolver::union!(self::#name = #served { #members });));
      quote!(#union #context)
    }),
    _ => object(all, cx, def, &name),
  };
  if let Some(tokens) = tokens {
    parsed(def.location(), tokens, &mut out);
  }
  out
}

/// Calls of macros, which write impls. A plugin says which names it adds, and nobody can read them off a
/// macro: these stand where they can add none.
fn unnamed(calls: TokenStream) -> TokenStream {
  quote!(const _: () = { #calls };)
}

/// `ProductCx`, what a call that answers a `Product` lends its resolver. The names of what is wanted
/// below it come into this one place.
fn context(name: &Ident) -> TokenStream {
  let alias = format_ident!("{name}Cx");
  let doc = format!(" What a call lends a resolver that answers a `{name}`.");
  quote! {
    #[doc = #doc]
    pub type #alias<'__morandi_c, __MorandiR> = ::morandi_resolver::Cx<'__morandi_c, __MorandiR>;
  }
}

/// `eur = "EUR", …`, of those that the schema has.
fn pairs(all: impl Iterator<Item = (Ident, Option<String>)>) -> TokenStream {
  let all = all.filter_map(|(ident, name)| name.map(|name| quote!(#ident = #name)));
  quote!(#(#all),*)
}

/// `Product(super::schema::Product) = "Product", …`
fn variants(cx: &mut PluginCx<'_, '_>, item: DefItem<'_, '_>, at: Location) -> TokenStream {
  let model = cx.model();
  let mut out = Vec::new();
  for variant in item.variants() {
    let object = match variant.of() {
      Some(VariantOf::Implementor(object)) => Some(object),
      Some(VariantOf::Member(member)) => named(cx, member).filter(|&def| {
        // One of another kind is an object around it in the served schema.
        model.def(def).kind() == DefKind::Object
      }),
      None => None,
    };
    let (ident, held) = (variant.model().ident(), variant.model().payload());
    let (Some(object), Some(held)) = (object, held) else {
      cx.report(report(
        DiagnosticKind::Unsupported,
        at,
        &format!(
          "`{ident}` of `{}` holds no object, and no resolver answers one yet",
          item.ident()
        ),
        "a union of GraphQL has objects alone",
      ));
      continue;
    };
    let object = model.def(object).name();
    out.push(quote!(#ident(#held) = #object));
  }
  quote!(#(#out),*)
}

/// The definition that the type written at `at` names.
fn named(cx: &PluginCx<'_, '_>, at: TypeExprId) -> Option<DefId> {
  let model = cx.model();
  match model.ty(model.type_expr(at).ty()).kind() {
    TyKind::Named(named) => Some(named.def()),
    _ => None,
  }
}

// ---- what is read

/// What reads one member of a struct, or of the enum of a `@oneOf`.
struct Read {
  ident: Ident,
  served: String,
  /// The type that its value is read into, without the `Presence` around it.
  ty: Type,
  is_presence: bool,
}

/// The members of `item` that the schema has.
fn reads(item: DefItem<'_, '_>) -> Vec<Read> {
  let fields = item.fields().filter_map(|field| {
    let (FieldIdent::Named(ident), member) = (field.model().ident(), field.member()?) else {
      return None;
    };
    let presence = match field.rust_type()?.shape() {
      Shape::Presence { inner } => Some(inner.clone()),
      _ => None,
    };
    Some(Read {
      ident: ident.clone(),
      served: member.name().to_owned(),
      is_presence: presence.is_some(),
      ty: presence.unwrap_or_else(|| field.model().ty().clone()),
    })
  });
  let variants = item.variants().filter_map(|variant| {
    Some(Read {
      ident: variant.model().ident().clone(),
      served: variant.member()?.name().to_owned(),
      ty: variant.model().payload()?.clone(),
      is_presence: false,
    })
  });
  fields.chain(variants).collect()
}

/// Whether the resolver table can answer or read `rt` today, and reports
/// `morandi::codegen::unsupported` at `member` naming the unsupported type when it cannot.
///
/// Written as an allow-list of what the table implements (`bool`, `i32`, `f64`, `String`,
/// `Utf8Bytes`, the schema's own types, `@extern` scalars, and `Option`/`Vec`/`Box`/`Presence`
/// around them), so any leaf added later is refused until the table learns it too.
fn check_table_type(cx: &mut PluginCx<'_, '_>, member: Member<'_>, rt: &RustType, is_input: bool) {
  if let Some(unsupported) = first_unsupported(cx, rt.lower()) {
    let message = if is_input {
      format!("no argument is read as `{unsupported}` yet")
    } else {
      format!("no resolver answers `{unsupported}` yet")
    };
    cx.report(report(
      DiagnosticKind::Unsupported,
      member.location(),
      &message,
      "use a built-in GraphQL scalar, a schema type, or an `@extern` scalar",
    ));
  }
}

/// The first unsupported leaf or collection in `lower`, named as the schema spells it; `None` when
/// every leaf is supported by the resolver table.
fn first_unsupported(cx: &PluginCx<'_, '_>, lower: &Lower) -> Option<String> {
  match lower {
    Lower::Option(inner) | Lower::Presence(inner) | Lower::Box(inner) | Lower::Vec(inner) => {
      first_unsupported(cx, inner)
    }
    Lower::Leaf(leaf) => match leaf {
      Leaf::Bool
      | Leaf::Float(FloatWidth::F64)
      | Leaf::Int {
        signed: true,
        width: 32,
      }
      | Leaf::String
      | Leaf::Id => None,
      Leaf::Generated { args, .. } | Leaf::Interface { args, .. } => {
        args.iter().find_map(|arg| first_unsupported(cx, arg))
      }
      // A routed type is inspected recursively through transparent containers (`Option`, `Vec`,
      // `Box`) so unsupported standard collections, primitives, `NonZero`, `packvec::Bytes`,
      // `Presence`, and non-path compound types are refused, while unknown external paths pass.
      Leaf::Routed(route) => match route.target() {
        RouteTarget::Type(ty) => first_unsupported_routed_type(cx, ty, &cx.options().vitrina()),
        RouteTarget::Path(_) | RouteTarget::Beside { .. } => None,
      },
      Leaf::Int { signed, width } => Some(format!("{}{width}", if *signed { "i" } else { "u" })),
      Leaf::NonZero { signed, width } => {
        Some(format!("NonZero{}{width}", if *signed { "I" } else { "U" }))
      }
      Leaf::Float(FloatWidth::F32) => Some(String::from("f32")),
      Leaf::Char => Some(String::from("char")),
      Leaf::Bytes => Some(String::from("bytes")),
      Leaf::Set { kind, .. } => Some(String::from(match kind {
        SetKind::BTree => "BTreeSet",
        SetKind::Hash => "HashSet",
      })),
      Leaf::Map { kind, .. } => Some(String::from(match kind {
        MapKind::BTree => "BTreeMap",
        MapKind::Hash => "HashMap",
      })),
      Leaf::Param { def, index, .. } => cx
        .model()
        .def(*def)
        .type_params()
        .nth(*index as usize)
        .map(|param| param.name().to_owned())
        .or_else(|| Some(String::from("type parameter"))),
      Leaf::ExternGeneric { def, .. } => Some(cx.model().def(*def).name().to_owned()),
    },
  }
}

/// Recursively checks a routed Rust type (`@repr` or `@extern`) against what the resolver table
/// implements: known transparent wrappers (`Option`, `Vec`, `Box`) are traversed, unsupported
/// standard types and non-path compound types are refused, and unknown external paths pass.
fn first_unsupported_routed_type(
  cx: &PluginCx<'_, '_>,
  ty: &Type,
  vitrina: &Path,
) -> Option<String> {
  match facts::unwrap_parens(ty) {
    Type::Path(tp) => {
      if tp.qself.is_some() {
        return None;
      }
      let last = tp.path.segments.last()?;
      let has_intermediate_args = tp
        .path
        .segments
        .iter()
        .take(tp.path.segments.len().saturating_sub(1))
        .any(|seg| !seg.arguments.is_none());
      if has_intermediate_args {
        return None;
      }
      let names = facts::unraw_segments(&tp.path);
      let refs: Vec<&str> = names.iter().map(String::as_str).collect();
      if last.arguments.is_none()
        && let Some(prim) = facts::canonical_primitive(&refs)
      {
        return match prim {
          "bool" | "i32" | "f64" => None,
          other => Some(String::from(other)),
        };
      }
      if let Some(stem) = facts::canonical_stem(&refs) {
        return match stem {
          ["alloc", "string", "String"] => {
            if last.arguments.is_none() {
              None
            } else {
              Some(String::from("String"))
            }
          }
          ["core", "option", "Option"] | ["alloc", "vec", "Vec"] | ["alloc", "boxed", "Box"] => {
            let Some(inner) = single_type_arg(&last.arguments) else {
              return Some(String::from(*stem.last().unwrap_or(&"type")));
            };
            first_unsupported_routed_type(cx, inner, vitrina)
          }
          ["alloc", "collections", "BTreeSet"] => Some(String::from("BTreeSet")),
          ["std", "collections", "HashSet"] => Some(String::from("HashSet")),
          ["alloc", "collections", "BTreeMap"] => Some(String::from("BTreeMap")),
          ["std", "collections", "HashMap"] => Some(String::from("HashMap")),
          ["core", "num", "NonZero"] => Some(String::from("NonZero")),
          _ => None,
        };
      }
      if last.arguments.is_none()
        && let Some(nz) = nonzero_alias(&refs)
      {
        let is_local_bare = tp.path.leading_colon.is_none()
          && refs.len() == 1
          && cx
            .module()
            .is_some_and(|module| cx.has_local_item(module, nz));
        if !is_local_bare {
          return Some(String::from(nz));
        }
      }
      if last.arguments.is_none() && matches!(refs.as_slice(), ["packvec", "Bytes"]) {
        return Some(String::from("bytes"));
      }
      if last.arguments.is_none() && matches!(refs.as_slice(), ["packvec", "Utf8Bytes"]) {
        return None;
      }
      if is_vitrina_presence(&refs, vitrina) {
        return Some(String::from("Presence"));
      }
      None
    }
    Type::Reference(reference) => {
      if reference.mutability.is_none()
        && reference
          .lifetime
          .as_ref()
          .is_some_and(|lt| lt.ident == "static")
        && is_opaque_external_type(&reference.elem, vitrina)
      {
        None
      } else {
        Some(reference.to_token_stream().to_string())
      }
    }
    other => Some(other.to_token_stream().to_string()),
  }
}

/// Whether `ty` is an opaque caller-defined path (not a primitive, standard library type,
/// `packvec` type, `vitrina::Presence`, or non-path compound type) that a downstream crate may
/// implement `morandi_resolver::Output` or `Input` for behind `&'static`.
fn is_opaque_external_type(ty: &Type, vitrina: &Path) -> bool {
  let Type::Path(tp) = facts::unwrap_parens(ty) else {
    return false;
  };
  if tp.qself.is_some() {
    return true;
  }
  let Some(last) = tp.path.segments.last() else {
    return false;
  };
  let names = facts::unraw_segments(&tp.path);
  let refs: Vec<&str> = names.iter().map(String::as_str).collect();
  if refs
    .first()
    .is_some_and(|first| matches!(*first, "core" | "std" | "alloc" | "packvec"))
  {
    return false;
  }
  let has_intermediate_args = tp
    .path
    .segments
    .iter()
    .take(tp.path.segments.len().saturating_sub(1))
    .any(|seg| !seg.arguments.is_none());
  if has_intermediate_args {
    return true;
  }
  !(facts::canonical_primitive(&refs).is_some()
    || facts::canonical_stem(&refs).is_some()
    || (last.arguments.is_none() && nonzero_alias(&refs).is_some())
    || is_vitrina_presence(&refs, vitrina))
}

/// Returns the sole type argument when `arguments` is `<T>` with no other generic arguments.
fn single_type_arg(arguments: &PathArguments) -> Option<&Type> {
  let PathArguments::AngleBracketed(bracketed) = arguments else {
    return None;
  };
  if bracketed.args.len() != 1 {
    return None;
  }
  match bracketed.args.first()? {
    GenericArgument::Type(inner) => Some(inner),
    _ => None,
  }
}

/// Recognizes standard `NonZero*` integer type aliases written bare or under `core::num` / `std::num`.
fn nonzero_alias<'a>(segments: &[&'a str]) -> Option<&'a str> {
  let name = match segments {
    [name] => *name,
    ["core" | "std", "num", name] => *name,
    _ => return None,
  };
  matches!(
    name,
    "NonZeroI8"
      | "NonZeroI16"
      | "NonZeroI32"
      | "NonZeroI64"
      | "NonZeroI128"
      | "NonZeroIsize"
      | "NonZeroU8"
      | "NonZeroU16"
      | "NonZeroU32"
      | "NonZeroU64"
      | "NonZeroU128"
      | "NonZeroUsize"
  )
  .then_some(name)
}

/// Whether `segments` names `vitrina::Presence` (or `<configured vitrina>::Presence`).
fn is_vitrina_presence(segments: &[&str], vitrina: &Path) -> bool {
  if matches!(segments, ["vitrina", "Presence"]) {
    return true;
  }
  let configured = facts::unraw_segments(vitrina);
  let Some((last, prefix)) = segments.split_last() else {
    return false;
  };
  *last == "Presence"
    && prefix.len() == configured.len()
    && prefix
      .iter()
      .zip(&configured)
      .all(|(left, right)| *left == right.as_str())
}

/// How an input object is read.
fn input(
  cx: &mut PluginCx<'_, '_>,
  item: DefItem<'_, '_>,
  name: &Ident,
  served: &str,
  vitrina: &Path,
) -> TokenStream {
  for field in item.fields() {
    if let (Some(member), Some(rt)) = (field.member(), field.rust_type()) {
      check_table_type(cx, member, rt, true);
    }
  }
  for variant in item.variants() {
    if let (Some(member), Some(rt)) = (variant.member(), variant.rust_type()) {
      check_table_type(cx, member, rt, true);
    }
  }
  let reads = reads(item);
  let is_one_of = item.fields().next().is_none() && !reads.is_empty();
  if !is_one_of && !reads.iter().any(|read| read.is_presence) {
    let pairs = plain(&reads);
    return unnamed(quote!(::morandi_resolver::input!(self::#name = #served { #pairs });));
  }
  let (idents, names): (Vec<_>, Vec<_>) =
    reads.iter().map(|read| (&read.ident, &read.served)).unzip();
  let (members, body) = if is_one_of {
    let types = reads.iter().map(|read| &read.ty);
    // Each is nullable in the schema, and the one that is there is not.
    let members =
      quote!(#(::morandi_resolver::Member::of::<::core::option::Option<#types>>(#names)),*);
    let wanted = format!("one field of `{served}`");
    let body = quote! {
      let mut __morandi_given = __morandi_fields.iter().map(|(__morandi_name, _)| __morandi_name);
      match (__morandi_given.next(), __morandi_given.next()) {
        #((::core::option::Option::Some(#names), ::core::option::Option::None) => {
          __morandi_fields.get(#names).map(Self::#idents)
        })*
        _ => ::core::result::Result::Err(__morandi_written.mismatch(#wanted)),
      }
    };
    (members, body)
  } else {
    (members(&reads), fill(&reads, vitrina))
  };
  quote! {
    impl<__MorandiK: ::morandi_resolver::Kind> ::morandi_resolver::Input<__MorandiK> for self::#name {
      fn describe() -> ::morandi_resolver::Type {
        ::morandi_resolver::Type::Named(#served)
      }

      fn read(
        __morandi_written: &::morandi_resolver::Written<__MorandiK>,
      ) -> ::core::result::Result<Self, ::morandi_resolver::Failure> {
        let ::morandi_resolver::Written::Object(__morandi_fields) = __morandi_written else {
          return ::core::result::Result::Err(__morandi_written.mismatch("an object"));
        };
        __morandi_fields.only(&[#(#names),*])?;
        #body
      }

      fn shape() -> ::morandi_resolver::Shape<__MorandiK> {
        ::morandi_resolver::Shape::object::<Self>([#members])
      }
    }
  }
}

/// How the arguments of a field are read.
fn arguments(cx: &mut PluginCx<'_, '_>, item: DefItem<'_, '_>, vitrina: &Path) -> TokenStream {
  for field in item.fields() {
    if let (Some(member), Some(rt)) = (field.member(), field.rust_type()) {
      check_table_type(cx, member, rt, true);
    }
  }
  let (name, reads) = (item.ident(), reads(item));
  if !reads.iter().any(|read| read.is_presence) {
    let pairs = plain(&reads);
    return unnamed(quote!(::morandi_resolver::arguments!(self::#name { #pairs });));
  }
  let names = reads.iter().map(|read| &read.served);
  let (members, fill) = (members(&reads), fill(&reads, vitrina));
  quote! {
    impl<__MorandiK: ::morandi_resolver::Kind> ::morandi_resolver::Arguments<__MorandiK> for self::#name {
      fn describe() -> ::std::vec::Vec<::morandi_resolver::Member<__MorandiK>> {
        ::std::vec![#members]
      }

      fn read(
        __morandi_fields: &::morandi_resolver::Fields<__MorandiK>,
      ) -> ::core::result::Result<Self, ::morandi_resolver::Failure> {
        __morandi_fields.only(&[#(#names),*])?;
        #fill
      }
    }
  }
}

/// `first: "first", …`
fn plain(reads: &[Read]) -> TokenStream {
  let pairs = reads
    .iter()
    .map(|Read { ident, served, .. }| quote!(#ident: #served));
  quote!(#(#pairs),*)
}

fn members(reads: &[Read]) -> TokenStream {
  let members = reads.iter().map(|read| {
    let (ty, served) = (&read.ty, &read.served);
    if read.is_presence {
      quote!(::morandi_resolver::Member::of::<::core::option::Option<#ty>>(#served))
    } else {
      quote!(::morandi_resolver::Member::of::<#ty>(#served))
    }
  });
  quote!(#(#members),*)
}

/// The struct, each field read from `__morandi_fields`.
fn fill(reads: &[Read], vitrina: &Path) -> TokenStream {
  let fields = reads.iter().map(|read| {
    let (ident, served, ty) = (&read.ident, &read.served, &read.ty);
    if !read.is_presence {
      return quote!(#ident: __morandi_fields.get(#served)?);
    }
    quote! {
      #ident: match __morandi_fields.find::<::core::option::Option<#ty>>(#served)? {
        ::core::option::Option::None => #vitrina::Presence::Absent,
        ::core::option::Option::Some(::core::option::Option::None) => #vitrina::Presence::Null,
        ::core::option::Option::Some(::core::option::Option::Some(__morandi_value)) => {
          #vitrina::Presence::Value(__morandi_value)
        }
      }
    }
  });
  quote!(::core::result::Result::Ok(Self { #(#fields),* }))
}

// ---- what is answered

/// One field that a method answers.
struct Method {
  /// Its signature, without a body.
  signature: TokenStream,
  /// The same as an author writes it, for the docs.
  shown: syn::ImplItemFn,
  /// Its line of the table.
  line: TokenStream,
  docs: Vec<String>,
  /// The method's name, for a message.
  name: String,
}

/// The trait of an object, its answers, and what reads the arguments of its fields.
fn object(
  all: &Resolvers,
  cx: &mut PluginCx<'_, '_>,
  def: Def<'_>,
  name: &Ident,
) -> Option<TokenStream> {
  let item = cx.item(def.id())?;
  if all.events == Some(def.id()) {
    cx.report(report(
      DiagnosticKind::Unsupported,
      def.location(),
      &format!(
        "`{}` is the root of the subscriptions, and no resolver answers one yet",
        def.name()
      ),
      "leave the subscriptions out of this schema",
    ));
    return None;
  }
  let is_root = all.roots.contains(&def.id());
  let served = def.name();
  let (mut readers, mut lines, mut methods) = (TokenStream::new(), Vec::new(), Vec::new());
  let trait_ = format_ident!("{name}Resolver");
  let held: BTreeMap<MemberId, (&Ident, Option<&RustType>)> = item
    .fields()
    .filter_map(|held| match held.model().ident() {
      FieldIdent::Named(ident) => Some((held.member()?.id(), (ident, held.rust_type()))),
      FieldIdent::Index(_) => None,
    })
    .collect();
  for id in super::fields(def) {
    let field = cx.model().member(id);
    if !all.ways.contains_key(&id) {
      if let Some(&(ident, rt)) = held.get(&id) {
        if let Some(rt) = rt {
          check_table_type(cx, field, rt, false);
        }
        let field = field.name();
        lines
          .push(quote!((#field, ::morandi_resolver::lend(|__morandi_row: &Self| &__morandi_row.#ident))));
      } else {
        cx.report(report(
          DiagnosticKind::Unsupported,
          field.location(),
          &format!(
            "the item of `{served}` has no field for `{}`, and nothing answers it",
            field.name()
          ),
          "write `@resolve` on it, or let the generator keep it",
        ));
      }
      continue;
    }
    if !field.arguments().is_empty() {
      if !cx.require_arguments(id, field.location()) {
        continue;
      }
      if let Some(item) = cx.arguments(id) {
        readers.extend(arguments(cx, item, &cx.options().vitrina()));
      }
    }
    if let Some(method) = method(all, cx, field, name, &trait_, is_root) {
      lines.push(method.line.clone());
      methods.push(method);
    }
  }

  let kind = kind(all.calls);
  let (bound, trait_) = if methods.is_empty() {
    (quote!(::morandi_resolver::Resolver), None)
  } else {
    (
      quote!(self::#trait_),
      Some(written(cx, def, &trait_, name, &methods)),
    )
  };
  let shared = shared(all.calls);
  let context = context(name);
  let object = unnamed(quote!(::morandi_resolver::object!(self::#name = #served);));
  let docs = doc(&[String::from("Its answers, for the table.")]);
  let parent = if is_root {
    quote!(::morandi_resolver::Root)
  } else {
    quote!(Self)
  };
  Some(quote! {
    #object
    #context
    #readers
    #trait_
    impl self::#name {
      #docs
      #[doc(hidden)]
      pub fn __answers<__MorandiR>() -> ::morandi_resolver::ObjectAnswers<__MorandiR, #kind>
      where
        __MorandiR: #bound #shared,
      {
        ::morandi_resolver::object::<__MorandiR, #parent, #kind>(#served, [#(#lines),*])
      }
    }
  })
}

/// The kind of a program, and what a shared one asks of its resolver beside the traits.
fn kind(calls: Calls) -> TokenStream {
  match calls {
    Calls::Shared => quote!(::morandi_resolver::Shared),
    Calls::Local | Calls::Blocking => quote!(::morandi_resolver::Local),
  }
}

fn shared(calls: Calls) -> TokenStream {
  match calls {
    Calls::Shared => {
      let both = quote!(::core::marker::Send + ::core::marker::Sync);
      quote!(+ ::morandi_resolver::Resolver<Context: #both> + #both)
    }
    Calls::Local | Calls::Blocking => TokenStream::new(),
  }
}

/// The method and the line of `field`, of the object whose item is `name`.
fn method(
  all: &Resolvers,
  cx: &mut PluginCx<'_, '_>,
  field: Member<'_>,
  name: &Ident,
  trait_: &Ident,
  is_root: bool,
) -> Option<Method> {
  let id = field.id();
  let way = match (*all.ways.get(&id)?, all.calls) {
    (Way::Later, Calls::Blocking) => Way::Blocks,
    (Way::Blocks, Calls::Local) => {
      cx.report(report(
        DiagnosticKind::ResolveMisuse,
        field.location(),
        "`@resolve(blocking: true)` stands in a program whose calls stay on one thread, and would stop it",
        "write an `async` resolver that gives a pool what it can send, or `with_calls(Calls::Blocking)`",
      ));
      return None;
    }
    (way, _) => way,
  };
  let (method, rt) = (cx.left_out_name(id)?.clone(), cx.left_out_type(id)?);
  let answer = rt.ty().clone();
  check_table_type(cx, field, rt, false);
  let args = cx.arguments(id).map(|item| item.ident().clone());
  let lends = answered(cx, field).unwrap_or_else(|| quote!(::morandi_resolver::Cx));

  let (parent, result) = match way {
    _ if is_root => (None, quote!(#answer)),
    Way::Now => (Some(quote!(parent: &#name)), quote!(#answer)),
    _ => (
      Some(quote!(parents: ::morandi_resolver::Level<'_, #name>)),
      quote!(::morandi_resolver::Each<#answer>),
    ),
  };
  let taken = args.iter().map(|args| quote!(args: &#args));
  let taken: Vec<_> = parent.into_iter().chain(taken).collect();
  let result = quote!(::core::result::Result<#result, Self::Error>);
  let head = quote!(fn #method(&self, #(#taken,)* cx: #lends<'_, Self>));
  let signature = match (way, all.calls) {
    (Way::Later, Calls::Shared) => {
      quote!(#head -> impl ::core::future::Future<Output = #result> + ::core::marker::Send;)
    }
    (Way::Later, _) => quote!(#head -> impl ::core::future::Future<Output = #result>;),
    _ => quote!(#head -> #result;),
  };

  let owner_path = cx
    .path_to(field.owner())
    .map_or_else(|| quote!(#name), ToTokens::into_token_stream);
  let args_path = args.as_ref().map(|args| {
    cx.arguments_path(id)
      .map_or_else(|| quote!(#args), ToTokens::into_token_stream)
  });
  let shown_parent = match way {
    _ if is_root => None,
    Way::Now => Some(quote!(parent: &#owner_path)),
    _ => Some(quote!(parents: ::morandi_resolver::Level<'_, #owner_path>)),
  };
  let shown_taken: Vec<_> = shown_parent
    .into_iter()
    .chain(args_path.iter().map(|args| quote!(args: &#args)))
    .collect();
  let shown_head = quote!(fn #method(&self, #(#shown_taken,)* cx: #lends<'_, Self>));
  let shown: syn::ImplItemFn = match way {
    Way::Later => syn::parse_quote!(async #shown_head -> #result { todo!() }),
    _ => syn::parse_quote!(#shown_head -> #result { todo!() }),
  };

  let (takes, given) = match &args {
    Some(args) => (quote!(__morandi_args: &self::#args), quote!(__morandi_args,)),
    None => (quote!(_: &()), TokenStream::new()),
  };
  let call = quote!(<__MorandiR as self::#trait_>::#method);
  let answer = match (way, is_root) {
    (Way::Later, true) => quote! {
      ::morandi_resolver::root(|__morandi_resolver: &__MorandiR, #takes, __morandi_cx| {
        ::morandi_resolver::pin(#call(__morandi_resolver, #given __morandi_cx.wanting()))
      })
    },
    // A blocking root runs once per parent on its level: once for an operation's root, and once
    // per parent when a root type is reached through a field.
    (_, true) => quote! {
      ::morandi_resolver::blocking(
        |__morandi_resolver: &__MorandiR,
         __morandi_parents: ::morandi_resolver::Level<'_, ::morandi_resolver::Root>,
         #takes,
         __morandi_cx| {
          ::core::result::Result::Ok::<_, ::morandi_resolver::Failure>(
            __morandi_parents.try_map(|_| #call(__morandi_resolver, #given __morandi_cx.wanting())),
          )
        },
      )
    },
    (Way::Now, false) => quote! {
      ::morandi_resolver::now(|__morandi_resolver: &__MorandiR, __morandi_parent: &Self, #takes, __morandi_cx| {
        #call(__morandi_resolver, __morandi_parent, #given __morandi_cx.wanting())
      })
    },
    (Way::Later, false) => quote! {
      ::morandi_resolver::level(
        |__morandi_resolver: &__MorandiR,
         __morandi_parents: ::morandi_resolver::Level<'_, Self>,
         #takes,
         __morandi_cx| {
          ::morandi_resolver::pin(#call(__morandi_resolver, __morandi_parents, #given __morandi_cx.wanting()))
        },
      )
    },
    (Way::Blocks, false) => quote! {
      ::morandi_resolver::blocking(
        |__morandi_resolver: &__MorandiR,
         __morandi_parents: ::morandi_resolver::Level<'_, Self>,
         #takes,
         __morandi_cx| {
          #call(__morandi_resolver, __morandi_parents, #given __morandi_cx.wanting())
        },
      )
    },
  };
  let served = field.name();
  let mut lines = vec![format!(
    "`{}.{served}`.",
    cx.model().def(field.owner()).name()
  )];
  if let Some(text) = field.description() {
    lines.push(String::new());
    lines.extend(docs::rustdoc(text.text()));
  }
  Some(Method {
    signature,
    shown,
    line: quote!((#served, #answer)),
    docs: lines,
    name: method.unraw().to_string(),
  })
}

/// The context of a call that answers `field`, by the type that it answers; `None` for a leaf.
fn answered(cx: &PluginCx<'_, '_>, field: Member<'_>) -> Option<TokenStream> {
  let model = cx.model();
  let mut ty = model.type_expr(field.ty()?).ty();
  loop {
    match model.ty(ty).kind() {
      TyKind::List(item) => ty = item,
      TyKind::Named(named) => {
        let of = model.def(named.def());
        let has = matches!(
          of.kind(),
          DefKind::Object | DefKind::Interface | DefKind::Union
        );
        let mut path = has.then(|| cx.path_to(of.id()))??;
        let last = path.segments.last_mut()?;
        last.ident = format_ident!("{}Cx", last.ident);
        return Some(path.into_token_stream());
      }
      _ => return None,
    }
  }
}

/// The trait of the object `name`.
fn written(
  cx: &PluginCx<'_, '_>,
  owner: Def<'_>,
  trait_: &Ident,
  name: &Ident,
  methods: &[Method],
) -> TokenStream {
  let shown = shorten_examples(cx, owner, methods);
  let shown: syn::File = syn::parse_quote!(impl #trait_ for Shop { #(#shown)* });
  let mut docs = vec![
    format!("Answers the fields of `{name}` that no struct holds."),
    String::new(),
    // As text: a doctest that is ignored would stand in each report of a program's tests.
    String::from("```text"),
  ];
  docs.extend(prettyplease::unparse(&shown).lines().map(str::to_owned));
  docs.push(String::from("```"));
  let docs = doc(&docs);

  let mut names: Vec<String> = methods
    .iter()
    .take(NAMED)
    .map(|one| format!("`{}`", one.name))
    .collect();
  if methods.len() > NAMED {
    names.push(format!("and {} more", methods.len() - NAMED));
  }
  let message = format!("`{{Self}}` does not resolve `{name}`: {}", names.join(", "));
  let label = format!("write `impl {trait_} for {{Self}}`");
  let note = format!("the docs of `{trait_}` hold each of its methods, ready to copy");
  let methods = methods.iter().map(|method| {
    let (docs, signature) = (doc(&method.docs), &method.signature);
    quote!(#docs #signature)
  });
  quote! {
    #docs
    #[diagnostic::on_unimplemented(message = #message, label = #label, note = #note)]
    pub trait #trait_: ::morandi_resolver::Resolver {
      #(#methods)*
    }
  }
}

fn doc(lines: &[String]) -> TokenStream {
  let lines = lines.iter().map(|line| docs::attribute(line));
  quote!(#(#lines)*)
}

/// Canonical stem of a path without generic arguments, used to detect name collisions when
/// shortening paths in doc examples.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct PathStem {
  leading_colon: bool,
  segments: Vec<String>,
}

impl PathStem {
  fn of(path: &Path) -> Option<Self> {
    if path
      .segments
      .first()
      .is_none_or(|first| first.ident == "Self")
    {
      return None;
    }
    Some(Self {
      leading_colon: path.leading_colon.is_some(),
      segments: facts::unraw_segments(path),
    })
  }

  fn last(&self) -> &str {
    self.segments.last().map_or("", String::as_str)
  }

  fn prefix(&self) -> &[String] {
    self.segments.split_last().map_or(&[], |(_, prefix)| prefix)
  }

  /// Whether this path is anchored from the crate or extern-crate root (`::...` or `crate::...`),
  /// so it remains valid verbatim outside the generated module.
  fn is_anchored(&self) -> bool {
    self.leading_colon || self.segments.first().is_some_and(|first| first == "crate")
  }
}

#[cfg(test)]
std::thread_local! {
  static SHORTEN_STEPS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn counted_shorten_steps<R>(run: impl FnOnce() -> R) -> (R, usize) {
  SHORTEN_STEPS.with(|steps| steps.set(0));
  let answer = run();
  (answer, SHORTEN_STEPS.with(core::cell::Cell::get))
}

#[cfg(test)]
fn tick_shorten() {
  SHORTEN_STEPS.with(|steps| steps.set(steps.get() + 1));
}

/// Shortens paths in the doc examples of `methods` to their last segment where unambiguous,
/// preserving qualification whenever shortening would merge distinct types (including collisions
/// with items emitted in `owner`'s module).
fn shorten_examples(
  cx: &PluginCx<'_, '_>,
  owner: Def<'_>,
  methods: &[Method],
) -> Vec<syn::ImplItemFn> {
  let owner_prefix: Option<Vec<String>> = cx
    .path_to(owner.id())
    .and_then(|path| PathStem::of(&path))
    .map(|stem| stem.prefix().to_vec());
  let mut stems: BTreeMap<String, BTreeSet<PathStem>> = BTreeMap::new();

  struct Collector<'a>(&'a mut BTreeMap<String, BTreeSet<PathStem>>);
  impl<'ast> Visit<'ast> for Collector<'_> {
    fn visit_type_path(&mut self, ty: &'ast syn::TypePath) {
      if ty.qself.is_none() {
        syn::visit::visit_type_path(self, ty);
      }
    }

    fn visit_expr_path(&mut self, expr: &'ast syn::ExprPath) {
      if expr.qself.is_none() {
        syn::visit::visit_expr_path(self, expr);
      }
    }

    fn visit_path(&mut self, path: &'ast Path) {
      syn::visit::visit_path(self, path);
      if let Some(stem) = PathStem::of(path) {
        self
          .0
          .entry(stem.last().to_owned())
          .or_default()
          .insert(stem);
      }
    }
  }
  for method in methods {
    Collector(&mut stems).visit_signature(&method.shown.sig);
  }

  // Query the prebuilt per-module index only for last segments appearing in this trait's
  // signatures so schema items such as `Option` or `Result` keep external paths qualified without
  // scanning every definition per trait.
  if let Some(prefix) = &owner_prefix {
    for (last, found) in &mut stems {
      #[cfg(test)]
      tick_shorten();
      if cx.has_local_item(owner.module(), last) {
        let mut segments = prefix.clone();
        segments.push(last.clone());
        found.insert(PathStem {
          leading_colon: false,
          segments,
        });
      }
    }
  }

  // Precompute `(total_stems, unanchored_stems)` once per last segment so rewriting each path is
  // O(log K) rather than re-scanning the stem set per occurrence.
  let counts: BTreeMap<String, (usize, usize)> = stems
    .into_iter()
    .map(|(last, found)| {
      let unanchored = found.iter().filter(|stem| !stem.is_anchored()).count();
      (last, (found.len(), unanchored))
    })
    .collect();

  struct Shortener<'a> {
    counts: &'a BTreeMap<String, (usize, usize)>,
    owner_prefix: Option<&'a [String]>,
  }
  impl VisitMut for Shortener<'_> {
    fn visit_type_path_mut(&mut self, ty: &mut syn::TypePath) {
      if ty.qself.is_none() {
        syn::visit_mut::visit_type_path_mut(self, ty);
      }
    }

    fn visit_expr_path_mut(&mut self, expr: &mut syn::ExprPath) {
      if expr.qself.is_none() {
        syn::visit_mut::visit_expr_path_mut(self, expr);
      }
    }

    fn visit_path_mut(&mut self, path: &mut Path) {
      syn::visit_mut::visit_path_mut(self, path);
      let Some(stem) = PathStem::of(path) else {
        return;
      };
      let Some(&(total, unanchored)) = self.counts.get(stem.last()) else {
        return;
      };
      let can_shorten = total <= 1
        // When a local schema item collides only with anchored paths (`::...` or `crate::...`),
        // shorten the local schema item while keeping anchored paths qualified so the example
        // stays directly copyable under `use shop::*;`.
        || (!stem.is_anchored()
          && self
            .owner_prefix
            .is_some_and(|prefix| stem.prefix() == prefix)
          && unanchored == 1);
      if can_shorten && let Some(last) = path.segments.pop() {
        path.leading_colon = None;
        path.segments = core::iter::once(last).collect();
      }
    }
  }

  let mut shortener = Shortener {
    counts: &counts,
    owner_prefix: owner_prefix.as_deref(),
  };
  methods
    .iter()
    .map(|method| {
      let mut shown = method.shown.clone();
      shortener.visit_signature_mut(&mut shown.sig);
      shown
    })
    .collect()
}

// ---- the whole table

/// `answers`, in the root of the tree.
pub(super) fn root_items(all: &Resolvers, cx: &mut PluginCx<'_, '_>) -> Items {
  let mut out = Items::new();
  let model = cx.model();
  let (mut objects, mut bounds) = (Vec::new(), Vec::new());
  let mut at = None;
  for id in model.defs() {
    let def = model.def(id);
    let is_ours =
      def.kind() == DefKind::Object && all.reached.contains(&id) && all.events != Some(id);
    let Some(path) = cx.path_to(id).filter(|_| is_ours && cx.item(id).is_some()) else {
      continue;
    };
    at = at.or(Some(def.location()));
    if super::fields(def).any(|field| all.ways.contains_key(&field)) {
      let mut path = path.clone();
      if let Some(last) = path.segments.last_mut() {
        last.ident = format_ident!("{}Resolver", last.ident);
      }
      bounds.push(path);
    }
    objects.push(path);
  }
  let Some(at) = at else {
    return out;
  };
  let (kind, shared) = (kind(all.calls), shared(all.calls));
  let docs = doc(&[
    String::from(
      "The answers of each object of the schema, by the traits that the resolver implements. More by hand can",
    ),
    String::from("be chained to them, and `Answers` is collected of all."),
  ]);
  parsed(
    at,
    quote! {
      #docs
      pub fn answers<__MorandiR>()
      -> impl ::core::iter::Iterator<Item = ::morandi_resolver::ObjectAnswers<__MorandiR, #kind>>
      where
        __MorandiR: ::morandi_resolver::Resolver #(+ #bounds)* #shared,
      {
        [#(#objects::__answers::<__MorandiR>()),*].into_iter()
      }
    },
    &mut out,
  );
  out
}
