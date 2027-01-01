#[cfg_attr(
    not(doctest),
    doc = "The scope of this tree's `vitrina::Nullness` impls.\n\nA type that Rust code passes to a parameter bounded by `vitrina::Nullness`, and that this tree\ndoes not implement, takes `impl vitrina::Nullness<Scope> for MyType { type NonNull = Self; }`\nin this crate, or in the crate that defines `MyType`."
)]
#[allow(rustdoc::all)]
pub enum Scope {}
pub mod app {
    #[derive(Debug, Clone)]
    pub struct Price {
        amount: crate::facts_types::Cents,
    }
    impl Price {
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_0() -> crate::facts_types::Cents {
            const { crate::facts_types::cents("5") }
        }
        /// Creates a new `Price`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self { amount: Self::__vitrina_ctor_0_0(), }
        }
        /// Returns a copy of `amount`.
        pub const fn amount(&self,) -> crate::facts_types::Cents {
            self.amount
        }
        /// Returns `amount` by value, consuming `self`.
        pub fn into_amount(self,) -> crate::facts_types::Cents {
            self.amount
        }
        /// Sets `amount` and returns `self`.
        #[must_use]
        pub const fn with_amount(mut self, __vitrina_value: crate::facts_types::Cents) -> Self {
            self.amount = __vitrina_value;
            self
        }
    }
    impl ::vitrina::Viewable for Price {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Price {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Price {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Price {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Price {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Price {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    #[allow(clippy::mutable_key_type)]
    pub struct Page {
        home: crate::facts_types::Url,
        price: crate::facts_types::Cents,
        tagged: crate::facts_types::Tagged< ::core::primitive::i32> ,
        table: crate::facts_types::Table< ::packvec::Utf8Bytes, ::core::primitive::i32> ,
    }
    #[allow(clippy::mutable_key_type)]
    impl Page {
        #[inline(always)]
        fn __vitrina_ctor_0_0() -> crate::facts_types::Url {
            crate::facts_types::url("https://a.example")
        }
        #[inline(always)]
        fn __vitrina_ctor_0_1() -> crate::facts_types::Cents {
            const { crate::facts_types::cents("5") }
        }
        #[inline(always)]
        fn __vitrina_ctor_0_2() -> crate::facts_types::Tagged< ::core::primitive::i32> {
            crate::facts_types::tagged("x")
        }
        /// Creates a new `Page`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `home` is not `const`.
        pub fn new(
            table: crate::facts_types::Table< ::packvec::Utf8Bytes, ::core::primitive::i32>
        ) -> Self {
            Self {
                home: Self::__vitrina_ctor_0_0(),
                price: Self::__vitrina_ctor_0_1(),
                tagged: Self::__vitrina_ctor_0_2(),
                table,
            }
        }
        /// Returns the pinned view of `home`.
        pub fn home(&self,) -> & ::core::primitive::str {
            crate::facts_types::Url::as_str(&self.home)
        }
        /// Returns `home` by value, consuming `self`.
        pub fn into_home(self,) -> crate::facts_types::Url {
            self.home
        }
        /// Sets `home` and returns `self`.
        #[must_use]
        pub fn with_home(mut self, __vitrina_value: crate::facts_types::Url) -> Self {
            self.home = __vitrina_value;
            self
        }
        /// Returns a copy of `price`.
        pub const fn price(&self,) -> crate::facts_types::Cents {
            self.price
        }
        /// Returns `price` by value, consuming `self`.
        pub fn into_price(self,) -> crate::facts_types::Cents {
            self.price
        }
        /// Sets `price` and returns `self`.
        #[must_use]
        pub const fn with_price(mut self, __vitrina_value: crate::facts_types::Cents) -> Self {
            self.price = __vitrina_value;
            self
        }
        /// Returns a reference to `tagged`.
        pub const fn tagged(&self,) -> &crate::facts_types::Tagged< ::core::primitive::i32> {
            &self.tagged
        }
        /// Returns `tagged` by value, consuming `self`.
        pub fn into_tagged(self,) -> crate::facts_types::Tagged< ::core::primitive::i32> {
            self.tagged
        }
        /// Sets `tagged` and returns `self`.
        #[must_use]
        pub fn with_tagged(
            mut self,
            __vitrina_value: crate::facts_types::Tagged< ::core::primitive::i32>
        ) -> Self {
            self.tagged = __vitrina_value;
            self
        }
        /// Returns a reference to `table`.
        pub const fn table(&self,) -> &crate::facts_types::Table< ::packvec::Utf8Bytes, ::core::primitive::i32> {
            &self.table
        }
        /// Returns `table` by value, consuming `self`.
        pub fn into_table(self,) -> crate::facts_types::Table< ::packvec::Utf8Bytes, ::core::primitive::i32> {
            self.table
        }
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::Viewable for Page {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ViewableMut for Page {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewable for Page {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewableMut for Page {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewable for Page {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewableMut for Page {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
