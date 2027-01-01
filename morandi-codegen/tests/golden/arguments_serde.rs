#[cfg_attr(
    not(doctest),
    doc = "The scope of this tree's `vitrina::Nullness` impls.\n\nA type that Rust code passes to a parameter bounded by `vitrina::Nullness`, and that this tree\ndoes not implement, takes `impl vitrina::Nullness<Scope> for MyType { type NonNull = Self; }`\nin this crate, or in the crate that defines `MyType`."
)]
#[allow(rustdoc::all)]
pub enum Scope {}
pub mod app {
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Query {
        /// What is found.
        search: ::std::vec::Vec< ::packvec::Utf8Bytes> ,
    }
    impl Query {
        /// Creates a new `Query`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(search: ::std::vec::Vec< ::packvec::Utf8Bytes>) -> Self {
            Self { search, }
        }
        /// What is found.
        ///
        /// Returns the pinned view of `search`.
        pub const fn search(&self,) -> &[::packvec::Utf8Bytes] {
            ::std::vec::Vec::as_slice(&self.search)
        }
        /// What is found.
        ///
        /// Returns `search` by value, consuming `self`.
        pub fn into_search(self,) -> ::std::vec::Vec< ::packvec::Utf8Bytes> { self.search }
    }
    impl ::vitrina::Viewable for Query {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Query {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Query {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Query {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Query {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Query {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    /// The arguments of `Query.search`.
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct QuerySearchArgs {
        text: ::packvec::Utf8Bytes,
        #[serde(default = "super::app::QuerySearchArgs::__default_first")]
        first: ::core::primitive::i32,
        #[serde(rename = "inOrder")]
        in_order: ::core::option::Option< ::core::primitive::bool> ,
    }
    impl QuerySearchArgs {
        /// Returns the default value of `first`.
        const fn __default_first() -> ::core::primitive::i32 {
            10i32
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_text: ::packvec::Utf8Bytes) -> Self {
            Self {
                text: __vitrina_text,
                first: Self::__default_first(),
                in_order: ::core::option::Option::None,
            }
        }
        /// Creates a new `QuerySearchArgs`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(text: ::packvec::Utf8Bytes) -> Self {
            Self::__vitrina_ctor_0(text)
        }
        /// Returns the pinned view of `text`.
        pub fn text(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.text)
        }
        /// Returns `text` by value, consuming `self`.
        pub fn into_text(self,) -> ::packvec::Utf8Bytes {
            self.text
        }
        /// Returns a copy of `first`.
        pub const fn first(&self,) -> ::core::primitive::i32 {
            self.first
        }
        /// Returns `first` by value, consuming `self`.
        pub fn into_first(self,) -> ::core::primitive::i32 {
            self.first
        }
        /// Sets `first` and returns `self`.
        #[must_use]
        pub const fn with_first(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            self.first = __vitrina_value;
            self
        }
        /// Returns a copy of `in_order`.
        pub const fn in_order(&self,) -> ::core::option::Option< ::core::primitive::bool> {
            self.in_order
        }
        /// Returns `in_order` by value, consuming `self`.
        pub fn into_in_order(self,) -> ::core::option::Option< ::core::primitive::bool> {
            self.in_order
        }
        /// Sets `in_order` and returns `self`.
        #[must_use]
        pub const fn with_in_order(mut self, __vitrina_value: ::core::primitive::bool) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::bool> >();
            self.in_order = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl ::vitrina::Viewable for QuerySearchArgs {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for QuerySearchArgs {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for QuerySearchArgs {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for QuerySearchArgs {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for QuerySearchArgs {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for QuerySearchArgs {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
