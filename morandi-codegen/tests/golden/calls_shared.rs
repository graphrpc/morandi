pub mod schema {
    const _: () = {
        ::morandi_resolver::object!(self::Query = "Query");
    };
    /// What a call lends a resolver that answers a `Query`.
    pub type QueryCx<'__morandi_c, __MorandiR> = ::morandi_resolver::Cx<
        '__morandi_c,
        __MorandiR,
    >;
    const _: () = {
        ::morandi_resolver::arguments!(self::QueryOneArgs { of : "of" });
    };
    /// Answers the fields of `Query` that no struct holds.
    ///
    /// Written for a schema included as `mod shop`; paths written in `@repr` stay as written.
    ///
    /// ```text
    /// impl shop::schema::QueryResolver for Shop {
    ///     async fn one(
    ///         &self,
    ///         args: &shop::schema::QueryOneArgs,
    ///         cx: shop::schema::OneCx<'_, Self>,
    ///     ) -> ::core::result::Result<::core::option::Option<shop::schema::One>, Self::Error> {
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
    impl self::Query {
        /// Its answers, for the table.
        #[doc(hidden)]
        pub fn __answers<__MorandiR>() -> ::morandi_resolver::ObjectAnswers<
            __MorandiR,
            ::morandi_resolver::Shared,
        >
        where
            __MorandiR: self::QueryResolver
                + ::morandi_resolver::Resolver<
                    Context: ::core::marker::Send + ::core::marker::Sync,
                > + ::core::marker::Send + ::core::marker::Sync,
        {
            ::morandi_resolver::object::<
                __MorandiR,
                ::morandi_resolver::Root,
                ::morandi_resolver::Shared,
            >(
                "Query",
                [
                    (
                        "one",
                        ::morandi_resolver::root(|
                            __morandi_resolver: &__MorandiR,
                            __morandi_args: &self::QueryOneArgs,
                            __morandi_cx|
                        {
                            ::morandi_resolver::pin(
                                <__MorandiR as self::QueryResolver>::one(
                                    __morandi_resolver,
                                    __morandi_args,
                                    __morandi_cx.wanting(),
                                ),
                            )
                        }),
                    ),
                ],
            )
        }
    }
    const _: () = {
        ::morandi_resolver::union!(
            self::KeptValue = "Kept" { One(super::schema::One) = "One" }
        );
    };
    /// What a call lends a resolver that answers a `Kept`.
    pub type KeptCx<'__morandi_c, __MorandiR> = ::morandi_resolver::Cx<
        '__morandi_c,
        __MorandiR,
    >;
    const _: () = {
        ::morandi_resolver::object!(self::One = "One");
    };
    /// What a call lends a resolver that answers a `One`.
    pub type OneCx<'__morandi_c, __MorandiR> = ::morandi_resolver::Cx<
        '__morandi_c,
        __MorandiR,
    >;
    const _: () = {
        ::morandi_resolver::arguments!(self::OneOnesArgs { first : "first" });
    };
    /// Answers the fields of `One` that no struct holds.
    ///
    /// Written for a schema included as `mod shop`; paths written in `@repr` stay as written.
    ///
    /// ```text
    /// impl shop::schema::OneResolver for Shop {
    ///     fn now(
    ///         &self,
    ///         parent: &shop::schema::One,
    ///         cx: ::morandi_resolver::Cx<'_, Self>,
    ///     ) -> ::core::result::Result<
    ///         ::core::option::Option<::core::primitive::i32>,
    ///         Self::Error,
    ///     > {
    ///         todo!()
    ///     }
    ///     async fn ones(
    ///         &self,
    ///         parents: ::morandi_resolver::Level<'_, shop::schema::One>,
    ///         args: &shop::schema::OneOnesArgs,
    ///         cx: shop::schema::OneCx<'_, Self>,
    ///     ) -> ::core::result::Result<
    ///         ::morandi_resolver::Each<::std::vec::Vec<shop::schema::One>>,
    ///         Self::Error,
    ///     > {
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
    impl self::One {
        /// Its answers, for the table.
        #[doc(hidden)]
        pub fn __answers<__MorandiR>() -> ::morandi_resolver::ObjectAnswers<
            __MorandiR,
            ::morandi_resolver::Shared,
        >
        where
            __MorandiR: self::OneResolver
                + ::morandi_resolver::Resolver<
                    Context: ::core::marker::Send + ::core::marker::Sync,
                > + ::core::marker::Send + ::core::marker::Sync,
        {
            ::morandi_resolver::object::<
                __MorandiR,
                Self,
                ::morandi_resolver::Shared,
            >(
                "One",
                [
                    (
                        "kept",
                        ::morandi_resolver::lend(|__morandi_row: &Self| {
                            &__morandi_row.kept
                        }),
                    ),
                    (
                        "now",
                        ::morandi_resolver::now(|
                            __morandi_resolver: &__MorandiR,
                            __morandi_parent: &Self,
                            _: &(),
                            __morandi_cx|
                        {
                            <__MorandiR as self::OneResolver>::now(
                                __morandi_resolver,
                                __morandi_parent,
                                __morandi_cx.wanting(),
                            )
                        }),
                    ),
                    (
                        "level",
                        ::morandi_resolver::level(|
                            __morandi_resolver: &__MorandiR,
                            __morandi_parents: ::morandi_resolver::Level<'_, Self>,
                            __morandi_args: &self::OneOnesArgs,
                            __morandi_cx|
                        {
                            ::morandi_resolver::pin(
                                <__MorandiR as self::OneResolver>::ones(
                                    __morandi_resolver,
                                    __morandi_parents,
                                    __morandi_args,
                                    __morandi_cx.wanting(),
                                ),
                            )
                        }),
                    ),
                ],
            )
        }
    }
}
/// The answers of each object of the schema, by the traits that the resolver implements. More by hand can
/// be chained to them, and `Answers` is collected of all.
pub fn answers<__MorandiR>() -> impl ::core::iter::Iterator<
    Item = ::morandi_resolver::ObjectAnswers<__MorandiR, ::morandi_resolver::Shared>,
>
where
    __MorandiR: ::morandi_resolver::Resolver + self::schema::QueryResolver
        + self::schema::OneResolver
        + ::morandi_resolver::Resolver<
            Context: ::core::marker::Send + ::core::marker::Sync,
        > + ::core::marker::Send + ::core::marker::Sync,
{
    [
        self::schema::Query::__answers::<__MorandiR>(),
        self::schema::One::__answers::<__MorandiR>(),
    ]
        .into_iter()
}
