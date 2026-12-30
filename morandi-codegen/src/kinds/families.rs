//! Family plans and Stage 10 method-name claims.

use std::collections::{BTreeMap, BTreeSet};

use morandi_compiler::graphqlx::{Cx, Def, DefId, Diagnostic, Member, MemberId, Model, TypeExprId};
use syn::{Ident, ext::IdentExt};
use tokora::diagnostic::Location;
use vitrina_codegen::{Family, MapRow, SetRow, VariantFamily, VecKey};

use crate::{
  Accessor, CodegenOptions, DiagnosticKind, GenCx, Generator, Role, RustType, Shape,
  accessors::Accessors,
  cx::Reports,
  driver::Tables,
  kinds::ctor::Start,
  names::methods,
  outline::Whose,
  values::is_null_value,
  walk::{Disposition, Kind},
};

/// The planned families for a single struct field after Stage 10 claims.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FieldPlan {
  /// Enabled families with their `const` flag, in claim order (`Family::ALL_WORDS`, then table order).
  enabled: Vec<(Family, bool)>,
  /// Families that a claim drops, and those that vitrina writes for the field's shape by itself and
  /// nobody asked for: emitted in `Families::skips` with no spec entry.
  skipped: Vec<Family>,
  /// Singular element/entry/member identifier, when the shape admits one and a singular was given.
  singular: Option<Ident>,
  /// Whether the field's default has its function, `default_<field>`.
  default_fn: bool,
  /// Whether the field's default, when it is `const`, has its constant, `DEFAULT_<FIELD>`.
  default_const: bool,
}

impl FieldPlan {
  /// Whether `family` is enabled on this field.
  pub(crate) fn has(&self, family: Family) -> bool {
    self.enabled.iter().any(|&(f, _)| f == family)
  }

  /// Whether `family` is enabled and `const` on this field.
  pub(crate) fn is_const(&self, family: Family) -> bool {
    self
      .enabled
      .iter()
      .find(|&&(f, _)| f == family)
      .is_some_and(|&(_, is_const)| is_const)
  }

  /// Whether `family` is kept off the field.
  #[cfg_attr(
    not(test),
    expect(dead_code, reason = "tests query skipped families directly")
  )]
  pub(crate) fn is_skipped(&self, family: Family) -> bool {
    self.skipped.contains(&family)
  }

  /// Enabled `(family, is_const)` pairs in claim order.
  pub(crate) fn enabled(&self) -> &[(Family, bool)] {
    &self.enabled
  }

  /// The families that are kept off the field.
  pub(crate) fn skipped(&self) -> &[Family] {
    &self.skipped
  }

  /// Singular identifier for table rows (`Vec`, `Map`, `Set`), if any.
  pub(crate) fn singular(&self) -> Option<&Ident> {
    self.singular.as_ref()
  }

  /// Whether the field's default has its function.
  pub(crate) const fn default_fn(&self) -> bool {
    self.default_fn
  }

  /// Whether the field's default, when it is `const`, has its constant.
  pub(crate) const fn default_const(&self) -> bool {
    self.default_const
  }

  /// Drops `family` from `enabled` and records it in `skipped`.
  fn drop_family(&mut self, family: Family) {
    self.enabled.retain(|&(f, _)| f != family);
    if !self.skipped.contains(&family) {
      self.skipped.push(family);
    }
  }

  /// Enables `family` with `is_const`, removing it from `skipped` if present and preserving
  /// `Family::ALL_WORDS` order among word families.
  fn enable_family(&mut self, family: Family, is_const: bool) {
    self.skipped.retain(|&f| f != family);
    if self.has(family) {
      return;
    }
    if let Some(rank) = Family::ALL_WORDS.iter().position(|&f| f == family) {
      let at = self
        .enabled
        .iter()
        .position(|&(f, _)| {
          Family::ALL_WORDS
            .iter()
            .position(|&word| word == f)
            .is_none_or(|existing| existing > rank)
        })
        .unwrap_or(self.enabled.len());
      self.enabled.insert(at, (family, is_const));
    } else {
      self.enabled.push((family, is_const));
    }
  }
}

/// The planned families for a single enum variant (unit enum or `@oneOf` value enum) after Stage 10
/// claims.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VariantPlan {
  unwrap: bool,
  try_unwrap: bool,
  skipped: Vec<VariantFamily>,
}

impl VariantPlan {
  /// The plan of a variant of a type that asks for `accessors`, before any claim.
  const fn asked(accessors: Accessors) -> Self {
    Self {
      unwrap: accessors.has(Accessor::Unwrap),
      try_unwrap: accessors.has(Accessor::TryUnwrap),
      skipped: Vec::new(),
    }
  }

  /// Whether `unwrap_<stem>` (+ `_ref`, `_mut`) is enabled.
  pub(crate) const fn unwrap(&self) -> bool {
    self.unwrap
  }

  /// Whether `try_unwrap_<stem>` (+ `_ref`, `_mut`) is enabled.
  pub(crate) const fn try_unwrap(&self) -> bool {
    self.try_unwrap
  }

  /// Variant families dropped by Stage 10 claims.
  pub(crate) fn skipped(&self) -> &[VariantFamily] {
    &self.skipped
  }

  fn drop_family(&mut self, family: VariantFamily) {
    match family {
      VariantFamily::Unwrap => self.unwrap = false,
      VariantFamily::TryUnwrap => self.try_unwrap = false,
      _ => {}
    }
    if !self.skipped.contains(&family) {
      self.skipped.push(family);
    }
  }
}

/// Which of the methods that set a field a struct cannot do without: those by which each value of a
/// field that `new` does not take can be written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Needed {
  /// `with_x`: `new` starts the field.
  with: bool,
  /// `maybe_with_x`: `new` starts the field at something else than its null, which `with_x` does not
  /// take.
  maybe_with: bool,
}

impl Needed {
  /// Those of a field of `rust_type`, which `new` starts as `start` says; `None` is a parameter's.
  pub(crate) fn of(model: &Model, rust_type: &RustType, start: Option<Start>) -> Self {
    let with = !matches!(start, None | Some(Start::Param));
    let has_null = matches!(
      rust_type.shape(),
      Shape::Option { .. } | Shape::Presence { .. }
    );
    Self {
      with,
      maybe_with: with && has_null && !starts_null(model, start),
    }
  }
}

/// Whether `new` starts a field at `None`, the one null of an `Option`.
pub(crate) fn starts_null(model: &Model, start: Option<Start>) -> bool {
  match start {
    Some(Start::Empty) => true,
    Some(Start::Schema(value)) => is_null_value(model.value(value).kind()),
    _ => false,
  }
}

/// The families that vitrina writes on a field of `shape` where nothing says otherwise.
fn by_shape(shape: &Shape) -> Vec<Family> {
  match shape {
    Shape::Plain | Shape::Bool | Shape::Presence { .. } => Vec::new(),
    Shape::Option { .. } => vec![Family::Ref, Family::RefMut],
    Shape::Vec { .. } => {
      let rows = VecKey::ALL.into_iter().map(Family::Vec);
      rows.chain([Family::Take]).collect()
    }
    Shape::Map { .. } => {
      let rows = MapRow::ALL.iter().copied().map(Family::Map);
      rows.chain([Family::Take]).collect()
    }
    Shape::Set { .. } => {
      let rows = SetRow::ALL.iter().copied().map(Family::Members);
      rows.chain([Family::Take]).collect()
    }
  }
}

/// Computes the initial [`FieldPlan`] for a field before Stage 10 claims: what each field has, what is
/// `needed` of it, and which of `accessors` its type has a use for.
pub(crate) fn plan(
  rust_type: &RustType,
  singular: Option<&Ident>,
  accessors: Accessors,
  needed: Needed,
) -> FieldPlan {
  let shape = rust_type.shape();
  let is_copy = rust_type.is_copy();
  let is_default = rust_type.is_default();
  let is_option = matches!(shape, Shape::Option { .. });
  let is_presence = matches!(shape, Shape::Presence { .. });
  let is_bool = matches!(shape, Shape::Bool);
  let is_vec = matches!(shape, Shape::Vec { .. });
  let is_map = matches!(shape, Shape::Map { .. });
  let is_set = matches!(shape, Shape::Set { .. });

  let can_clear = is_option
    || is_presence
    || is_vec
    || is_map
    || is_set
    || is_bool
    || is_default
    || rust_type.mentions_param();

  let mut enabled = Vec::new();
  for &family in Family::ALL_WORDS {
    let on = match family {
      Family::Get | Family::Into => true,
      Family::Mut => accessors.has(Accessor::Mut),
      Family::Ref => accessors.has(Accessor::Ref),
      Family::RefMut => accessors.has(Accessor::RefMut),
      Family::Set => accessors.has(Accessor::Set),
      Family::With => needed.with || accessors.has(Accessor::With),
      Family::Update => accessors.has(Accessor::Update),
      Family::Clear => can_clear && accessors.has(Accessor::Clear),
      Family::Without => can_clear && accessors.has(Accessor::Without),
      Family::Take => can_clear && accessors.has(Accessor::Take),
      Family::MaybeSet => (is_option || is_presence) && accessors.has(Accessor::MaybeSet),
      Family::MaybeWith => {
        needed.maybe_with || ((is_option || is_presence) && accessors.has(Accessor::MaybeWith))
      }
      Family::Toggle => is_bool && accessors.has(Accessor::Toggle),
      Family::SetIf => is_bool && accessors.has(Accessor::SetIf),
      Family::WithIf => is_bool && accessors.has(Accessor::WithIf),
      _ => false,
    };
    if on {
      enabled.push((family, family_const(rust_type, family, is_copy, is_option)));
    }
  }

  match shape {
    Shape::Vec { .. } if accessors.has(Accessor::Vec) => {
      for key in VecKey::ALL {
        if key.needs_singular() && singular.is_none() {
          continue;
        }
        enabled.push((Family::Vec(key), false));
      }
    }
    Shape::Map { .. } if accessors.has(Accessor::Map) => {
      for &row in MapRow::ALL {
        if row.needs_singular() && singular.is_none() {
          continue;
        }
        enabled.push((Family::Map(row), false));
      }
    }
    Shape::Set { .. } if accessors.has(Accessor::Members) => {
      for &row in SetRow::ALL {
        if row.needs_singular() && singular.is_none() {
          continue;
        }
        enabled.push((Family::Members(row), false));
      }
    }
    _ => {}
  }
  let mut skipped = by_shape(shape);
  skipped.retain(|&family| !enabled.iter().any(|&(on, _)| on == family));

  let kept_singular = if is_vec || is_map || is_set {
    singular.cloned()
  } else {
    None
  };

  FieldPlan {
    enabled,
    skipped,
    singular: kept_singular,
    default_fn: false,
    default_const: false,
  }
}

/// Whether `family` is `const` on a field of `rust_type`.
fn family_const(rust_type: &RustType, family: Family, is_copy: bool, is_option: bool) -> bool {
  match family {
    Family::Get => rust_type.view(Role::Get).is_const(),
    Family::Mut => rust_type.view(Role::Mut).is_const(),
    Family::Ref => rust_type.view(Role::Ref).is_const(),
    Family::RefMut => rust_type.view(Role::RefMut).is_const(),
    Family::Set
    | Family::With
    | Family::MaybeSet
    | Family::MaybeWith
    | Family::Toggle
    | Family::SetIf
    | Family::WithIf => is_copy,
    // Any other shape clears through `Default`, which no `const fn` calls.
    Family::Clear | Family::Without => is_option && is_copy,
    _ => false,
  }
}

/// Stage 10's finalized method plans for every emitted struct field and enum variant.
pub(crate) struct Claims {
  fields: BTreeMap<MemberId, FieldPlan>,
  variants: BTreeMap<MemberId, VariantPlan>,
  /// For each definition and each field's arguments, where in the schema what each method name was given
  /// to stands. An interface's are its value enum's.
  methods: BTreeMap<(Whose, u32), BTreeMap<String, Location>>,
  /// The variants of each interface's value enum, in the implementors' order.
  values: BTreeMap<(DefId, u32), Vec<VariantPlan>>,
  /// The variant of each member of a union.
  unions: BTreeMap<TypeExprId, VariantPlan>,
}

/// A field planned before Stage 10 claims run on its struct.
struct PlannedField {
  member_id: MemberId,
  stem: String,
  singular: Option<String>,
  needed: Needed,
  plan: FieldPlan,
}

/// A dropped needed family whose stand-in is resolved after every planned family and default has
/// claimed its name.
struct PendingStandIn {
  index: usize,
  dropped_name: String,
  winner: String,
  winner_at: Option<Location>,
  stand_in: Family,
}

/// The stand-in family for a dropped needed method, or `None` when the dropped family is not
/// needed.
const fn stand_in_of(family: Family, needed: Needed) -> Option<Family> {
  match family {
    Family::Get => Some(Family::Ref),
    Family::With if needed.with => Some(Family::Set),
    Family::MaybeWith if needed.maybe_with => Some(Family::MaybeSet),
    _ => None,
  }
}

/// Whether `default_<stem>` of `planned[index]` will already be in `claimed` when `claim_default`
/// runs for `planned[index]`, leaving `plan.default_fn` false so serde writes `__default_<stem>`.
fn default_fn_name_is_taken(planned: &[PlannedField], index: usize) -> bool {
  let target = methods::default_fn_name(&planned[index].stem);
  let getter_takes = planned.iter().any(|field| {
    field.plan.has(Family::Get)
      && methods::field_method_name(&field.stem, Family::Get, field.singular.as_deref()).as_deref()
        == Some(target.as_str())
  });
  if getter_takes {
    return true;
  }
  planned[..=index].iter().any(|field| {
    field.plan.enabled.iter().any(|&(family, _)| {
      family != Family::Get
        && methods::field_method_name(&field.stem, family, field.singular.as_deref()).as_deref()
          == Some(target.as_str())
    })
  })
}

/// The method names one item has given away, each with where what it was given to stands, `None` for
/// a method of the item itself, and what a report calls the claim.
type Claimed = BTreeMap<String, (Option<Location>, String)>;

impl Claims {
  /// An empty table, before Stage 10 runs.
  pub(crate) fn empty() -> Self {
    Self {
      fields: BTreeMap::new(),
      variants: BTreeMap::new(),
      methods: BTreeMap::new(),
      values: BTreeMap::new(),
      unions: BTreeMap::new(),
    }
  }

  /// Stage 10: judges `@rust(item:)` applicability, plans every field and variant, and resolves
  /// intra-item method-name collisions in claim order.
  pub(crate) fn build<G: Generator + ?Sized>(
    cx: &mut Cx<'_>,
    tables: &Tables,
    options: &CodegenOptions,
    reports: &Reports,
    generator: &G,
  ) -> Self {
    let model = cx.model();
    let mut claims = Self::empty();

    for def_id in model.defs() {
      let disposition = tables.disposition(def_id);
      let def = model.def(def_id);
      let members = tables.outline().members(def_id);
      match disposition {
        Disposition::Emit(Kind::Object) => {
          let mut gen_cx = GenCx::new(cx, tables, options, Some(def.module()), reports);
          claims.claim_struct(&mut gen_cx, generator, Whose::Def(def_id), members);
        }
        Disposition::Emit(Kind::InputObject { one_of }) => {
          let mut gen_cx = GenCx::new(cx, tables, options, Some(def.module()), reports);
          if one_of {
            claims.claim_one_of(&mut gen_cx, def_id, members);
          } else {
            claims.claim_struct(&mut gen_cx, generator, Whose::Def(def_id), members);
          }
        }
        Disposition::Emit(Kind::Enum) => {
          let mut gen_cx = GenCx::new(cx, tables, options, Some(def.module()), reports);
          claims.claim_unit_enum(&mut gen_cx, def_id, members);
        }
        Disposition::Emit(Kind::Interface) => {
          let mut gen_cx = GenCx::new(cx, tables, options, Some(def.module()), reports);
          for (at, instance) in tables.interfaces().enums(def_id) {
            claims.claim_value(&mut gen_cx, (def_id, at), &instance.implementors);
          }
        }
        Disposition::Emit(Kind::Union) => {
          let mut gen_cx = GenCx::new(cx, tables, options, Some(def.module()), reports);
          claims.claim_union(&mut gen_cx, def);
        }
        _ => {}
      }
      for &field in tables.outline().arguments(def_id) {
        let mut gen_cx = GenCx::new(cx, tables, options, Some(def.module()), reports);
        let arguments = tables.outline().arguments_of(field);
        claims.claim_struct(&mut gen_cx, generator, Whose::Arguments(field), arguments);
      }
    }

    claims
  }

  /// Finalized [`FieldPlan`] for struct field `member`, or `None` when not planned.
  pub(crate) fn plan(&self, member: MemberId) -> Option<&FieldPlan> {
    self.fields.get(&member)
  }

  /// Finalized [`VariantPlan`] for enum variant `member`, or `None` when not planned.
  pub(crate) fn variant(&self, member: MemberId) -> Option<&VariantPlan> {
    self.variants.get(&member)
  }

  /// Where what the method `name` of `whose` item was given to stands, or `None` when it is the item's
  /// own. A value enum's is by the instance it is of, and `at` is 0 for every other item.
  pub(crate) fn method_at(&self, whose: Whose, at: u32, name: &str) -> Option<Location> {
    self.methods.get(&(whose, at))?.get(name).copied()
  }

  /// The variants of the value enum of the instance `at` of the interface `def`, in the implementors'
  /// order.
  pub(crate) fn value_variants(&self, def: DefId, at: u32) -> &[VariantPlan] {
    self.values.get(&(def, at)).map_or(&[], Vec::as_slice)
  }

  /// The variant of `member`, a union's. One whose name is an earlier one's too has every method that
  /// is asked for: only a hook's own name for it can stand.
  pub(crate) fn union_variant(&self, member: TypeExprId) -> Option<&VariantPlan> {
    self.unions.get(&member)
  }

  /// Records what `claimed`, that of `whose` item at `at`, gave to parts of the schema.
  fn record(&mut self, whose: Whose, at: u32, claimed: Claimed) {
    let methods = claimed
      .into_iter()
      .filter_map(|(name, (at, _))| Some((name, at?)))
      .collect();
    self.methods.insert((whose, at), methods);
  }

  /// Claims method names for `whose` struct (`new`, then getters, then remaining families, then
  /// stand-ins for dropped needed families).
  fn claim_struct<G: Generator + ?Sized>(
    &mut self,
    cx: &mut GenCx<'_, '_>,
    generator: &G,
    whose: Whose,
    members: &[MemberId],
  ) {
    let model = cx.model();
    let accessors = accessors(cx, whose.owner(model));
    let mut planned: Vec<PlannedField> = Vec::with_capacity(members.len());

    for &member_id in members {
      let member = model.member(member_id);
      let Some(rust_type) = cx.tables().field_type(member_id) else {
        continue;
      };
      let admits_item = matches!(
        rust_type.shape(),
        Shape::Vec { .. } | Shape::Map { .. } | Shape::Set { .. }
      );
      if let Some(item_at) = cx.tables().rust_attrs().item_location(member_id)
        && !admits_item
      {
        report_item_misuse(cx, item_at);
      }

      let Some(ident) = cx.tables().member_name(member_id).cloned() else {
        continue;
      };
      let singular = if admits_item {
        cx.in_hook(|cx| generator.singular(cx, member))
      } else {
        None
      };
      let needed = Needed::of(model, rust_type, cx.tables().ctors().start(member_id));
      let field_plan = plan(rust_type, singular.as_ref(), accessors, needed);
      let stem = methods::field_stem(&ident);
      let singular_str = field_plan.singular().map(|s| s.unraw().to_string());
      planned.push(PlannedField {
        member_id,
        stem,
        singular: singular_str,
        needed,
        plan: field_plan,
      });
    }

    let mut claimed = Claimed::new();
    // Phase 1: the item's own methods: `new`, and the functions serde's derive calls for a missing
    // field that has a default, of a struct that holds what a client writes.
    claimed.insert(
      String::from("new"),
      (None, String::from("the constructor `new`")),
    );
    if whose.is_input(model)
      && crate::kinds::serde::switched(cx.options()).is_some_and(|serde| serde.deserialize())
    {
      let schema_defaults = cx.options().schema_defaults();
      let ctors = cx.tables().ctors();
      for (index, field) in planned.iter().enumerate() {
        if !matches!(
          ctors.start(field.member_id),
          Some(Start::Rust | Start::Schema(_))
        ) {
          continue;
        }
        if schema_defaults && !default_fn_name_is_taken(&planned, index) {
          continue;
        }
        let member = model.member(field.member_id);
        let claim = format!("serde's default of {} `{}`", noun(member), member.name());
        claimed.insert(
          format!("__default_{}", field.stem),
          (Some(member.location()), claim),
        );
      }
    }

    // Phase 2: each field's getter, in member order.
    let mut pending: Vec<PendingStandIn> = Vec::new();
    for (index, field) in planned.iter_mut().enumerate() {
      if !field.plan.has(Family::Get) {
        continue;
      }
      let Some(name) =
        methods::field_method_name(&field.stem, Family::Get, field.singular.as_deref())
      else {
        continue;
      };
      let member = model.member(field.member_id);
      if let Some((winner_at, winner)) = claimed.get(&name) {
        field.plan.drop_family(Family::Get);
        pending.push(PendingStandIn {
          index,
          dropped_name: name,
          winner: winner.clone(),
          winner_at: *winner_at,
          stand_in: Family::Ref,
        });
      } else {
        let claim = format!("the getter of {} `{}`", noun(member), member.name());
        claimed.insert(name, (Some(member.location()), claim));
      }
    }

    // Phase 3: remaining families, field by field in member order, in claim order.
    for (index, field) in planned.iter_mut().enumerate() {
      let member = model.member(field.member_id);
      let candidates: Vec<Family> = field
        .plan
        .enabled
        .iter()
        .map(|&(family, _)| family)
        .filter(|&family| family != Family::Get)
        .collect();
      for family in candidates {
        let Some(name) = methods::field_method_name(&field.stem, family, field.singular.as_deref())
        else {
          continue;
        };
        if let Some((winner_at, winner)) = claimed.get(&name) {
          field.plan.drop_family(family);
          if let Some(stand_in) = stand_in_of(family, field.needed) {
            pending.push(PendingStandIn {
              index,
              dropped_name: name,
              winner: winner.clone(),
              winner_at: *winner_at,
              stand_in,
            });
          } else {
            report_method_dropped(cx, member.location(), &name, winner);
          }
        } else {
          let claim = format!("`{name}` of {} `{}`", noun(member), member.name());
          claimed.insert(name, (Some(member.location()), claim));
        }
      }
      claim_default(
        cx,
        &mut claimed,
        field.member_id,
        &field.stem,
        &mut field.plan,
      );
    }

    // Phase 4: stand-ins for dropped needed families, claimed after every family written anyway so
    // no stand-in steals a name from a needed or requested method.
    for drop in pending {
      let field = &mut planned[drop.index];
      let member = model.member(field.member_id);
      let Some(stand_in_name) =
        methods::field_method_name(&field.stem, drop.stand_in, field.singular.as_deref())
      else {
        continue;
      };
      if field.plan.has(drop.stand_in) {
        report_method_dropped_with_stand_in(
          cx,
          member.location(),
          &drop.dropped_name,
          &drop.winner,
          &stand_in_name,
        );
        continue;
      }
      if let Some((stand_in_at, stand_in_winner)) = claimed.get(&stand_in_name) {
        report_needed_method_blocked(
          cx,
          member,
          &drop,
          &stand_in_name,
          stand_in_winner,
          *stand_in_at,
        );
      } else {
        let Some(rust_type) = cx.tables().field_type(field.member_id) else {
          continue;
        };
        let is_copy = rust_type.is_copy();
        let is_option = matches!(rust_type.shape(), Shape::Option { .. });
        let is_const = family_const(rust_type, drop.stand_in, is_copy, is_option);
        field.plan.enable_family(drop.stand_in, is_const);
        let claim = format!("`{stand_in_name}` of {} `{}`", noun(member), member.name());
        claimed.insert(stand_in_name.clone(), (Some(member.location()), claim));
        report_method_dropped_with_stand_in(
          cx,
          member.location(),
          &drop.dropped_name,
          &drop.winner,
          &stand_in_name,
        );
      }
    }

    for field in planned {
      self.fields.insert(field.member_id, field.plan);
    }
    self.record(whose, 0, claimed);
  }

  /// Claims method names for a unit enum (`as_str`, then each variant's `is_` predicate).
  fn claim_unit_enum(&mut self, cx: &mut GenCx<'_, '_>, def_id: DefId, members: &[MemberId]) {
    let model = cx.model();
    let mut claimed = Claimed::new();
    claimed.insert(
      String::from("as_str"),
      (None, String::from("the enum's `as_str`")),
    );
    if cx.options().display() {
      claimed.insert(
        String::from("try_from_str"),
        (None, String::from("the enum's `try_from_str`")),
      );
    }

    for &member_id in members {
      let Some(ident) = cx.tables().variant_name(member_id).cloned() else {
        continue;
      };
      let stem = methods::variant_stem(&ident);
      let name = methods::variant_is_name(&stem);
      let member = model.member(member_id);
      let mut plan = VariantPlan {
        unwrap: false,
        try_unwrap: false,
        skipped: Vec::new(),
      };
      if let Some((_, winner)) = claimed.get(&name) {
        plan.drop_family(VariantFamily::Is);
        report_method_dropped(cx, member.location(), &name, winner);
      } else {
        let claim = format!("the predicate of variant `{}`", member.name());
        claimed.insert(name, (Some(member.location()), claim));
      }
      self.variants.insert(member_id, plan);
    }
    self.record(Whose::Def(def_id), 0, claimed);
  }

  /// Claims method names for a `@oneOf` value enum.
  fn claim_one_of(&mut self, cx: &mut GenCx<'_, '_>, def_id: DefId, members: &[MemberId]) {
    let model = cx.model();
    let mut variants = Vec::with_capacity(members.len());
    for &member_id in members {
      if let Some(item_at) = cx.tables().rust_attrs().item_location(member_id) {
        report_item_misuse(cx, item_at);
      }
      let Some(ident) = cx.tables().variant_name(member_id).cloned() else {
        continue;
      };
      let member = model.member(member_id);
      variants.push((member_id, (member.location(), member.name(), ident)));
    }
    let (ids, variants): (Vec<MemberId>, Vec<_>) = variants.into_iter().unzip();
    let plans = self.claim_variants(cx, (def_id, 0), &variants);
    self.variants.extend(ids.into_iter().zip(plans));
  }

  /// Claims method names for the value enum `of`, an interface's at one of its instances, whose variants
  /// stand at the entries of `implementors`.
  fn claim_value(
    &mut self,
    cx: &mut GenCx<'_, '_>,
    of: (DefId, u32),
    implementors: &[(DefId, TypeExprId)],
  ) {
    let (model, tables) = (cx.model(), cx.tables());
    let variants: Option<Vec<_>> = implementors
      .iter()
      .zip(tables.names().value_variants(of.0, of.1))
      .map(|(&(object, entry), ident)| {
        let at = model.type_expr(entry).location();
        Some((at, model.def(object).name(), ident.clone()?))
      })
      .collect();
    // One with no name was reported.
    if let Some(variants) = variants {
      let plans = self.claim_variants(cx, of, &variants);
      self.values.insert(of, plans);
    }
  }

  /// Claims method names for the enum of the union `def`. A variant whose name an earlier one has
  /// claims nothing: the finished enum is judged for that, once a hook may have renamed one.
  fn claim_union(&mut self, cx: &mut GenCx<'_, '_>, def: Def<'_>) {
    let (model, tables) = (cx.model(), cx.tables());
    let mut taken = BTreeSet::new();
    let named: Vec<(TypeExprId, String, &Ident)> = def
      .union_members()
      .iter()
      .filter_map(|&member| {
        let ident = tables.names().union_variant(member)?;
        let name = ident.unraw().to_string();
        taken.insert(name.clone()).then_some((member, name, ident))
      })
      .collect();
    let variants: Vec<(Location, &str, Ident)> = named
      .iter()
      .map(|&(member, ref name, ident)| {
        let at = model.type_expr(member).location();
        (at, name.as_str(), ident.clone())
      })
      .collect();
    let unclaimed = VariantPlan::asked(accessors(cx, def.id()));
    let members = def.union_members().iter();
    self
      .unions
      .extend(members.map(|&member| (member, unclaimed.clone())));
    let plans = self.claim_variants(cx, (def.id(), 0), &variants);
    let members = named.iter().map(|&(member, ..)| member);
    self.unions.extend(members.zip(plans));
  }

  /// Claims the method names of the value enum of the definition `of.0`, at its instance `of.1`: the `is_` predicates of `variants`, then
  /// `unwrap` and `try_unwrap` variant by variant. Each variant is where it stands in the schema, its
  /// name there, and its Rust name.
  fn claim_variants(
    &mut self,
    cx: &mut GenCx<'_, '_>,
    of: (DefId, u32),
    variants: &[(Location, &str, Ident)],
  ) -> Vec<VariantPlan> {
    let mut plans = vec![VariantPlan::asked(accessors(cx, of.0)); variants.len()];
    let mut claimed = Claimed::new();

    // `is_` predicates in variant order.
    for ((at, variant, ident), plan) in variants.iter().zip(&mut plans) {
      let name = methods::variant_is_name(&methods::variant_stem(ident));
      if let Some((_, winner)) = claimed.get(&name) {
        plan.drop_family(VariantFamily::Is);
        report_method_dropped(cx, *at, &name, winner);
      } else {
        let claim = format!("the predicate of variant `{variant}`");
        claimed.insert(name, (Some(*at), claim));
      }
    }

    // `unwrap` and `try_unwrap` variant by variant.
    for ((at, variant, ident), plan) in variants.iter().zip(&mut plans) {
      let stem = methods::variant_stem(ident);
      for (on, family, triple) in [
        (
          plan.unwrap,
          VariantFamily::Unwrap,
          methods::variant_unwrap_names(&stem),
        ),
        (
          plan.try_unwrap,
          VariantFamily::TryUnwrap,
          methods::variant_try_unwrap_names(&stem),
        ),
      ] {
        if !on {
          continue;
        }
        if let Some((conflict_name, winner)) = triple
          .iter()
          .find_map(|name| claimed.get(name).map(|(_, winner)| (name, winner.clone())))
        {
          plan.drop_family(family);
          report_method_dropped(cx, *at, conflict_name, &winner);
        } else {
          for name in triple {
            let claim = format!("`{name}` of variant `{variant}`");
            claimed.insert(name, (Some(*at), claim));
          }
        }
      }
    }
    self.record(Whose::Def(of.0), of.1, claimed);
    plans
  }
}

/// The families asked for on the items of `def`: by its own `@rust(accessors:)`, or by the options.
fn accessors(cx: &GenCx<'_, '_>, def: DefId) -> Accessors {
  let own = cx.tables().rust_attrs().accessors(def);
  own.unwrap_or(cx.options().accessor_set())
}

/// Claims the names of the function and the constant of `member`'s default, after its families,
/// when the options ask for them and `new` starts the field at a default: the schema's, or
/// `@rust(default:)`'s, which is never `const` and has no constant. A constant and a method of one
/// name are a duplicate definition, so both are claimed among the methods.
///
/// Whether the schema's default is `const` is known once it is lowered, which reads these claims: its
/// constant's name is claimed for each.
fn claim_default(
  cx: &mut GenCx<'_, '_>,
  claimed: &mut Claimed,
  member: MemberId,
  stem: &str,
  plan: &mut FieldPlan,
) {
  if !cx.options().schema_defaults() {
    return;
  }
  let schema = match cx.tables().ctors().start(member) {
    Some(Start::Schema(_)) => true,
    Some(Start::Rust) => false,
    _ => return,
  };
  let member = cx.model().member(member);
  let mut claim = |name: String, what: &str| {
    if let Some((_, winner)) = claimed.get(&name) {
      report_method_dropped(cx, member.location(), &name, winner);
      return false;
    }
    let claim = format!("the default {what} of {} `{}`", noun(member), member.name());
    claimed.insert(name, (Some(member.location()), claim));
    true
  };
  plan.default_fn = claim(methods::default_fn_name(stem), "function");
  if schema {
    plan.default_const = claim(methods::default_const_name(stem), "constant");
  }
}

/// What a message calls `member`, a field, an input field or a field's argument.
fn noun(member: Member<'_>) -> &'static str {
  if member.parent().is_some() {
    "argument"
  } else {
    "field"
  }
}

/// Reports `morandi::codegen::method-dropped` (warning) at `at`.
pub(crate) fn report_method_dropped(
  cx: &mut GenCx<'_, '_>,
  at: Location,
  name: &str,
  winner: &str,
) {
  let kind = DiagnosticKind::MethodDropped;
  cx.report(
    Diagnostic::builder(kind.code(), at)
      .severity(kind.severity())
      .message(format!(
        "method `{name}` was dropped because {winner} already claimed that name"
      ))
      .help("rename the field or variant with `@rust(name: \"…\")` to keep this method")
      .build(),
  );
}

/// Reports `morandi::codegen::method-dropped` (warning) at `at`, naming the stand-in written in its
/// place.
fn report_method_dropped_with_stand_in(
  cx: &mut GenCx<'_, '_>,
  at: Location,
  name: &str,
  winner: &str,
  stand_in: &str,
) {
  let kind = DiagnosticKind::MethodDropped;
  cx.report(
    Diagnostic::builder(kind.code(), at)
      .severity(kind.severity())
      .message(format!(
        "method `{name}` was dropped because {winner} already claimed that name; `{stand_in}` is \
         written in its place"
      ))
      .help("rename the field or variant with `@rust(name: \"…\")` to keep this method")
      .build(),
  );
}

/// Reports `morandi::codegen::name-collision` (error) at `member` when a needed method and its
/// stand-in are both already claimed.
fn report_needed_method_blocked(
  cx: &mut GenCx<'_, '_>,
  member: Member<'_>,
  drop: &PendingStandIn,
  stand_in_name: &str,
  stand_in_winner: &str,
  stand_in_at: Option<Location>,
) {
  let kind = DiagnosticKind::NameCollision;
  let mut builder = Diagnostic::builder(kind.code(), member.location())
    .severity(kind.severity())
    .message(format!(
      "method `{}` of {} `{}` was dropped because {} already claimed that name, and its stand-in \
       `{stand_in_name}` was claimed by {stand_in_winner}",
      drop.dropped_name,
      noun(member),
      member.name(),
      drop.winner,
    ))
    .help(format!(
      "rename the {} with `@rust(name: \"…\")` so this method is not lost",
      noun(member)
    ));
  if let Some(at) = drop.winner_at {
    builder = builder.label(at, format!("`{}` claimed here", drop.dropped_name));
  }
  if let Some(at) = stand_in_at
    && Some(at) != drop.winner_at
  {
    builder = builder.label(at, format!("`{stand_in_name}` claimed here"));
  }
  cx.report(builder.build());
}

/// Reports `morandi::codegen::rust-misuse` for `@rust(item:)` on a field whose shape is not `Vec`,
/// `Map` or `Set`.
fn report_item_misuse(cx: &mut GenCx<'_, '_>, at: Location) {
  let kind = DiagnosticKind::RustMisuse;
  cx.report(
    Diagnostic::builder(kind.code(), at)
      .severity(kind.severity())
      .message("`@rust(item:)` applies only where the type is a non-null list, map or set")
      .help("remove `item`, or make the type a non-null list, map or set")
      .build(),
  );
}

#[cfg(test)]
mod tests;
