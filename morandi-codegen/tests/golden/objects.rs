#[cfg_attr(
    not(doctest),
    doc = "The scope of this tree's `vitrina::Nullness` impls.\n\nA type that Rust code passes to a parameter bounded by `vitrina::Nullness`, and that this tree\ndoes not implement, takes `impl vitrina::Nullness<Scope> for MyType { type NonNull = Self; }`\nin this crate, or in the crate that defines `MyType`."
)]
#[allow(rustdoc::all)]
pub enum Scope {}
pub mod app {
    /// A user account.
    #[derive(Debug, Clone)]
    pub struct User {
        /// Stable identifier.
        id: ::packvec::Utf8Bytes,
        first_name: ::core::option::Option< ::packvec::Utf8Bytes> ,
        #[deprecated(note = "use firstName")]
        old_name: ::core::option::Option< ::packvec::Utf8Bytes> ,
        scores: ::std::vec::Vec< ::core::primitive::i32> ,
        age: ::core::option::Option< ::core::primitive::i32> ,
    }
    impl User {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0_build(
            __vitrina_f0: ::packvec::Utf8Bytes,
            __vitrina_f1: ::core::option::Option< ::packvec::Utf8Bytes> ,
            __vitrina_f2: ::core::option::Option< ::packvec::Utf8Bytes> ,
            __vitrina_f3: ::std::vec::Vec< ::core::primitive::i32> ,
            __vitrina_f4: ::core::option::Option< ::core::primitive::i32>
        ) -> Self {
            Self {
                id: __vitrina_f0,
                first_name: __vitrina_f1,
                #[allow(deprecated)]
                old_name: __vitrina_f2,
                scores: __vitrina_f3,
                age: __vitrina_f4,
            }
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_id: ::packvec::Utf8Bytes,
            __vitrina_scores: ::std::vec::Vec< ::core::primitive::i32>
        ) -> Self {
            Self::__vitrina_ctor_0_build(
                __vitrina_id,
                ::core::option::Option::None,
                ::core::option::Option::None,
                __vitrina_scores,
                ::core::option::Option::None
            )
        }
        /// Creates a new `User`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            id: ::packvec::Utf8Bytes,
            scores: ::std::vec::Vec< ::core::primitive::i32>
        ) -> Self {
            Self::__vitrina_ctor_0(id, scores)
        }
        /// Stable identifier.
        ///
        /// Returns the pinned view of `id`.
        pub fn id(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        /// Stable identifier.
        ///
        /// Returns `id` by value, consuming `self`.
        pub fn into_id(self,) -> ::packvec::Utf8Bytes {
            self.id
        }
        /// Returns the pinned view of `first_name`.
        #[allow(clippy::unnecessary_unwrap)]
        pub fn first_name(&self,) -> ::core::option::Option< & ::core::primitive::str> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            if ::core::option::Option::is_some(&self.first_name) {
                ::core::option::Option::Some(
                    < ::packvec::Utf8Bytes> ::as_str(
                        ::core::option::Option::unwrap(
                            ::core::option::Option::as_ref(&self.first_name)
                        )
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `first_name` by value, consuming `self`.
        pub fn into_first_name(self,) -> ::core::option::Option< ::packvec::Utf8Bytes> {
            self.first_name
        }
        /// Sets `first_name` and returns `self`.
        #[must_use]
        pub fn with_first_name(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            self.first_name = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns the pinned view of `old_name`.
        #[deprecated(note = "use firstName")]
        #[allow(clippy::unnecessary_unwrap)]
        pub fn old_name(&self,) -> ::core::option::Option< & ::core::primitive::str> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            if ::core::option::Option::is_some(
                {
                    #[allow(deprecated)]
                    let __vitrina_dep = &self.old_name;
                    __vitrina_dep
                }
            ) {
                ::core::option::Option::Some(
                    < ::packvec::Utf8Bytes> ::as_str(
                        ::core::option::Option::unwrap(
                            ::core::option::Option::as_ref(
                                {
                                    #[allow(deprecated)]
                                    let __vitrina_dep = &self.old_name;
                                    __vitrina_dep
                                }
                            )
                        )
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `old_name` by value, consuming `self`.
        #[deprecated(note = "use firstName")]
        pub fn into_old_name(self,) -> ::core::option::Option< ::packvec::Utf8Bytes> {
            {
                #[allow(deprecated)]
                let __vitrina_dep = self.old_name;
                __vitrina_dep
            }
        }
        /// Sets `old_name` and returns `self`.
        #[deprecated(note = "use firstName")]
        #[must_use]
        pub fn with_old_name(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            let __vitrina_rhs = __vitrina_value;
            #[allow(deprecated)]
            {
                self.old_name = ::core::option::Option::Some(__vitrina_rhs);
            }
            self
        }
        /// Returns the pinned view of `scores`.
        pub const fn scores(&self,) -> &[::core::primitive::i32] {
            ::std::vec::Vec::as_slice(&self.scores)
        }
        /// Returns `scores` by value, consuming `self`.
        pub fn into_scores(self,) -> ::std::vec::Vec< ::core::primitive::i32> {
            self.scores
        }
        /// Returns a copy of `age`.
        pub const fn age(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.age
        }
        /// Returns `age` by value, consuming `self`.
        pub fn into_age(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.age
        }
        /// Sets `age` and returns `self`.
        #[must_use]
        pub const fn with_age(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.age = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl ::vitrina::Viewable for User {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for User {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for User {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for User {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for User {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for User {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct UserFilter {
        min_age: ::core::option::Option< ::core::primitive::i32> ,
    }
    impl UserFilter {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { min_age: ::core::option::Option::None, }
        }
        /// Creates a new `UserFilter`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns a copy of `min_age`.
        pub const fn min_age(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.min_age
        }
        /// Returns `min_age` by value, consuming `self`.
        pub fn into_min_age(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.min_age
        }
        /// Sets `min_age` and returns `self`.
        #[must_use]
        pub const fn with_min_age(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.min_age = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl ::vitrina::Viewable for UserFilter {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for UserFilter {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for UserFilter {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for UserFilter {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for UserFilter {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for UserFilter {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
