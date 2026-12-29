pub mod schema {
    const _: () = {
        ::morandi_resolver::object!(self::Query = "Query");
    };
    /// What a call lends a resolver that answers a `Query`.
    pub type QueryCx<'__morandi_c, __MorandiR> = ::morandi_resolver::Cx<'__morandi_c, __MorandiR>;
    const _: () = {
        ::morandi_resolver::arguments!(self::QueryOneArgs { of : "of" });
    };
    /// Answers the fields of `Query` that no struct holds.
    ///
    /// ```text
    /// impl QueryResolver for Shop {
    ///     fn one(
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
        ) -> ::core::result::Result<
            ::core::option::Option<super::schema::One>,
            Self::Error,
        >;
    }
    impl self::Query {
        /// Its answers, for the table.
        #[doc(hidden)]
        pub fn __answers<__MorandiR>() -> ::morandi_resolver::ObjectAnswers<
            __MorandiR,
            ::morandi_resolver::Local,
        >
        where
            __MorandiR: self::QueryResolver,
        {
            ::morandi_resolver::object::<
                __MorandiR,
                ::morandi_resolver::Root,
                ::morandi_resolver::Local,
            >(
                "Query",
                [
                    (
                        "one",
                        ::morandi_resolver::blocking(|
                            __morandi_resolver: &__MorandiR,
                            __morandi_parents: ::morandi_resolver::Level<
                                '_,
                                ::morandi_resolver::Root,
                            >,
                            __morandi_args: &self::QueryOneArgs,
                            __morandi_cx|
                        {
                            ::core::result::Result::Ok::<
                                _,
                                ::morandi_resolver::Failure,
                            >(
                                __morandi_parents
                                    .try_map(|_| <__MorandiR as self::QueryResolver>::one(
                                        __morandi_resolver,
                                        __morandi_args,
                                        __morandi_cx.wanting(),
                                    )),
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
    pub type KeptCx<'__morandi_c, __MorandiR> = ::morandi_resolver::Cx<'__morandi_c, __MorandiR>;
    const _: () = {
        ::morandi_resolver::object!(self::One = "One");
    };
    /// What a call lends a resolver that answers a `One`.
    pub type OneCx<'__morandi_c, __MorandiR> = ::morandi_resolver::Cx<'__morandi_c, __MorandiR>;
    const _: () = {
        ::morandi_resolver::arguments!(self::OneOnesArgs { first : "first" });
    };
    /// Answers the fields of `One` that no struct holds.
    ///
    /// ```text
    /// impl OneResolver for Shop {
    ///     fn now(&self, parent: &One, cx: Cx<'_, Self>) -> Result<Option<i32>, Self::Error> {
    ///         todo!()
    ///     }
    ///     fn ones(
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
        ) -> ::core::result::Result<
            ::morandi_resolver::Each<::std::vec::Vec<super::schema::One>>,
            Self::Error,
        >;
    }
    impl self::One {
        /// Its answers, for the table.
        #[doc(hidden)]
        pub fn __answers<__MorandiR>() -> ::morandi_resolver::ObjectAnswers<
            __MorandiR,
            ::morandi_resolver::Local,
        >
        where
            __MorandiR: self::OneResolver,
        {
            ::morandi_resolver::object::<
                __MorandiR,
                Self,
                ::morandi_resolver::Local,
            >(
                "One",
                [
                    (
                        "kept",
                        ::morandi_resolver::lend(|__morandi_row: &Self| &__morandi_row.kept),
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
                        ::morandi_resolver::blocking(|
                            __morandi_resolver: &__MorandiR,
                            __morandi_parents: ::morandi_resolver::Level<'_, Self>,
                            __morandi_args: &self::OneOnesArgs,
                            __morandi_cx|
                        {
                            <__MorandiR as self::OneResolver>::ones(
                                __morandi_resolver,
                                __morandi_parents,
                                __morandi_args,
                                __morandi_cx.wanting(),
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
    Item = ::morandi_resolver::ObjectAnswers<__MorandiR, ::morandi_resolver::Local>,
>
where
    __MorandiR: ::morandi_resolver::Resolver + self::schema::QueryResolver
        + self::schema::OneResolver,
{
    [
        self::schema::Query::__answers::<__MorandiR>(),
        self::schema::One::__answers::<__MorandiR>(),
    ]
        .into_iter()
}
