//! What rustc refuses, a mistake in each. The first is the same without one, so that a refusal below is
//! of its mistake, and not of something that all of them have.

/// Two fields, and a method for each.
///
/// ```
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn picture(
///     &self, product: &Product, args: &ProductPictureArgs, _: Cx<'_, Self>,
///   ) -> Result<Utf8Bytes, Failure> {
///     Ok(format!("{}/{}", product.id(), args.size()).into())
///   }
///
///   async fn reviews(
///     &self, products: Level<'_, Product>, _: &ProductReviewsArgs, _: ReviewCx<'_, Self>,
///   ) -> Result<Each<Vec<Review>>, Failure> {
///     Ok(products.map(|_| Vec::new()))
///   }
/// }
/// ```
pub struct Whole;

/// A field that no method answers.
///
/// ```compile_fail,E0046
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn picture(
///     &self, product: &Product, args: &ProductPictureArgs, _: Cx<'_, Self>,
///   ) -> Result<Utf8Bytes, Failure> {
///     Ok(format!("{}/{}", product.id(), args.size()).into())
///   }
///
/// }
/// ```
pub struct NoMethod;

/// A shop without a trait of its schema.
///
/// ```compile_fail,E0277
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn picture(
///     &self, product: &Product, args: &ProductPictureArgs, _: Cx<'_, Self>,
///   ) -> Result<Utf8Bytes, Failure> {
///     Ok(format!("{}/{}", product.id(), args.size()).into())
///   }
///
///   async fn reviews(
///     &self, products: Level<'_, Product>, _: &ProductReviewsArgs, _: ReviewCx<'_, Self>,
///   ) -> Result<Each<Vec<Review>>, Failure> {
///     Ok(products.map(|_| Vec::new()))
///   }
/// }
///
/// let _ = answers::<Shop>();
/// ```
pub struct NoTrait;

/// A list that may be null, where the schema has one that is not.
///
/// ```compile_fail,E0271
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn picture(
///     &self, product: &Product, args: &ProductPictureArgs, _: Cx<'_, Self>,
///   ) -> Result<Utf8Bytes, Failure> {
///     Ok(format!("{}/{}", product.id(), args.size()).into())
///   }
///
///   async fn reviews(
///     &self, products: Level<'_, Product>, _: &ProductReviewsArgs, _: ReviewCx<'_, Self>,
///   ) -> Result<Each<Option<Vec<Review>>>, Failure> {
///     Ok(products.map(|_| None))
///   }
/// }
/// ```
pub struct WrongAnswer;

/// The same of a plain function.
///
/// ```compile_fail,E0053
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn picture(
///     &self, product: &Product, args: &ProductPictureArgs, _: Cx<'_, Self>,
///   ) -> Result<i32, Failure> {
///     Ok(args.size())
///   }
///
///   async fn reviews(
///     &self, products: Level<'_, Product>, _: &ProductReviewsArgs, _: ReviewCx<'_, Self>,
///   ) -> Result<Each<Vec<Review>>, Failure> {
///     Ok(products.map(|_| Vec::new()))
///   }
/// }
/// ```
pub struct WrongPlainAnswer;

/// The arguments of another field.
///
/// ```compile_fail,E0053
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn picture(
///     &self, product: &Product, args: &ProductPictureArgs, _: Cx<'_, Self>,
///   ) -> Result<Utf8Bytes, Failure> {
///     Ok(format!("{}/{}", product.id(), args.size()).into())
///   }
///
///   async fn reviews(
///     &self, products: Level<'_, Product>, _: &ProductPictureArgs, _: ReviewCx<'_, Self>,
///   ) -> Result<Each<Vec<Review>>, Failure> {
///     Ok(products.map(|_| Vec::new()))
///   }
/// }
/// ```
pub struct WrongArguments;

/// One parent, where a whole level comes.
///
/// ```compile_fail,E0053
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn picture(
///     &self, product: &Product, args: &ProductPictureArgs, _: Cx<'_, Self>,
///   ) -> Result<Utf8Bytes, Failure> {
///     Ok(format!("{}/{}", product.id(), args.size()).into())
///   }
///
///   async fn reviews(
///     &self, product: &Product, _: &ProductReviewsArgs, _: ReviewCx<'_, Self>,
///   ) -> Result<Each<Vec<Review>>, Failure> {
///     unimplemented!()
///   }
/// }
/// ```
pub struct OneParent;

/// A field without its arguments.
///
/// ```compile_fail,E0050
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn picture(
///     &self, product: &Product, _: Cx<'_, Self>,
///   ) -> Result<Utf8Bytes, Failure> {
///     Ok(format!("{}", product.id()).into())
///   }
///
///   async fn reviews(
///     &self, products: Level<'_, Product>, _: &ProductReviewsArgs, _: ReviewCx<'_, Self>,
///   ) -> Result<Each<Vec<Review>>, Failure> {
///     Ok(products.map(|_| Vec::new()))
///   }
/// }
/// ```
pub struct NoArguments;

/// A field that the schema has not.
///
/// ```compile_fail,E0407
/// use morandi_resolver::{Cx, Each, Failure, Level, Resolver, Utf8Bytes};
/// use morandi_resolver_shop::shared::shop::*;
/// # struct Shop;
/// # impl Resolver for Shop {
/// #   type Context = ();
/// #   type Error = Failure;
/// # }
///
/// impl ProductResolver for Shop {
///   fn weight(&self) {}
///   fn picture(
///     &self, product: &Product, args: &ProductPictureArgs, _: Cx<'_, Self>,
///   ) -> Result<Utf8Bytes, Failure> {
///     Ok(format!("{}/{}", product.id(), args.size()).into())
///   }
///
///   async fn reviews(
///     &self, products: Level<'_, Product>, _: &ProductReviewsArgs, _: ReviewCx<'_, Self>,
///   ) -> Result<Each<Vec<Review>>, Failure> {
///     Ok(products.map(|_| Vec::new()))
///   }
/// }
/// ```
pub struct NoField;
