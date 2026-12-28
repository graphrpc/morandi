//! What a resolver answers, and what the response has of it.

use core::{
  pin::Pin,
  task::{Context, Poll, Waker},
};

use morandi_resolver::{
  Answers, Failure, Kind, Lent, Level, Object, Output, Resolver, Root, Type, Value, enumeration,
  graphql::Program, level, object, pin, read, root, union,
};

use super::shop::schema;
use crate::K;

struct Clerk;

impl Resolver for Clerk {
  type Context = ();
  type Error = Failure;
}

struct Cat {
  lives: i32,
}

struct Dog {
  name: String,
}

object! { Cat = "Cat", Dog = "Dog" }

/// A union with one enum, and an interface with none: an object says which it is.
enum Pet {
  Cat(Cat),
  Dog(Dog),
}

union! { Pet = "Pet" { Cat(Cat) = "Cat", Dog(Dog) = "Dog" } }

/// `Size` of the schema has no `XL`.
#[derive(Clone, Copy)]
enum Size {
  Small,
  Huge,
}

enumeration!(Size = "Size" { Small = "S", Huge = "XL" });

/// A number of the schema's own type `Int`, which may be too large for it.
#[derive(Clone, Copy)]
struct Count(i64);

impl<K: Kind> Output<K> for Count {
  fn describe() -> Type {
    Type::Named("Int")
  }

  fn view(count: Lent<'_, Self, K>) -> Value<K> {
    Value::Int(count.get().0)
  }

  fn into_value(self) -> Value<K> {
    Value::Int(self.0)
  }
}

fn program() -> Program<Clerk, K> {
  let schema = schema(
    "type Query {
       id: ID! float: Float! text: String! none: Int matrix: [[Int]!]!
       sizes: [Size] few: Int many: Int nan: Float when: When
       pets: [Pet!]! named: Named stray: Named relay: Query!
     }
     enum Size { S M }
     scalar When
     union Pet = Cat | Dog
     interface Named { name: String! }
     interface Aged { age: Int! }
     type Cat implements Aged { lives: Int! age: Int! }
     type Dog implements Named & Aged { name: String! age: Int! }",
  );
  let named = |name: &str| Dog { name: name.into() };
  let query = object(
    "Query",
    [
      ("id", read(|_: &Root| 7)),
      ("float", read(|_: &Root| 3)),
      ("text", read(|_: &Root| "a \"b\"\n".to_owned())),
      ("none", read(|_: &Root| None::<i32>)),
      (
        "matrix",
        read(|_: &Root| vec![vec![Some(1), None], Vec::new()]),
      ),
      ("sizes", read(|_: &Root| vec![Size::Small, Size::Huge])),
      ("few", read(|_: &Root| Count(2_147_483_647))),
      ("many", read(|_: &Root| Count(2_147_483_648))),
      ("nan", read(|_: &Root| f64::NAN)),
      ("when", read(|_: &Root| "monday".to_owned())),
      (
        "pets",
        read(|_: &Root| {
          vec![
            Pet::Cat(Cat { lives: 9 }),
            Pet::Dog(Dog { name: "Rex".into() }),
            Pet::Cat(Cat { lives: 7 }),
          ]
        }),
      ),
      (
        "named",
        read(move |_: &Root| Object::<K>::new(named("Fido"))),
      ),
      // It is an object of the schema, and none that is `Named`.
      ("stray", read(|_: &Root| Object::<K>::new(Cat { lives: 1 }))),
      (
        "relay",
        root(|_: &Clerk, _: &(), _| pin(async { Ok::<_, Failure>(Again) })),
      ),
    ],
  );
  let cat = object(
    "Cat",
    [
      ("lives", read(|cat: &Cat| cat.lives)),
      (
        "age",
        level(|_: &Clerk, cats: Level<'_, Cat>, _: &(), _| {
          pin(async move { Ok::<_, Failure>(cats.map(|cat| 10 * cats.len() as i32 + cat.lives)) })
        }),
      ),
    ],
  );
  let dog = object(
    "Dog",
    [
      ("name", read(|dog: &Dog| dog.name.clone())),
      (
        "age",
        level(|_: &Clerk, dogs: Level<'_, Dog>, _: &(), _| {
          pin(async move {
            Ok::<_, Failure>(dogs.map(|dog| 10 * dogs.len() as i32 + dog.name.len() as i32))
          })
        }),
      ),
    ],
  );
  let answers = [query, cat, dog];
  let table = answers.into_iter().collect::<Answers<Clerk, K>>();
  Program::new(table.check(&schema).unwrap(), Clerk)
}

/// A field of a root's type has a row of its own, and the fields below it are the root's.
struct Again;
object!(Again = "Query");

fn told(query: &str) -> String {
  let mut operation = program().prepare(query).unwrap().call(());
  let polled = Pin::new(&mut operation).poll(&mut Context::from_waker(Waker::noop()));
  match polled {
    Poll::Ready(response) => response.into_string(),
    Poll::Pending => panic!("it waits for something"),
  }
}

#[test]
fn a_value_is_written_as_the_schema_says() {
  assert_eq!(
    told("{ id float text none matrix few when }"),
    r#"{"data":{"id":"7","float":3.0,"text":"a \"b\"\n","none":null,"matrix":[[1,null],[]],"few":2147483647,"when":"monday"}}"#
  );
}

/// What does not fit is an error where it stands, and never another value.
#[test]
fn a_value_that_the_schema_does_not_have_is_an_error() {
  assert_eq!(
    told("{ sizes many nan }"),
    r#"{"errors":[{"message":"Expected a value of type \"Size\" but received an incompatible value for field \"Query.sizes\".","locations":[{"line":1,"column":3}],"path":["sizes",1]},{"message":"Expected a value of type \"Int\" but received an incompatible value for field \"Query.many\".","locations":[{"line":1,"column":9}],"path":["many"]},{"message":"Expected a value of type \"Float\" but received an incompatible value for field \"Query.nan\".","locations":[{"line":1,"column":14}],"path":["nan"]}],"data":{"sizes":["S",null],"many":null,"nan":null}}"#
  );
}

#[test]
fn an_object_says_which_type_it_is() {
  assert_eq!(
    told(
      "{ pets { __typename ... on Cat { lives } ... on Named { name } } named { __typename name } }"
    ),
    r#"{"data":{"pets":[{"__typename":"Cat","lives":9},{"__typename":"Dog","name":"Rex"},{"__typename":"Cat","lives":7}],"named":{"__typename":"Dog","name":"Fido"}}}"#
  );
  assert_eq!(
    told("{ stray { name } }"),
    r#"{"errors":[{"message":"Runtime Object type \"Cat\" is not a possible type for \"Named\".","locations":[{"line":1,"column":3}],"path":["stray"]}],"data":{"stray":null}}"#
  );
}

/// One field of an interface is a level for each type of object, and every answer goes home. Each
/// says ten for each parent of its call.
#[test]
fn parents_come_sorted_by_their_type() {
  assert_eq!(
    told("{ pets { ... on Aged { age } } }"),
    r#"{"data":{"pets":[{"age":29},{"age":13},{"age":27}]}}"#
  );
}

#[test]
fn a_root_stands_below_a_field_too() {
  assert_eq!(
    told("{ relay { id relay { id } } }"),
    r#"{"data":{"relay":{"id":"7","relay":{"id":"7"}}}}"#
  );
}
