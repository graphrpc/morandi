#[cfg_attr(
    not(doctest),
    doc = "The scope of this tree's `vitrina::Nullness` impls.\n\nA type that Rust code passes to a parameter bounded by `vitrina::Nullness`, and that this tree\ndoes not implement, takes `impl vitrina::Nullness<Scope> for MyType { type NonNull = Self; }`\nin this crate, or in the crate that defines `MyType`."
)]
#[allow(rustdoc::all)]
pub enum Scope {}
impl ::vitrina::Nullness<self::Scope> for self::app::User {
    type NonNull = Self;
}
impl ::vitrina::Nullness<self::Scope> for self::app::Color {
    type NonNull = Self;
}
pub mod app {
    /// The ids of what was found, in order.
    pub type Ids = ::std::vec::Vec< ::packvec::Utf8Bytes> ;
    pub type Dict<K, V> = ::std::collections::HashMap<K, V> ;
    /// One that reads its parameter both ways.
    pub type Both<T> = ::std::collections::HashMap< <T as ::vitrina::Nullness<super::Scope> > ::NonNull, T> ;
    pub type Same<T> = T;
    pub type Named<V = ::core::option::Option< ::core::primitive::i32> > = ::std::collections::HashMap< ::packvec::Utf8Bytes, V> ;
    #[allow(non_camel_case_types)]
    pub type color_map = ::std::vec::Vec<super::app::Color> ;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Color {
        Red,
        Green,
    }
    impl Color {
        /// Returns whether `self` is `Red`.
        pub const fn is_red(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Red)
        }
        /// Returns whether `self` is `Green`.
        pub const fn is_green(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Green)
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            match *self {
                Self::Red => "RED",
                Self::Green => "GREEN",
            }
        }
    }
    impl ::vitrina::Viewable for Color where Self: ::core::marker::Copy {
        type View<'a> = Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            *self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> { self }
    }
    impl ::vitrina::ViewableMut for Color where Self: ::core::marker::Copy {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> { self }
    }
    impl ::vitrina::ConstViewable for Color where Self: ::core::marker::Copy {
        type Viewer = ::vitrina::CopyViewer<Self> ;
        const VIEWER: ::vitrina::CopyViewer<Self> = ::vitrina::CopyViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Color where Self: ::core::marker::Copy {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Color where Self: ::core::marker::Copy {
        type OptionViewer = ::vitrina::OptionCopyViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionCopyViewer<Self> = ::vitrina::OptionCopyViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Color where Self: ::core::marker::Copy {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct User {
        id: ::packvec::Utf8Bytes,
    }
    impl User {
        /// Creates a new `User`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(id: ::packvec::Utf8Bytes) -> Self {
            Self { id, }
        }
        /// Returns the pinned view of `id`.
        pub fn id(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        /// Returns `id` by value, consuming `self`.
        pub fn into_id(self,) -> ::packvec::Utf8Bytes { self.id }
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
    pub struct Page<T: ::vitrina::Nullness<super::Scope> > {
        first: T::NonNull,
        maybe: T,
        __phantom: ::core::marker::PhantomData<fn() -> (T, T::NonNull)> ,
    }
    impl<T: ::vitrina::Nullness<super::Scope> > Page<T> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_first: T::NonNull,
            __vitrina_maybe: T
        ) -> Self where T::NonNull: ::core::marker::Sized, T: ::core::marker::Sized {
            Self {
                first: __vitrina_first,
                maybe: __vitrina_maybe,
                __phantom: ::core::marker::PhantomData,
            }
        }
        /// Creates a new `Page`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            first: T::NonNull,
            maybe: T
        ) -> Self where T::NonNull: ::core::marker::Sized, T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(first, maybe)
        }
        /// Returns a reference to `first`.
        pub const fn first(&self,) -> &T::NonNull {
            &self.first
        }
        /// Returns `first` by value, consuming `self`.
        pub fn into_first(self,) -> T::NonNull
        where
            T::NonNull: ::core::marker::Sized,
            Self: ::core::marker::Sized {
            self.first
        }
        /// Returns a reference to `maybe`.
        pub const fn maybe(&self,) -> &T {
            &self.maybe
        }
        /// Returns `maybe` by value, consuming `self`.
        pub fn into_maybe(self,) -> T where T: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.maybe
        }
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::Viewable for Page<T> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ViewableMut for Page<T> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstViewable for Page<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstViewableMut for Page<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstOptionViewable
    for Page<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstOptionViewableMut
    for Page<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    /// No field names it.
    pub type Users = super::app::Page< ::core::option::Option<super::app::User> > ;
    pub type Q<T> = super::app::Page<T> ;
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum Found {
        Users(super::app::Page< ::core::option::Option<super::app::User> >),
        QColor(super::app::Page< ::core::option::Option<super::app::Color> >),
    }
    #[allow(clippy::large_enum_variant)]
    impl Found {
        /// Returns whether `self` is `Users`.
        pub const fn is_users(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Users(..))
        }
        /// Returns whether `self` is `QColor`.
        pub const fn is_q_color(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::QColor(..))
        }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for Found {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ViewableMut for Found {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewable for Found {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for Found {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for Found {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for Found {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    #[allow(clippy::mutable_key_type)]
    pub struct Query {
        ids: ::core::option::Option< ::std::vec::Vec< ::packvec::Utf8Bytes> > ,
        one: ::std::vec::Vec< ::packvec::Utf8Bytes> ,
        counts: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32> ,
        found: ::core::option::Option<super::app::Found> ,
    }
    #[allow(clippy::mutable_key_type)]
    impl Query {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_one: ::std::vec::Vec< ::packvec::Utf8Bytes> ,
            __vitrina_counts: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32>
        ) -> Self {
            Self {
                ids: ::core::option::Option::None,
                one: __vitrina_one,
                counts: __vitrina_counts,
                found: ::core::option::Option::None,
            }
        }
        /// Creates a new `Query`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            one: ::std::vec::Vec< ::packvec::Utf8Bytes> ,
            counts: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32>
        ) -> Self {
            Self::__vitrina_ctor_0(one, counts)
        }
        /// Returns the pinned view of `ids`.
        #[allow(clippy::unnecessary_unwrap)]
        pub const fn ids(&self,) -> ::core::option::Option< &[::packvec::Utf8Bytes]> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec< ::packvec::Utf8Bytes> > >();
            if ::core::option::Option::is_some(&self.ids) {
                ::core::option::Option::Some(
                    ::std::vec::Vec::as_slice(
                        ::core::option::Option::unwrap(::core::option::Option::as_ref(&self.ids))
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `ids` by value, consuming `self`.
        pub fn into_ids(self,) -> ::core::option::Option< ::std::vec::Vec< ::packvec::Utf8Bytes> > {
            self.ids
        }
        /// Sets `ids` and returns `self`.
        #[must_use]
        pub fn with_ids(mut self, __vitrina_value: ::std::vec::Vec< ::packvec::Utf8Bytes>) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec< ::packvec::Utf8Bytes> > >();
            self.ids = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns the pinned view of `one`.
        pub const fn one(&self,) -> &[::packvec::Utf8Bytes] {
            ::std::vec::Vec::as_slice(&self.one)
        }
        /// Returns `one` by value, consuming `self`.
        pub fn into_one(self,) -> ::std::vec::Vec< ::packvec::Utf8Bytes> {
            self.one
        }
        /// Returns a reference to `counts`.
        pub const fn counts(&self,) -> & ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32> {
            &self.counts
        }
        /// Returns `counts` by value, consuming `self`.
        pub fn into_counts(self,) -> ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32> {
            self.counts
        }
        /// Returns `found` as an `Option` of a reference.
        pub const fn found(&self,) -> ::core::option::Option< &super::app::Found> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Found> >();
            ::core::option::Option::as_ref(&self.found)
        }
        /// Returns `found` by value, consuming `self`.
        pub fn into_found(self,) -> ::core::option::Option<super::app::Found> {
            self.found
        }
        /// Sets `found` and returns `self`.
        #[must_use]
        pub fn with_found(mut self, __vitrina_value: super::app::Found) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Found> >();
            self.found = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    #[allow(clippy::mutable_key_type)]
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
    #[allow(clippy::mutable_key_type)]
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
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewable for Query {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewableMut for Query {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewable for Query {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewableMut for Query {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
