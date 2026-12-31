use std::{collections::BTreeMap, error::Error, sync::Mutex, time::Duration};

use futures_util::{Stream, StreamExt as _, stream};
use morandi_reactor::{
  AuthInput, AuthRequest, Authorized, Denial, Options,
  resolver::{self, Site},
  shutdown,
};
use morandi_resolver::{
  Answers, Failure, Resolver, arguments,
  graphql::{self, Program},
  object, pin, source,
};
use tokio::sync::broadcast::{self, error::RecvError};

morandi_resolver::schema!(mod shop = "shop.rs");
use shop::*;

/// The schema that the build wrote, and the subscription, whose resolver is written by hand.
const SDL: &str = concat!(
  include_str!(concat!(env!("OUT_DIR"), "/shop.graphql")),
  "type Subscription { pictureChanged(product: ID!): Product! }",
);

struct Shop {
  products: Mutex<BTreeMap<String, Product>>,
  changes: broadcast::Sender<Product>,
}

/// Who asks: whoever has signed in, or a guest.
#[derive(Clone)]
struct Visitor {
  name: Option<String>,
}

impl Resolver for Shop {
  type Context = Visitor;
  type Error = Failure;
}

impl QueryResolver for Shop {
  async fn product(
    &self,
    args: &QueryProductArgs,
    _: ProductCx<'_, Self>,
  ) -> Result<Option<Product>, Failure> {
    Ok(self.products.lock().unwrap().get(args.id()).cloned())
  }
}

impl MutationResolver for Shop {
  async fn set_picture(
    &self,
    args: &MutationSetPictureArgs,
    cx: ProductCx<'_, Self>,
  ) -> Result<Product, Failure> {
    if cx.context().name.is_none() {
      return Err(Failure::new("sign in to set a picture"));
    }
    let mut file = args.file().attach().map_err(Failure::internal)?;
    let mut octets = 0;
    while let Some(piece) = file.next().await {
      octets += piece.map_err(Failure::internal)?.len();
    }
    let octets = i32::try_from(octets).map_err(|_| Failure::new("this picture is too large"))?;

    let id = args.product().to_owned();
    let product = Product::new(id.clone().into(), octets);
    let mut products = self.products.lock().unwrap();
    products.insert(id, product.clone());
    // Nobody may be listening.
    let _ = self.changes.send(product.clone());
    Ok(product)
  }
}

struct Changed {
  product: String,
}
arguments!(Changed { product: "product" });

impl Shop {
  async fn picture_changed(
    &self,
    args: &Changed,
  ) -> Result<impl Stream<Item = Result<Product, Failure>> + use<>, Failure> {
    let wanted = args.product.clone();
    let changes = stream::unfold(self.changes.subscribe(), |mut changes| async {
      loop {
        match changes.recv().await {
          Ok(product) => return Some((product, changes)),
          // It was slower than the changes, and goes on with those that are left.
          Err(RecvError::Lagged(_)) => {}
          Err(RecvError::Closed) => return None,
        }
      }
    });
    Ok(changes.filter_map(move |product| {
      let is_wanted = product.id() == wanted;
      async move { is_wanted.then_some(Ok(product)) }
    }))
  }
}

impl Site for Shop {
  async fn authenticate(&self, request: AuthRequest) -> Result<Authorized<Visitor>, Denial> {
    // The field `Authorization`, of a request or of what opened a WebSocket.
    let credential = match request.input {
      AuthInput::Http { credential, .. } | AuthInput::WsInit { credential, .. } => credential,
      _ => return Err(Denial::Forbidden),
    };
    // A real shop checks here whose it is, and refuses what it does not know.
    let name = credential.map(|name| String::from_utf8_lossy(&name).into_owned());
    Ok(Authorized::new(Visitor { name }))
  }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
  let changed = source(|shop: &Shop, args: &Changed, _| pin(shop.picture_changed(args)));
  let events = object("Subscription", [("pictureChanged", changed)]);
  let answers: Answers<Shop> = answers::<Shop>().into_iter().chain([events]).collect();
  let table = answers.check(&graphql::schema(SDL)?)?;
  let shop = Shop {
    products: Mutex::default(),
    changes: broadcast::Sender::new(16),
  };

  let address = std::env::var("ADDRESS").unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
  let (trigger, stopped) = shutdown();
  tokio::spawn(async move {
    // What runs has ten seconds more, and the directory of the uploads goes with the server.
    if tokio::signal::ctrl_c().await.is_ok() {
      trigger.trigger(Duration::from_secs(10));
    }
  });
  let server = resolver::server(Program::new(table, shop), Options::new())?;
  server.serve_tokio(address, stopped).await?;
  Ok(())
}
