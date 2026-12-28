pub mod schema {
    const _: () = {
        ::morandi_resolver::object!(Query = "Query");
    };
    /// What a call lends a resolver that answers a `Query`.
    pub type QueryCx<'c, R> = ::morandi_resolver::Cx<'c, R>;
    const _: () = {
        ::morandi_resolver::arguments!(QueryOneArgs { of : "of" });
    };
    /// Answers the fields of `Query` that no struct holds.
    ///
    /// ```text
    /// impl QueryResolver for Shop {
    ///     async fn one(
    ///         &self,
    ///         args: &QueryOneArgs,
    ///         cx: OneCx<'_, Self>,
    ///     ) -> Result<Option<One>, Self::Error> {
    ///         todo!()
    ///     }
    /// }
    /// ```
    #[diagnostic::on_unimplemented(
        message = "`{Self}` does not resolve `Query`: `one`",
        label = "write `impl QueryResolver for {Self}`",
        note = "the docs of `QueryResolver` hold each of its methods, ready to copy"
    )]
    pub trait QueryResolver: ::morandi_resolver::Resolver {
        /// `Query.one`.
        ///
        /// The `One` of this number.
        fn one(
            &self,
            args: &QueryOneArgs,
            cx: super::schema::OneCx<'_, Self>,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<
                ::core::option::Option<super::schema::One>,
                Self::Error,
            >,
        > + ::core::marker::Send;
    }
    impl Query {
        /// Its answers, for the table.
        #[doc(hidden)]
        pub fn __answers<R>() -> ::morandi_resolver::ObjectAnswers<
            R,
            ::morandi_resolver::Shared,
        >
        where
            R: QueryResolver
                + ::morandi_resolver::Resolver<
                    Context: ::core::marker::Send + ::core::marker::Sync,
                > + ::core::marker::Send + ::core::marker::Sync,
        {
            ::morandi_resolver::object::<
                R,
                ::morandi_resolver::Root,
                ::morandi_resolver::Shared,
            >(
                "Query",
                [
                    (
                        "one",
                        ::morandi_resolver::root(|shop: &R, args: &QueryOneArgs, cx| {
                            ::morandi_resolver::pin(
                                <R as QueryResolver>::one(shop, args, cx.wanting()),
                            )
                        }),
                    ),
                ],
            )
        }
    }
    const _: () = {
        ::morandi_resolver::union!(KeptValue = "Kept" { One(super::schema::One) = "One" });
    };
    /// What a call lends a resolver that answers a `Kept`.
    pub type KeptCx<'c, R> = ::morandi_resolver::Cx<'c, R>;
    const _: () = {
        ::morandi_resolver::object!(One = "One");
    };
    /// What a call lends a resolver that answers a `One`.
    pub type OneCx<'c, R> = ::morandi_resolver::Cx<'c, R>;
    const _: () = {
        ::morandi_resolver::arguments!(OneOnesArgs { first : "first" });
    };
    /// Answers the fields of `One` that no struct holds.
    ///
    /// ```text
    /// impl OneResolver for Shop {
    ///     fn now(&self, parent: &One, cx: Cx<'_, Self>) -> Result<Option<i32>, Self::Error> {
    ///         todo!()
    ///     }
    ///     async fn ones(
    ///         &self,
    ///         parents: Level<'_, One>,
    ///         args: &OneOnesArgs,
    ///         cx: OneCx<'_, Self>,
    ///     ) -> Result<Each<Vec<One>>, Self::Error> {
    ///         todo!()
    ///     }
    /// }
    /// ```
    #[diagnostic::on_unimplemented(
        message = "`{Self}` does not resolve `One`: `now`, `ones`",
        label = "write `impl OneResolver for {Self}`",
        note = "the docs of `OneResolver` hold each of its methods, ready to copy"
    )]
    pub trait OneResolver: ::morandi_resolver::Resolver {
        /// `One.now`.
        fn now(
            &self,
            parent: &One,
            cx: ::morandi_resolver::Cx<'_, Self>,
        ) -> ::core::result::Result<
            ::core::option::Option<::core::primitive::i32>,
            Self::Error,
        >;
        /// `One.level`.
        fn ones(
            &self,
            parents: ::morandi_resolver::Level<'_, One>,
            args: &OneOnesArgs,
            cx: super::schema::OneCx<'_, Self>,
        ) -> impl ::core::future::Future<
            Output = ::core::result::Result<
                ::morandi_resolver::Each<::std::vec::Vec<super::schema::One>>,
                Self::Error,
            >,
        > + ::core::marker::Send;
    }
    impl One {
        /// Its answers, for the table.
        #[doc(hidden)]
        pub fn __answers<R>() -> ::morandi_resolver::ObjectAnswers<
            R,
            ::morandi_resolver::Shared,
        >
        where
            R: OneResolver
                + ::morandi_resolver::Resolver<
                    Context: ::core::marker::Send + ::core::marker::Sync,
                > + ::core::marker::Send + ::core::marker::Sync,
        {
            ::morandi_resolver::object::<
                R,
                One,
                ::morandi_resolver::Shared,
            >(
                "One",
                [
                    ("kept", ::morandi_resolver::lend(|row: &One| &row.kept)),
                    (
                        "now",
                        ::morandi_resolver::now(|shop: &R, parent: &One, _: &(), cx| {
                            <R as OneResolver>::now(shop, parent, cx.wanting())
                        }),
                    ),
                    (
                        "level",
                        ::morandi_resolver::level(|
                            shop: &R,
                            parents: ::morandi_resolver::Level<'_, One>,
                            args: &OneOnesArgs,
                            cx|
                        {
                            ::morandi_resolver::pin(
                                <R as OneResolver>::ones(shop, parents, args, cx.wanting()),
                            )
                        }),
                    ),
                ],
            )
        }
    }
}
/// The answers of each object of the schema, by the traits that `R` implements. More by hand can
/// be chained to them, and `Answers` is collected of all.
pub fn answers<R>() -> impl ::core::iter::Iterator<
    Item = ::morandi_resolver::ObjectAnswers<R, ::morandi_resolver::Shared>,
>
where
    R: ::morandi_resolver::Resolver + self::schema::QueryResolver
        + self::schema::OneResolver
        + ::morandi_resolver::Resolver<
            Context: ::core::marker::Send + ::core::marker::Sync,
        > + ::core::marker::Send + ::core::marker::Sync,
{
    [self::schema::Query::__answers::<R>(), self::schema::One::__answers::<R>()]
        .into_iter()
}
