//! What a run writes for the resolvers of a schema: the traits, and what the table reads.

use std::collections::BTreeMap;

use quote::{ToTokens, format_ident, quote};
use morandi_compiler::graphqlx::{Def, DefId, DefKind, Member, MemberId, TyKind, TypeExprId};
use syn::{Ident, Path, Type, ext::IdentExt, visit_mut::VisitMut};
use tokora::diagnostic::Location;
use vitrina_codegen::FieldIdent;

use super::{Calls, Resolvers, Way, report};
use crate::{
  DefItem, DiagnosticKind, Item, Items, PluginCx, RustType, Shape, VariantOf, docs,
  proc_macro2::TokenStream,
  rust_type::{FloatWidth, Leaf, Lower, MapKind, SetKind},
  types::route::RoutedPrim,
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
      unnamed(quote!(::morandi_resolver::enumeration!(#name = #served { #values });))
    }),
    DefKind::InputObject => cx
      .item(def.id())
      .map(|item| input(cx, item, &name, served, &cx.options().vitrina())),
    DefKind::Interface => cx.value_enum(def.id()).map(|item| {
      let value = item.ident();
      let members = variants(cx, item, def.location());
      let context = context(&name);
      let union = unnamed(quote!(::morandi_resolver::union!(#value = #served { #members });));
      quote!(#union #context)
    }),
    DefKind::Union => cx.item(def.id()).map(|item| {
      let members = variants(cx, item, def.location());
      let context = context(&name);
      let union = unnamed(quote!(::morandi_resolver::union!(#name = #served { #members });));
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
    pub type #alias<'c, R> = ::morandi_resolver::Cx<'c, R>;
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
      // An `@extern` scalar or a routed `String` / `Utf8Bytes` type is allowed; routed fixed-width
      // primitives are checked against the same allow-list (`bool`, `i32`, `f64`).
      Leaf::Routed(route) => match route.primitive() {
        None
        | Some(
          RoutedPrim::Bool
          | RoutedPrim::Float(FloatWidth::F64)
          | RoutedPrim::Int {
            signed: true,
            width: 32,
          },
        ) => None,
        Some(RoutedPrim::Char) => Some(String::from("char")),
        Some(RoutedPrim::Float(FloatWidth::F32)) => Some(String::from("f32")),
        Some(RoutedPrim::Int { signed, width }) => {
          Some(format!("{}{width}", if signed { "i" } else { "u" }))
        }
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
    return unnamed(quote!(::morandi_resolver::input!(#name = #served { #pairs });));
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
      let mut given = fields.iter().map(|(name, _)| name);
      match (given.next(), given.next()) {
        #((::core::option::Option::Some(#names), ::core::option::Option::None) => {
          fields.get(#names).map(Self::#idents)
        })*
        _ => ::core::result::Result::Err(written.mismatch(#wanted)),
      }
    };
    (members, body)
  } else {
    (members(&reads), fill(&reads, vitrina))
  };
  quote! {
    impl<K: ::morandi_resolver::Kind> ::morandi_resolver::Input<K> for #name {
      fn describe() -> ::morandi_resolver::Type {
        ::morandi_resolver::Type::Named(#served)
      }

      fn read(
        written: &::morandi_resolver::Written<K>,
      ) -> ::core::result::Result<Self, ::morandi_resolver::Failure> {
        let ::morandi_resolver::Written::Object(fields) = written else {
          return ::core::result::Result::Err(written.mismatch("an object"));
        };
        fields.only(&[#(#names),*])?;
        #body
      }

      fn shape() -> ::morandi_resolver::Shape<K> {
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
    return unnamed(quote!(::morandi_resolver::arguments!(#name { #pairs });));
  }
  let names = reads.iter().map(|read| &read.served);
  let (members, fill) = (members(&reads), fill(&reads, vitrina));
  quote! {
    impl<K: ::morandi_resolver::Kind> ::morandi_resolver::Arguments<K> for #name {
      fn describe() -> ::std::vec::Vec<::morandi_resolver::Member<K>> {
        ::std::vec![#members]
      }

      fn read(
        fields: &::morandi_resolver::Fields<K>,
      ) -> ::core::result::Result<Self, ::morandi_resolver::Failure> {
        fields.only(&[#(#names),*])?;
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

/// The struct, each field read from `fields`.
fn fill(reads: &[Read], vitrina: &Path) -> TokenStream {
  let fields = reads.iter().map(|read| {
    let (ident, served, ty) = (&read.ident, &read.served, &read.ty);
    if !read.is_presence {
      return quote!(#ident: fields.get(#served)?);
    }
    quote! {
      #ident: match fields.find::<::core::option::Option<#ty>>(#served)? {
        ::core::option::Option::None => #vitrina::Presence::Absent,
        ::core::option::Option::Some(::core::option::Option::None) => #vitrina::Presence::Null,
        ::core::option::Option::Some(::core::option::Option::Some(value)) => {
          #vitrina::Presence::Value(value)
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
        lines.push(quote!((#field, ::morandi_resolver::lend(|row: &#name| &row.#ident))));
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
    (quote!(#trait_), Some(written(&trait_, name, &methods)))
  };
  let shared = shared(all.calls);
  let context = context(name);
  let object = unnamed(quote!(::morandi_resolver::object!(#name = #served);));
  let docs = doc(&[String::from("Its answers, for the table.")]);
  let parent = if is_root {
    quote!(::morandi_resolver::Root)
  } else {
    quote!(#name)
  };
  Some(quote! {
    #object
    #context
    #readers
    #trait_
    impl #name {
      #docs
      #[doc(hidden)]
      pub fn __answers<R>() -> ::morandi_resolver::ObjectAnswers<R, #kind>
      where
        R: #bound #shared,
      {
        ::morandi_resolver::object::<R, #parent, #kind>(#served, [#(#lines),*])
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
  let shown: syn::ImplItemFn = match way {
    Way::Later => syn::parse_quote!(async #head -> #result { todo!() }),
    _ => syn::parse_quote!(#head -> #result { todo!() }),
  };

  let (takes, given) = match &args {
    Some(args) => (quote!(args: &#args), quote!(args,)),
    None => (quote!(_: &()), TokenStream::new()),
  };
  let call = quote!(<R as #trait_>::#method);
  let answer = match (way, is_root) {
    (Way::Later, true) => quote! {
      ::morandi_resolver::root(|shop: &R, #takes, cx| {
        ::morandi_resolver::pin(#call(shop, #given cx.wanting()))
      })
    },
    // A blocking root runs once per parent on its level: once for an operation's root, and once
    // per parent when a root type is reached through a field.
    (_, true) => quote! {
      ::morandi_resolver::blocking(
        |shop: &R, parents: ::morandi_resolver::Level<'_, ::morandi_resolver::Root>, #takes, cx| {
          ::core::result::Result::Ok::<_, ::morandi_resolver::Failure>(
            parents.try_map(|_| #call(shop, #given cx.wanting())),
          )
        },
      )
    },
    (Way::Now, false) => quote! {
      ::morandi_resolver::now(|shop: &R, parent: &#name, #takes, cx| {
        #call(shop, parent, #given cx.wanting())
      })
    },
    (Way::Later, false) => quote! {
      ::morandi_resolver::level(
        |shop: &R, parents: ::morandi_resolver::Level<'_, #name>, #takes, cx| {
          ::morandi_resolver::pin(#call(shop, parents, #given cx.wanting()))
        },
      )
    },
    (Way::Blocks, false) => quote! {
      ::morandi_resolver::blocking(
        |shop: &R, parents: ::morandi_resolver::Level<'_, #name>, #takes, cx| {
          #call(shop, parents, #given cx.wanting())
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
    shown: short(shown),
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
fn written(trait_: &Ident, name: &Ident, methods: &[Method]) -> TokenStream {
  let shown = methods.iter().map(|method| &method.shown);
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

/// `method`, with each path by its last name.
fn short(mut method: syn::ImplItemFn) -> syn::ImplItemFn {
  struct Last;
  impl VisitMut for Last {
    fn visit_path_mut(&mut self, path: &mut Path) {
      syn::visit_mut::visit_path_mut(self, path);
      let is_own = path
        .segments
        .first()
        .is_some_and(|first| first.ident == "Self");
      if !is_own && let Some(last) = path.segments.pop() {
        path.leading_colon = None;
        path.segments = core::iter::once(last).collect();
      }
    }
  }
  Last.visit_signature_mut(&mut method.sig);
  method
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
      "The answers of each object of the schema, by the traits that `R` implements. More by hand can",
    ),
    String::from("be chained to them, and `Answers` is collected of all."),
  ]);
  parsed(
    at,
    quote! {
      #docs
      pub fn answers<R>()
      -> impl ::core::iter::Iterator<Item = ::morandi_resolver::ObjectAnswers<R, #kind>>
      where
        R: ::morandi_resolver::Resolver #(+ #bounds)* #shared,
      {
        [#(#objects::__answers::<R>()),*].into_iter()
      }
    },
    &mut out,
  );
  out
}
