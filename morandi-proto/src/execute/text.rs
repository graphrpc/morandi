//! What is read off its parent, written as JSON where it stands.
//!
//! Such a field waits for nobody. So it is done when its object gets its fields, with all that is
//! below it, and not when its turn comes on the ready chain. What is written has no slot of its
//! own. An object of which every field is written is one [`State::Written`]. Members of an object
//! or a list that follow one another beside some that are not written are one [`State::Siblings`].
//!
//! # What cannot be written waits
//!
//! A field that is lent is not for this module, nor is one that cannot be read, nor a value that
//! may not stand where it does. It gets a slot, and so do the objects and lists that it stands in:
//! what was written of them is a `Siblings` before it, and what comes behind it is written as
//! before. So nothing is done twice for it.
//!
//! That is ahead of its turn. [`wake`](ExecState::wake) lets it go on when the turn of what it
//! stands in has come. So the driver is asked for the same fields in the same order as if it was
//! lent every one, and the same piece of code raises the same errors in the same order.
//!
//! # What does not fit is cut
//!
//! Where a ceiling has no room for something, all is taken back that was written since the object
//! or the list whose turn it is, with what it took: positions, metadata, visits, names, rows and
//! slots. So it is where a selection cannot be collected, for a condition in it that cannot be
//! read. Nothing more is written ahead in that execution, so this happens once: each field waits
//! for its turn and is read there, and one of them is refused, unless the answer was at the very
//! edge of the visits.
//!
//! A list is given up at its first element where the others cannot have room.
//!
//! # It is charged like the rest
//!
//! A field that is written is a position that is counted and has no slot: see
//! [`ExecState::positions`]. An answer without an error takes the same of every ceiling, whether
//! its fields are written or lent, but for a few visits: where a name stands in its hash bucket
//! hangs on the order in which the names came. A subtree that is written takes what it needs at
//! once, though, and not level by level in turn with others. So where an answer does not fit,
//! another field can be the one that is refused; and where a field fails and takes a written
//! subtree with it, that was charged whole.
//!
//! The text has a ceiling of its own,
//! [`Limits::max_written_bytes`](crate::Limits::max_written_bytes), which refuses no field. What
//! finds no room there keeps its value in a slot.

use core::{fmt, mem, ops::Range};
use std::{string::String, vec::Vec};

use morandi_compiler::schema::{PackedType, Schema};

use crate::{
  Leaf, Values,
  collect::VisitsMark,
  hold::{Hold, TOKEN},
  json::Json,
  response::{Entity, FlatRun, Key, NONE, Slot, State},
};

use super::{
  ExecState, Mark,
  plan::{Class, FieldSite, Site},
};

#[cfg(test)]
mod tests;

/// The room that the text begins with, which is enough for a small response.
const FIRST_BYTES: usize = 512;

/// The JSON that an execution has written.
///
/// Nothing depends on it, so where its ceiling or the allocator has no room for a piece it says so.
#[derive(Debug)]
pub(super) struct Text {
  /// Its capacity is within `cap`, so what has room in it is within the ceiling.
  json: String,
  cap: usize,
  /// Whether it had no room for a piece since this was asked last.
  was_full: bool,
}

/// There was no room in the text.
#[derive(Debug)]
pub(super) struct Full;

impl Text {
  /// An empty text that takes `cap` bytes, and two gibibytes at the most: so a place in it is a
  /// `u32` even if an allocator gave twice the room that it was asked for.
  pub(super) const fn new(cap: u32) -> Self {
    const MOST: u32 = u32::MAX / 2;
    Self {
      json: String::new(),
      cap: if cap < MOST { cap } else { MOST } as usize,
      was_full: false,
    }
  }

  /// Empties the text and keeps its room.
  pub(super) fn clear(&mut self) {
    self.json.clear();
  }

  #[inline]
  pub(super) fn as_str(&self) -> &str {
    &self.json
  }

  #[inline]
  pub(super) fn len(&self) -> usize {
    self.json.len()
  }

  /// Takes back what was written behind the first `len` bytes.
  #[inline]
  pub(super) fn truncate(&mut self, len: usize) {
    self.json.truncate(len);
  }

  #[cfg(test)]
  pub(super) fn capacity(&self) -> usize {
    self.json.capacity()
  }

  /// What was written behind the first `start` bytes.
  #[inline]
  fn since(&self, start: usize) -> FlatRun {
    FlatRun {
      start: start as u32,
      len: (self.json.len() - start) as u32,
    }
  }

  #[inline]
  fn reserve(&mut self, more: usize) -> Result<(), Full> {
    if more <= self.json.capacity() - self.json.len() {
      return Ok(());
    }
    self.grow(more)
  }

  #[cold]
  #[inline(never)]
  fn grow(&mut self, more: usize) -> Result<(), Full> {
    let len = self.json.len();
    let least = len.saturating_add(more);
    let wanted = least.max(2 * len).max(FIRST_BYTES).min(self.cap);
    if least > self.cap || self.json.try_reserve_exact(wanted - len).is_err() {
      self.was_full = true;
      return Err(Full);
    }
    Ok(())
  }

  #[inline]
  fn push(&mut self, piece: &str) -> Result<(), Full> {
    self.reserve(piece.len())?;
    self.json.push_str(piece);
    Ok(())
  }

  /// Writes a name of GraphQL, which has nothing to escape, as a string.
  fn push_name(&mut self, name: &str) -> Result<(), Full> {
    self.push("\"")?;
    self.push(name)?;
    self.push("\"")
  }

  /// Writes the key of a member and what stands before it: `{"id":`, and `,"id":` behind another
  /// member.
  #[inline]
  fn push_key(&mut self, is_first: bool, key: &str) -> Result<(), Full> {
    self.push(if is_first { "{\"" } else { ",\"" })?;
    self.push(key)?;
    self.push("\":")
  }
}

impl fmt::Write for Text {
  #[inline]
  fn write_str(&mut self, piece: &str) -> fmt::Result {
    self.push(piece).map_err(|Full| fmt::Error)
  }
}

/// What draft §6.4.3 makes of a leaf that was read.
enum Completed<V> {
  Null,
  Leaf(V),
  /// Nothing that may stand there.
  Unfit,
}

/// A member that is to be written, of the innermost.
struct Member {
  site: FieldSite,
  ty: PackedType,
  /// Where it begins in the text.
  from: u32,
  /// Whether the text had room for what stands before its value.
  has_room: bool,
}

/// What came of a member that was to be written.
enum Begun<V> {
  /// It is written.
  Whole,
  /// It is an object or a list, and the innermost now.
  Unfinished,
  /// It is this, and the text has no room for it.
  Apart(State<V>),
  /// It may not stand there. The value is there but for a leaf's, which its coercion has consumed.
  Unfit(Option<V>),
}

/// A ceiling has no room for something, or a selection cannot be collected.
struct Refused;

/// Members of an object or a list that follow one another in the text, up to its end.
#[derive(Clone, Copy)]
struct Run {
  /// Where the first begins, behind the bracket or the comma that stands before it.
  start: u32,
  /// The number of the first: of its site, or of the element.
  first: u32,
}

/// What an object or a list has of the response.
struct Place {
  /// [`NONE`] as long as all of it is text.
  slot: u32,
  /// The site and the type of its elements, for a list.
  items: Option<(FieldSite, PackedType)>,
  /// What was written of it last.
  run: Option<Run>,
  /// How many of its fields have to be asked for, or read once more, with its value.
  pending: u32,
}

impl Place {
  const fn new(slot: u32, items: Option<(FieldSite, PackedType)>) -> Self {
    Self {
      slot,
      items,
      run: None,
      pending: 0,
    }
  }

  /// Notes that the member `number` is written, from `from` on.
  #[inline]
  fn join(&mut self, from: u32, number: u32) {
    self.run.get_or_insert(Run {
      start: from + 1,
      first: number,
    });
  }
}

/// An object or a list of which some members are to come.
pub(super) struct Unfinished<V> {
  value: V,
  /// What comes next, and where that ends: the numbers of an object's fields, or of a list's
  /// elements.
  next: u32,
  end: u32,
  /// Where it begins in the text, with its key and what stands before that.
  from: u32,
  place: Place,
}

/// The object or the list whose turn it is, and what is unfinished in it.
struct Work<'w, V> {
  /// It has a slot.
  first: Unfinished<V>,
  /// Each stands in the one before it. They are a stack of their own, for fragments nest as deep as
  /// a document likes.
  inner: &'w mut Vec<Unfinished<V>>,
}

impl<V> Work<'_, V> {
  /// The innermost.
  #[inline]
  fn top(&mut self) -> &mut Unfinished<V> {
    self.inner.last_mut().unwrap_or(&mut self.first)
  }
}

impl<'h, S, V, H> ExecState<'h, S, V, H>
where
  S: AsRef<[u8]> + 'h,
  V: Values,
  H: Hold<'h, S>,
{
  /// [`place`](Self::place) for an object that something is read off, and whose turn it is.
  pub(super) fn fill<'r>(&mut self, holder: &'r H, ctx: &mut V, slot: u32, collected: u32)
  where
    'h: 'r,
  {
    let FlatRun { start, len } = self.plan.collected(collected).fields;
    let state = &mut self.slots[slot as usize].state;
    let State::Object { value, .. } = mem::replace(state, State::Expanded) else {
      unreachable!("an object holds its value until it has its fields");
    };
    match self.write(holder, ctx, slot, None, value, start..start + len) {
      Ok(()) => self.wake_fields(holder, ctx, slot),
      Err(value) => {
        self.slots[slot as usize].state = State::Object { value, pending: 0 };
        self.place(slot, collected, Entity::Schema);
      }
    }
  }

  /// Completes the elements of `list` that have the numbers `members`, and are of the type `item`.
  /// It is the list's turn, and `slot` is its. Where a ceiling has no room for them it comes back,
  /// and nothing is left of any.
  pub(super) fn fill_list<'r>(
    &mut self,
    holder: &'r H,
    ctx: &mut V,
    slot: u32,
    item: PackedType,
    list: V::Value,
    members: Range<u32>,
  ) -> Result<(), V::Value>
  where
    'h: 'r,
  {
    let &Slot {
      site, last_child, ..
    } = &self.slots[slot as usize];
    self.write(holder, ctx, slot, Some((site, item)), list, members)?;
    // `NONE` is no slot.
    let first = match self.slots.get(last_child as usize) {
      Some(last) => last.next_sibling,
      None => self.slots[slot as usize].first_child,
    };
    self.wake_items(holder, ctx, item, first);
    Ok(())
  }

  /// Lets go on what waits in the object or the list at `slot`, which got its slot ahead of its
  /// turn and has it now. `ty` is its type.
  pub(super) fn wake<'r>(&mut self, holder: &'r H, ctx: &mut V, slot: u32, ty: PackedType)
  where
    'h: 'r,
  {
    match ty.nullable().list_item() {
      Some(item) => {
        let first = self.slots[slot as usize].first_child;
        self.wake_items(holder, ctx, item, first);
      }
      None => self.wake_fields(holder, ctx, slot),
    }
  }

  /// The fields of an object wait on the ready chain, those that are lent and those that something
  /// waits in.
  fn wake_fields<'r>(&mut self, holder: &'r H, ctx: &mut V, object: u32)
  where
    'h: 'r,
  {
    let mut has_meta = false;
    let mut field = self.slots[object as usize].first_child;
    while field != NONE {
      match self.slots[field as usize].state {
        State::Ready | State::List | State::Object { .. } | State::Expanded => self.enqueue(field),
        State::MetaField(_) => has_meta = true,
        _ => {}
      }
      field = self.slots[field as usize].next_sibling;
    }
    if has_meta && let Some(query) = self.query_root {
      self.introspect(holder, ctx, object, query);
    }
  }

  /// The elements of a list have their turn with it, from `first` on, one after the other.
  ///
  /// Where one fails and the list is nulled, the others are nulled with it, and nothing goes on in
  /// them.
  fn wake_items<'r>(&mut self, holder: &'r H, ctx: &mut V, item: PackedType, first: u32)
  where
    'h: 'r,
  {
    let mut element = first;
    while element != NONE {
      let Slot {
        state,
        next_sibling,
        ..
      } = &mut self.slots[element as usize];
      let next = *next_sibling;
      match state {
        State::List | State::Object { .. } | State::Expanded => {
          self.wake(holder, ctx, element, item);
        }
        State::Late(_) => {
          let State::Late(value) = mem::replace(state, State::Ready) else {
            unreachable!("it is one");
          };
          self.complete(holder, ctx, element, item, value);
        }
        _ => {}
      }
      element = next;
    }
  }

  /// Writes the `members` of the object or the list at `slot`, which is `value`, and gives slots to
  /// what cannot be written. `items` is for a list, as in [`Place`].
  ///
  /// Where a ceiling has no room for them, nothing is left of any, and the value comes back.
  fn write<'r>(
    &mut self,
    holder: &'r H,
    ctx: &mut V,
    slot: u32,
    items: Option<(FieldSite, PackedType)>,
    value: V::Value,
    members: Range<u32>,
  ) -> Result<(), V::Value>
  where
    'h: 'r,
  {
    let (mark, visits) = (self.mark(slot), self.visits.mark());
    self.conditions.note();
    // The state lends its room for this alone.
    let mut unfinished = mem::take(&mut self.unfinished);
    let mut work = Work {
      first: Unfinished {
        value,
        next: members.start,
        end: members.end,
        from: NONE,
        place: Place::new(slot, items),
      },
      inner: &mut unfinished,
    };
    let done = self.finish(holder, ctx, &mut work);
    let first = work.first;
    unfinished.clear();
    self.unfinished = unfinished;
    if let Err(Refused) = done {
      self.cut(slot, mark, visits);
      self.is_full = true;
      return Err(first.value);
    }
    self.conditions.forget();
    self.leave(first);
    Ok(())
  }

  /// Does all that is left of `work`, the innermost first.
  fn finish<'r>(
    &mut self,
    holder: &'r H,
    ctx: &mut V,
    work: &mut Work<'_, V::Value>,
  ) -> Result<(), Refused>
  where
    'h: 'r,
  {
    let schema = H::get(holder.schema(TOKEN), TOKEN);
    let mut top = work.top();
    loop {
      if top.next == top.end {
        let Some(ended) = work.inner.pop() else {
          return Ok(());
        };
        self.close(work, ended);
        top = work.top();
        continue;
      }
      let number = top.next;
      top.next += 1;
      let from = self.text.len() as u32;
      let is_first = top.place.run.is_none();
      // What stands there, or the state of the slot that it gets.
      let member = if let Some((site, ty)) = top.place.items {
        if self.remaining_slots() == 0 {
          return Err(Refused);
        }
        self.positions += 1;
        let element = ctx.list_item(&top.value, number as usize);
        let has_room = self.text.push(if is_first { "[" } else { "," }).is_ok();
        let member = Member {
          site,
          ty,
          from,
          has_room,
        };
        Ok((member, element))
      } else {
        let site = FieldSite::new(number);
        let &Site {
          row,
          ty,
          key,
          class,
          ..
        } = self.plan.site(site);
        match class {
          Class::Leaf | Class::TypeName(_) => {
            match self.write_member(schema, ctx, site, is_first, &top.value) {
              Ok(()) => {
                top.place.join(from, number);
                continue;
              }
              Err(state) => Err(state),
            }
          }
          Class::Read => match ctx.read(row, &top.value) {
            Some(value) => {
              let has_room = self.push_key(is_first, key).is_ok();
              let member = Member {
                site,
                ty,
                from,
                has_room,
              };
              Ok((member, value))
            }
            None => Err(State::Ready),
          },
          Class::Offered => Err(State::Ready),
          Class::Meta => Err(State::MetaField(Entity::Schema)),
        }
      };
      let apart = match member {
        Ok((member, value)) => {
          let begun = self.begin(holder, ctx, work, member, value)?;
          top = work.top();
          match begun {
            Begun::Whole => {
              top.place.join(from, number);
              continue;
            }
            Begun::Unfinished => continue,
            Begun::Apart(state) => state,
            Begun::Unfit(_) if top.place.items.is_none() => State::Ready,
            Begun::Unfit(Some(value)) => State::Late(value),
            Begun::Unfit(None) => State::Late(ctx.list_item(&top.value, number as usize)),
          }
        }
        Err(state) => state,
      };
      self.set_apart(work, from, number, apart);
      top = work.top();
    }
  }

  /// Gives the member `number` of the innermost a slot, and takes back what was written of it from
  /// `from` on.
  fn set_apart(
    &mut self,
    work: &mut Work<'_, V::Value>,
    from: u32,
    number: u32,
    state: State<V::Value>,
  ) {
    self.text.truncate(from as usize);
    self.give_slots(work);
    let place = &mut work.top().place;
    self.flush(place, from);
    place.pending += u32::from(matches!(state, State::Ready));
    self.append_member(place, number, state);
  }

  /// Gives a slot to everything in `work` that has none.
  fn give_slots(&mut self, work: &mut Work<'_, V::Value>) {
    let Work { first, inner } = work;
    let with_slot = inner.iter().rposition(|one| one.place.slot != NONE);
    for at in with_slot.map_or(0, |at| at + 1)..inner.len() {
      let (around, inner) = inner.split_at_mut(at);
      let parent = around.last_mut().unwrap_or(first);
      self.give_slot(parent, &mut inner[0]);
    }
  }

  /// Gives a slot to `child`, the member that `parent` has begun last.
  fn give_slot(&mut self, parent: &mut Unfinished<V::Value>, child: &mut Unfinished<V::Value>) {
    self.flush(&mut parent.place, child.from);
    let state = match child.place.items {
      Some(_) => State::List,
      None => State::Expanded,
    };
    child.place.slot = self.append_member(&parent.place, parent.next - 1, state);
  }

  /// Gives a slot to what was written of `place` last, which ends at `until`.
  fn flush(&mut self, place: &mut Place, until: u32) {
    if let Some(Run { start, first }) = place.run.take() {
      let len = until - start;
      self.append_member(place, first, State::Siblings(FlatRun { start, len }));
    }
  }

  /// Adds a slot for the member `number` of `place`.
  #[inline]
  fn append_member(&mut self, place: &Place, number: u32, state: State<V::Value>) -> u32 {
    let (key, site, ty) = match place.items {
      Some((site, ty)) => (Key::Index(number), site, ty),
      None => {
        let site = FieldSite::new(number);
        let &Site { key, ty, .. } = self.plan.site(site);
        (Key::Field(key), site, ty)
      }
    };
    self.append(place.slot, key, site, ty.is_non_null(), state)
  }

  /// Ends `ended`, which was the innermost of `work`. If all of it is text, it is written as a
  /// member of what it stands in.
  fn close(&mut self, work: &mut Work<'_, V::Value>, mut ended: Unfinished<V::Value>) {
    if ended.place.slot == NONE {
      let bracket = match ended.place.items {
        Some(_) => "]",
        None => "}",
      };
      if self.text.push(bracket).is_ok() {
        let top = work.top();
        top.place.join(ended.from, top.next - 1);
        return;
      }
      self.give_slots(work);
      self.give_slot(work.top(), &mut ended);
    }
    self.leave(ended);
  }

  /// Leaves what has ended to its slot: an object without a slot below it as JSON, and any other
  /// object with its value as long as a field waits that needs it.
  fn leave(&mut self, ended: Unfinished<V::Value>) {
    let Unfinished {
      value, mut place, ..
    } = ended;
    let slot = place.slot as usize;
    let is_whole = place.items.is_none() && self.slots[slot].first_child == NONE;
    if let Some(Run { start, .. }) = place.run
      && is_whole
      && self.text.push("}").is_ok()
    {
      let from = start as usize - 1;
      self.slots[slot].state = State::Written(self.text.since(from));
      return;
    }
    self.flush(&mut place, self.text.len() as u32);
    if place.pending > 0 {
      let pending = place.pending;
      self.slots[slot].state = State::Object { value, pending };
    }
  }

  /// Writes a leaf or a `__typename` with its key. Where it is not written, some of it may be, and
  /// the error is what its slot has to hold.
  fn write_member(
    &mut self,
    schema: &Schema,
    ctx: &mut V,
    site: FieldSite,
    is_first: bool,
    parent: &V::Value,
  ) -> Result<(), State<V::Value>> {
    let &Site {
      row,
      ty,
      key,
      class,
      ..
    } = self.plan.site(site);
    if let Class::TypeName(name) = class {
      let written = self.push_key(is_first, key);
      let written = written.and_then(|()| self.text.push_name(self.interner.get(name)));
      return written.map_err(|Full| State::TypeName(name));
    }
    debug_assert_eq!(class, Class::Leaf);
    let Some(value) = ctx.read(row, parent) else {
      return Err(State::Ready);
    };
    match Self::complete_leaf(ctx, ty, Self::leaf_of(schema, ty), value) {
      Completed::Unfit => Err(State::Ready),
      Completed::Null => {
        let written = self.push_key(is_first, key);
        let written = written.and_then(|()| self.text.push("null"));
        written.map_err(|Full| State::Null)
      }
      Completed::Leaf(value) => {
        if self.push_key(is_first, key).is_ok() && self.write_leaf(ctx, &value) {
          return Ok(());
        }
        Err(State::Leaf(value))
      }
    }
  }

  #[inline]
  fn push_key(&mut self, is_first: bool, key: u32) -> Result<(), Full> {
    self.text.push_key(is_first, self.interner.get(key))
  }

  /// Writes a leaf, and answers whether all of it stands there. The driver's word is not enough: a
  /// text that has refused a piece knows better.
  #[inline]
  fn write_leaf(&mut self, ctx: &V, value: &V::Value) -> bool {
    self.text.was_full = false;
    ctx.write_leaf(value, &mut Json::new(&mut self.text)) && !self.text.was_full
  }

  /// Writes `value` if it is a leaf, a null, or an object or a list that is empty. Any other object
  /// or list becomes the innermost of `work`.
  #[inline]
  fn begin<'r>(
    &mut self,
    holder: &'r H,
    ctx: &mut V,
    work: &mut Work<'_, V::Value>,
    member: Member,
    value: V::Value,
  ) -> Result<Begun<V::Value>, Refused>
  where
    'h: 'r,
  {
    let Member {
      site,
      ty,
      from,
      has_room,
    } = member;
    let schema = H::get(holder.schema(TOKEN), TOKEN);
    let base = ty.base_id();
    let definition = schema.type_def(base);
    let kind = definition.kind();
    let item = ty.nullable().list_item();
    if kind.is_leaf() && item.is_none() {
      return Ok(
        match Self::complete_leaf(ctx, ty, Self::leaf(schema, base, definition), value) {
          Completed::Null => self.begun("null", has_room, State::Null),
          Completed::Leaf(value) => {
            if has_room && self.write_leaf(ctx, &value) {
              Begun::Whole
            } else {
              Begun::Apart(State::Leaf(value))
            }
          }
          Completed::Unfit => Begun::Unfit(None),
        },
      );
    }
    if ctx.is_null(&value) {
      return Ok(if ty.is_non_null() {
        Begun::Unfit(Some(value))
      } else {
        self.begun("null", has_room, State::Null)
      });
    }
    let (members, place) = if let Some(item) = item {
      let Some(len) = ctx.list_len(&value) else {
        return Ok(Begun::Unfit(Some(value)));
      };
      if len as u64 > self.remaining_slots() {
        return Err(Refused);
      }
      if len == 0 {
        return Ok(self.begun("[]", has_room, State::List));
      }
      (0..len as u32, Place::new(NONE, Some((site, item))))
    } else {
      let object = if kind.is_abstract() {
        let Some(name) = ctx.type_name(&value).map(str::as_bytes) else {
          return Ok(Begun::Unfit(Some(value)));
        };
        if !self.visits.take_bytes(name.len()) {
          return Err(Refused);
        }
        let Some(object) = Self::possible_object(schema, base, name) else {
          return Ok(Begun::Unfit(Some(value)));
        };
        object
      } else {
        base
      };
      let collected = match self.use_again(site, object) {
        Some(collected) => collected,
        None => {
          let collected = self.collect_site(holder, schema, ctx, site, object, None);
          collected.map_err(|_| Refused)?.0
        }
      };
      let FlatRun { start, len } = self.plan.collected(collected).fields;
      // The first element of a list says how much each of the others takes, if they are of this type
      // and not null. Where that is more than there is room for, all would be read for nothing.
      let Unfinished {
        next, end, place, ..
      } = work.top();
      if let (Some(_), None) = (place.items, place.run)
        && !kind.is_abstract()
        && u64::from(*end - *next) * (1 + u64::from(len)) > self.remaining_slots()
      {
        return Err(Refused);
      }
      if len == 0 {
        return Ok(self.begun("{}", has_room, State::Expanded));
      }
      (start..start + len, Place::new(NONE, None))
    };
    work.inner.push(Unfinished {
      value,
      next: members.start,
      end: members.end,
      from,
      place,
    });
    if !has_room {
      self.give_slots(work);
    }
    Ok(Begun::Unfinished)
  }

  /// Writes a value that is `text`, or `state` where there is no room.
  fn begun(&mut self, text: &str, has_room: bool, state: State<V::Value>) -> Begun<V::Value> {
    if has_room && self.text.push(text).is_ok() {
      Begun::Whole
    } else {
      Begun::Apart(state)
    }
  }

  /// Takes back what was written under `slot` since `mark`, with the `visits` that it took.
  ///
  /// It has raised no error and put nothing on the ready chain. The visits go back too, though
  /// their work was done: it is done again when the fields have their turn, and is charged then. So
  /// nothing of it counts against the rollback allowance.
  #[cold]
  #[inline(never)]
  fn cut(&mut self, slot: u32, mark: Mark, visits: VisitsMark) {
    let given_back = self.given_back;
    self.restore(slot, mark);
    self.given_back = given_back;
    self.visits.restore(visits);
    self.conditions.keep();
    // `NONE` is no slot.
    if let Some(last) = self.slots.get_mut(mark.last_child as usize) {
      last.next_sibling = NONE;
    }
  }

  /// Steps 1, 2 and 4 of draft §6.4.3 `CompleteValue`, for a leaf of the type `ty`.
  #[inline]
  fn complete_leaf(
    ctx: &mut V,
    ty: PackedType,
    leaf: Leaf<'_>,
    value: V::Value,
  ) -> Completed<V::Value> {
    if ctx.is_null(&value) {
      return if ty.is_non_null() {
        Completed::Unfit
      } else {
        Completed::Null
      };
    }
    match ctx.coerce_leaf(value, leaf) {
      Some(value) if !ctx.is_null(&value) => Completed::Leaf(value),
      _ => Completed::Unfit,
    }
  }
}
