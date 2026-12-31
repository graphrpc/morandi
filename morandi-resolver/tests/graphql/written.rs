//! What is read off its parent is written while an operation runs, and says what it would say if a
//! function answered it.

use std::{
  cell::RefCell,
  error::Error,
  fmt::Write as _,
  panic::resume_unwind,
  pin::pin as pinned,
  task::{Context, Poll, Waker},
};

use morandi_resolver::{
  Answer, Answers, Failure, Holds, Kind, Lent, Level, Output, Resolver, Type, Value, arguments,
  enumeration, graphql::Program, level, now, object, pin, root, try_read, union,
};

use super::shop::{Torn, schema};
use crate::K;

thread_local! {
  /// What the farm was told of failures on this thread.
  static REPORTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

struct Farm;

impl Resolver for Farm {
  type Context = ();
  type Error = Failure;

  fn report(&self, _: &(), field: &str, error: &(dyn Error + 'static)) {
    REPORTS.with_borrow_mut(|reports| reports.push(format!("{field}: {error}")));
  }
}

/// Everything about an animal follows from its number.
#[derive(Clone, Copy)]
struct Hen(u32);

#[derive(Clone, Copy)]
struct Cow(u32);

object! { Hen = "Hen", Cow = "Cow" }

#[derive(Clone, Copy)]
enum Animal {
  Hen(Hen),
  Cow(Cow),
}

union! { Animal = "Animal" { Hen(Hen) = "Hen", Cow(Cow) = "Cow" } }

fn animal(number: u32) -> Animal {
  match number % 3 {
    0 => Animal::Cow(Cow(number)),
    _ => Animal::Hen(Hen(number)),
  }
}

fn hens(number: u32) -> Vec<Option<Hen>> {
  let hen = |at: u32| (!(number + at).is_multiple_of(5)).then_some(Hen(number + at));
  (0..number % 4).map(hen).collect()
}

/// `Colour` of the schema has no `PINK`.
#[derive(Clone, Copy)]
enum Colour {
  Red,
  Pink,
}

enumeration!(Colour = "Colour" { Red = "RED", Pink = "PINK" });

/// A number of the schema's own type `Int`, which may be too large for it.
struct Eggs(i64);

impl<K: Kind> Output<K> for Eggs {
  fn describe() -> Type {
    Type::Named("Int")
  }

  fn view(eggs: Lent<'_, Self, K>) -> Value<K> {
    Value::Int(eggs.get().0)
  }

  fn into_value(self) -> Value<K> {
    Value::Int(self.0)
  }
}

const SDL: &str = "
  type Query { hens(count: Int!): [Hen!]! some(count: Int!): [Hen] any(count: Int!): [Animal!]! }
  interface Named { name: String! }
  union Animal = Hen | Cow
  enum Colour { RED }
  type Hen implements Named {
    id: ID! name: String! note: String weight: Float! tame: Boolean!
    eggs: Int colour: Colour colours: [Colour!] numbers: [[Int]!]!
    mother: Hen chicks: [Hen] flock: [Hen!]! friend: Animal friends: [Animal]
    must: Int! may: Int asked: Int! later: Int
  }
  type Cow implements Named { name: String! milk: Int! calf: Cow must: Int! }
";

/// A field of `P` that is read off it, or that a function answers which does the same.
fn field<P: 'static, T: Output<K>>(
  is_read: bool,
  read: impl Fn(&P) -> Result<T, Failure> + Send + Sync + 'static,
) -> Answer<Farm, P, K>
where
  K: Holds<()>,
{
  match is_read {
    true => try_read(read),
    false => now(move |_: &Farm, parent: &P, _: &(), _| read(parent)),
  }
}

struct Count {
  count: i32,
}

arguments!(Count { count: "count" });

fn numbers(args: &Count) -> impl Iterator<Item = u32> {
  1..=args.count.unsigned_abs()
}

/// Fails for some, in each of the ways in which a resolver can.
fn must(number: u32) -> Result<i32, Failure> {
  match number % 41 {
    7 => Err(Failure::new("it has run away").with_code("GONE")),
    11 => Err(Failure::internal(Torn)),
    // A panic of which the hook says nothing.
    13 => resume_unwind(Box::new("a fox")),
    _ => Ok(1),
  }
}

fn program(is_read: bool) -> Program<Farm, K> {
  let query = object(
    "Query",
    [
      (
        "hens",
        root(|_: &Farm, args: &Count, _| {
          let hens: Vec<Hen> = numbers(args).map(Hen).collect();
          pin(async { Ok::<_, Failure>(hens) })
        }),
      ),
      (
        "some",
        root(|_: &Farm, args: &Count, _| {
          let hen = |number: u32| (!number.is_multiple_of(4)).then_some(Hen(number));
          let hens: Vec<Option<Hen>> = numbers(args).map(hen).collect();
          pin(async { Ok::<_, Failure>(hens) })
        }),
      ),
      (
        "any",
        root(|_: &Farm, args: &Count, _| {
          let animals: Vec<Animal> = numbers(args).map(animal).collect();
          pin(async { Ok::<_, Failure>(animals) })
        }),
      ),
    ],
  );
  let hen = object(
    "Hen",
    [
      (
        "id",
        field(is_read, |hen: &Hen| Ok(format!("hen/{}", hen.0))),
      ),
      (
        "name",
        field(is_read, |hen: &Hen| Ok(format!("a \"{}\"\n", hen.0))),
      ),
      (
        "note",
        field(is_read, |hen: &Hen| {
          Ok((!hen.0.is_multiple_of(3)).then(|| "é\u{1}".repeat(hen.0 as usize % 9)))
        }),
      ),
      (
        "weight",
        field(is_read, |hen: &Hen| Ok(f64::from(hen.0) / 8.0)),
      ),
      (
        "tame",
        field(is_read, |hen: &Hen| Ok(hen.0.is_multiple_of(2))),
      ),
      (
        "eggs",
        field(is_read, |hen: &Hen| {
          let too_many = hen.0.is_multiple_of(29);
          Ok(Eggs(if too_many { 1 << 40 } else { i64::from(hen.0) }))
        }),
      ),
      (
        "colour",
        field(is_read, |hen: &Hen| {
          Ok(match hen.0 % 31 {
            0 => Some(Colour::Pink),
            of if of % 2 == 0 => Some(Colour::Red),
            _ => None,
          })
        }),
      ),
      (
        "colours",
        field(is_read, |hen: &Hen| {
          let mut colours = vec![Colour::Red; hen.0 as usize % 5];
          if hen.0.is_multiple_of(37) {
            colours.push(Colour::Pink);
          }
          Ok(colours)
        }),
      ),
      (
        "numbers",
        field(is_read, |hen: &Hen| {
          let row = |of: i32| {
            (0..of)
              .map(|at| (at != 1).then_some(at))
              .collect::<Vec<_>>()
          };
          Ok((0..hen.0 as i32 % 4).map(row).collect::<Vec<_>>())
        }),
      ),
      (
        "mother",
        field(is_read, |hen: &Hen| {
          Ok((hen.0 > 9).then_some(Hen(hen.0 / 2)))
        }),
      ),
      ("chicks", field(is_read, |hen: &Hen| Ok(hens(hen.0)))),
      (
        "flock",
        field(is_read, |hen: &Hen| {
          Ok((0..hen.0 % 3).map(|at| Hen(hen.0 + at)).collect::<Vec<_>>())
        }),
      ),
      (
        "friend",
        field(is_read, |hen: &Hen| {
          Ok((!hen.0.is_multiple_of(6)).then(|| animal(hen.0 + 1)))
        }),
      ),
      (
        "friends",
        field(is_read, |hen: &Hen| {
          Ok(
            (0..hen.0 % 5)
              .map(|at| Some(animal(hen.0 + at)))
              .collect::<Vec<_>>(),
          )
        }),
      ),
      ("must", field(is_read, |hen: &Hen| must(hen.0))),
      ("may", field(is_read, |hen: &Hen| must(hen.0 + 3).map(Some))),
      (
        "asked",
        now(|_: &Farm, hen: &Hen, _: &(), _| must(hen.0 + 5)),
      ),
      (
        "later",
        level(|_: &Farm, hens: Level<'_, Hen>, _: &(), _| {
          pin(async move { Ok::<_, Failure>(hens.map(|hen| hen.0 as i32)) })
        }),
      ),
    ],
  );
  let cow = object(
    "Cow",
    [
      (
        "name",
        field(is_read, |cow: &Cow| Ok(format!("cow {}", cow.0))),
      ),
      ("milk", field(is_read, |cow: &Cow| Ok(cow.0 as i32))),
      (
        "calf",
        field(is_read, |cow: &Cow| {
          Ok((cow.0 > 4).then_some(Cow(cow.0 / 3)))
        }),
      ),
      ("must", field(is_read, |cow: &Cow| must(cow.0))),
    ],
  );
  let answers = [query, hen, cow].into_iter().collect::<Answers<_, _>>();
  Program::new(answers.check(&schema(SDL)).unwrap(), Farm)
}

/// The response to `query`, whose functions all answer at once, and what the farm was told.
fn told(program: &Program<Farm, K>, query: &str) -> (String, Vec<String>) {
  let document = program
    .prepare(query)
    .unwrap_or_else(|error| panic!("{query}\n{error}"));
  let mut operation = pinned!(document.call(()));
  let mut cx = Context::from_waker(Waker::noop());
  loop {
    if let Poll::Ready(response) = operation.as_mut().poll(&mut cx) {
      return (response.into_string(), REPORTS.take());
    }
  }
}

/// Numbers that look like chance and are the same on every run.
struct Chance(u64);

impl Chance {
  fn below(&mut self, end: usize) -> usize {
    self.0 = self
      .0
      .wrapping_mul(0x5851_F42D_4C95_7F2D)
      .wrapping_add(0x1405_7B7E_F767_814F);
    ((self.0 >> 33) % end as u64) as usize
  }

  /// A selection set for an object of `ty`, no deeper than `depth`, each field under a key of its
  /// own.
  fn selection(&mut self, ty: &str, depth: usize, text: &mut String) {
    let (leaves, objects): (&[&str], &[(&str, &str)]) = match ty {
      "Hen" => (
        &[
          "id",
          "name",
          "note",
          "weight",
          "tame",
          "eggs",
          "colour",
          "colours",
          "numbers",
          "must",
          "may",
          "asked",
          "later",
          "__typename",
        ],
        &[
          ("mother", "Hen"),
          ("chicks", "Hen"),
          ("flock", "Hen"),
          ("friend", "Animal"),
          ("friends", "Animal"),
        ],
      ),
      "Cow" => (&["name", "milk", "must", "__typename"], &[("calf", "Cow")]),
      _ => {
        text.push_str(" { __typename ... on Hen");
        self.selection("Hen", depth, text);
        text.push_str(" ... on Cow");
        self.selection("Cow", depth, text);
        text.push_str(" }");
        return;
      }
    };
    text.push_str(" {");
    // The fields that nobody has to be asked for come more often than the last two.
    let shown = if self.below(3) == 0 {
      leaves.len()
    } else {
      leaves.len().min(9)
    };
    for at in 0..1 + self.below(5) {
      let leaf = leaves[self.below(shown)];
      write!(text, " l{ty}{depth}{at}: {leaf}").unwrap();
    }
    for at in 0..if depth == 0 { 0 } else { self.below(3) } {
      let (name, of) = objects[self.below(objects.len())];
      write!(text, " o{ty}{depth}{at}: {name}").unwrap();
      self.selection(of, depth - 1, text);
    }
    text.push_str(" }");
  }
}

/// Of all that a resolver can do wrong the client reads the same, in the same order, and the farm
/// is told the same.
#[test]
fn what_is_read_says_what_a_function_would() {
  const QUERIES: usize = if cfg!(miri) { 4 } else { 1_500 };

  let [read, asked] = [true, false].map(program);
  let mut chance = Chance(7);
  let (mut errors, mut reports) = (0, 0);
  for _ in 0..QUERIES {
    let (root, ty) = [("hens", "Hen"), ("some", "Hen"), ("any", "Animal")][chance.below(3)];
    let mut query = format!("{{ {root}(count: {})", 1 + chance.below(30));
    chance.selection(ty, 3, &mut query);
    query.push_str(" }");
    let [read, asked] = [&read, &asked].map(|program| told(program, &query));
    assert_eq!(read, asked, "{query}");
    errors += usize::from(read.0.starts_with("{\"errors\""));
    reports += read.1.len();
  }
  // Else half of it was compared to nothing.
  if QUERIES > 4 {
    assert!((QUERIES / 5..QUERIES * 4 / 5).contains(&errors), "{errors}");
    assert!(reports > 0);
  }
}

/// A failure deep in what is written is the error of its own field, and its cause is told once.
#[test]
fn a_failure_in_what_is_read_is_told_once() {
  let farm = program(true);
  let (response, reports) = told(&farm, "{ some(count: 11) { chicks { id must } } }");
  let at = |hen: usize, chick: usize| {
    format!(
      r#""locations":[{{"line":1,"column":33}}],"path":["some",{hen},"chicks",{chick},"must"]"#
    )
  };
  let gone =
    |at: String| format!(r#"{{"message":"it has run away",{at},"extensions":{{"code":"GONE"}}}}"#);
  let internal = |at: String| format!(r#"{{"message":"internal error",{at}}}"#);
  // The chicks of the sixth hen are 6 and 7, and those of the last are 11, 12 and 13.
  let errors = [
    gone(at(5, 1)),
    gone(at(6, 0)),
    internal(at(9, 1)),
    internal(at(10, 0)),
    internal(at(10, 2)),
  ];
  let expected = format!(r#"{{"errors":[{}],"data":"#, errors.join(","));
  assert_eq!(
    response.get(..expected.len()),
    Some(&*expected),
    "{response}"
  );
  assert!(
    response.ends_with(r#"{"chicks":[null,{"id":"hen/12","must":1},null]}]}}"#),
    "{response}"
  );
  // The disk is gone for 11 alone, who is a chick of two hens. A panic is not told.
  assert_eq!(reports, ["Hen.must: the disk at /var/shop is gone"; 2]);
}
