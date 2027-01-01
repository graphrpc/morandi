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
    #[cfg_attr(
        not(doctest),
        doc = "Answers the fields of `Query` that no struct holds.\n\nWritten for a schema included as `mod shop`; paths written in `@repr` stay as written.\n\n```text\nimpl shop::schema::QueryResolver for Shop {\n    fn one(\n        &self,\n        args: &shop::schema::QueryOneArgs,\n        cx: shop::schema::OneCx<'_, Self>,\n    ) -> ::core::result::Result<::core::option::Option<shop::schema::One>, Self::Error> {\n        todo!()\n    }\n}\n```"
    )]
    #[diagnostic::on_unimplemented(
        message = "`{Self}` does not resolve `Query`: `one`",
        label = "write `impl QueryResolver for {Self}`",
        note = "the docs of `QueryResolver` hold each of its methods, ready to copy"
    )]
    #[allow(rustdoc::all)]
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
        ::morandi_resolver::object!(self::Subscription = "Subscription");
    };
    const _: () = {
        ::morandi_resolver::arguments!(self::SubscriptionOnesArgs { of : "of" });
    };
    #[cfg_attr(
        not(doctest),
        doc = "Answers the fields of `Subscription` that no struct holds.\n\nWritten for a schema included as `mod shop`; paths written in `@repr` stay as written.\n\n```text\nimpl shop::schema::SubscriptionResolver for Shop {\n    fn ones(\n        &self,\n        args: &shop::schema::SubscriptionOnesArgs,\n        cx: shop::schema::OneCx<'_, Self>,\n    ) -> ::core::result::Result<\n        ::std::boxed::Box<\n            dyn ::core::iter::Iterator<\n                Item = ::core::result::Result<shop::schema::One, Self::Error>,\n            >,\n        >,\n        Self::Error,\n    > {\n        todo!()\n    }\n    fn now(\n        &self,\n        cx: ::morandi_resolver::Cx<'_, Self>,\n    ) -> ::core::result::Result<\n        ::std::boxed::Box<\n            dyn ::core::iter::Iterator<\n                Item = ::core::result::Result<\n                    ::core::option::Option<::core::primitive::i32>,\n                    Self::Error,\n                >,\n            >,\n        >,\n        Self::Error,\n    > {\n        todo!()\n    }\n}\n```\n\nA step of an iterator may block its thread, and has to come back from time to time: nobody can end it\nfrom outside. Until it returns it has its thread, also when its client has gone, and a server that\nstops waits for it. So it waits with a limit, and ends there, or gives an event or an error:\n\n```text\nstd::iter::from_fn(move || match changes.recv_timeout(Duration::from_secs(30)) {\n  Ok(change) => Some(Ok(change)),\n  Err(_) => None,\n})\n```"
    )]
    #[diagnostic::on_unimplemented(
        message = "`{Self}` does not resolve `Subscription`: `ones`, `now`",
        label = "write `impl SubscriptionResolver for {Self}`",
        note = "the docs of `SubscriptionResolver` hold each of its methods, ready to copy"
    )]
    #[allow(rustdoc::all)]
    pub trait SubscriptionResolver: ::morandi_resolver::Resolver {
        /// `Subscription.ones`.
        ///
        /// One after another.
        fn ones(
            &self,
            args: &SubscriptionOnesArgs,
            cx: super::schema::OneCx<'_, Self>,
        ) -> ::core::result::Result<
            ::std::boxed::Box<
                dyn ::core::iter::Iterator<
                    Item = ::core::result::Result<super::schema::One, Self::Error>,
                >,
            >,
            Self::Error,
        >;
        /// `Subscription.now`.
        fn now(
            &self,
            cx: ::morandi_resolver::Cx<'_, Self>,
        ) -> ::core::result::Result<
            ::std::boxed::Box<
                dyn ::core::iter::Iterator<
                    Item = ::core::result::Result<
                        ::core::option::Option<::core::primitive::i32>,
                        Self::Error,
                    >,
                >,
            >,
            Self::Error,
        >;
    }
    impl self::Subscription {
        /// Its answers, for the table.
        #[doc(hidden)]
        pub fn __answers<__MorandiR>() -> ::morandi_resolver::ObjectAnswers<
            __MorandiR,
            ::morandi_resolver::Local,
        >
        where
            __MorandiR: self::SubscriptionResolver,
        {
            ::morandi_resolver::object::<
                __MorandiR,
                ::morandi_resolver::Root,
                ::morandi_resolver::Local,
            >(
                "Subscription",
                [
                    (
                        "ones",
                        ::morandi_resolver::blocking_source(|
                            __morandi_resolver: &__MorandiR,
                            __morandi_args: &self::SubscriptionOnesArgs,
                            __morandi_cx|
                        {
                            <__MorandiR as self::SubscriptionResolver>::ones(
                                __morandi_resolver,
                                __morandi_args,
                                __morandi_cx.wanting(),
                            )
                        }),
                    ),
                    (
                        "now",
                        ::morandi_resolver::blocking_source(|
                            __morandi_resolver: &__MorandiR,
                            _: &(),
                            __morandi_cx|
                        {
                            <__MorandiR as self::SubscriptionResolver>::now(
                                __morandi_resolver,
                                __morandi_cx.wanting(),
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
    #[cfg_attr(
        not(doctest),
        doc = "Answers the fields of `One` that no struct holds.\n\nWritten for a schema included as `mod shop`; paths written in `@repr` stay as written.\n\n```text\nimpl shop::schema::OneResolver for Shop {\n    fn now(\n        &self,\n        parent: &shop::schema::One,\n        cx: ::morandi_resolver::Cx<'_, Self>,\n    ) -> ::core::result::Result<\n        ::core::option::Option<::core::primitive::i32>,\n        Self::Error,\n    > {\n        todo!()\n    }\n    fn ones(\n        &self,\n        parents: ::morandi_resolver::Level<'_, shop::schema::One>,\n        args: &shop::schema::OneOnesArgs,\n        cx: shop::schema::OneCx<'_, Self>,\n    ) -> ::core::result::Result<\n        ::morandi_resolver::Each<::std::vec::Vec<shop::schema::One>>,\n        Self::Error,\n    > {\n        todo!()\n    }\n}\n```"
    )]
    #[diagnostic::on_unimplemented(
        message = "`{Self}` does not resolve `One`: `now`, `ones`",
        label = "write `impl OneResolver for {Self}`",
        note = "the docs of `OneResolver` hold each of its methods, ready to copy"
    )]
    #[allow(rustdoc::all)]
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
        + self::schema::SubscriptionResolver + self::schema::OneResolver,
{
    [
        self::schema::Query::__answers::<__MorandiR>(),
        self::schema::Subscription::__answers::<__MorandiR>(),
        self::schema::One::__answers::<__MorandiR>(),
    ]
        .into_iter()
}
/// The program in which `resolver` answers the whole of the schema.
///
/// # Errors
///
/// A type of Rust's that `@extern` names reads or answers another kind of value than the schema says.
pub fn graphql<__MorandiR>(
    resolver: __MorandiR,
) -> ::core::result::Result<
    ::morandi_resolver::graphql::Program<__MorandiR, ::morandi_resolver::Local>,
    ::morandi_resolver::graphql::ProgramError,
>
where
    __MorandiR: ::morandi_resolver::Resolver + self::schema::QueryResolver
        + self::schema::SubscriptionResolver + self::schema::OneResolver,
{
    ::morandi_resolver::graphql::Program::of(SDL, answers::<__MorandiR>(), resolver)
}
