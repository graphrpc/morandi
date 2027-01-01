#[cfg_attr(
    not(doctest),
    doc = "The scope of this tree's `vitrina::Nullness` impls.\n\nA type that Rust code passes to a parameter bounded by `vitrina::Nullness`, and that this tree\ndoes not implement, takes `impl vitrina::Nullness<Scope> for MyType { type NonNull = Self; }`\nin this crate, or in the crate that defines `MyType`."
)]
#[allow(rustdoc::all)]
pub enum Scope {}
/// The name of an object type, asked of a value of it or of any trait object.
pub trait Typename {
    /// The name of this value's object type in the schema.
    fn typename(&self) -> &'static ::core::primitive::str;
}
pub mod app {
    /// What a log can keep.
    pub trait Kept {}
    impl super::app::Kept for super::app::ListingValue {}
    impl super::app::Kept for super::app::Here {}
    impl<T> super::app::Kept for super::app::Page<T> {}
    impl super::app::Kept for super::app::Level {}
    impl super::app::Kept for super::app::Search {}
    impl super::app::Kept for ::core::primitive::u64 {}
    impl super::app::Kept for super::app::inner::There {}
    pub trait Sealed: super::app::Kept {}
    impl super::app::Sealed for super::app::Level {}
    /// An interface in another module than one of its implementors.
    pub trait Listing: super::Typename + super::app::Kept {
        /// The users it lists, as each module spells their type.
        fn users(&self) -> &[super::app::User];
        fn first(&self) -> ::core::option::Option< &super::app::User> ;
    }
    /// What every object that implements `Listing` has and no trait object can carry.
    pub trait ListingExt: super::app::Listing {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    /// An interface in another module than one of its implementors.
    ///
    /// A value of any object type that implements `Listing`.
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum ListingValue {
        Here(super::app::Here),
        There(super::app::inner::There),
    }
    #[allow(clippy::large_enum_variant)]
    impl ListingValue {
        /// Returns whether `self` is `Here`.
        pub const fn is_here(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Here(..))
        }
        /// Returns whether `self` is `There`.
        pub const fn is_there(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::There(..))
        }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for ListingValue {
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
    impl ::vitrina::ViewableMut for ListingValue {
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
    impl ::vitrina::ConstViewable for ListingValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for ListingValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for ListingValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for ListingValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::ListingValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::ListingValue::Here(__value) => super::Typename::typename(__value),
                super::app::ListingValue::There(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Listing for super::app::ListingValue {
        fn users(&self) -> &[super::app::User] {
            match self {
                super::app::ListingValue::Here(__value) => super::app::Listing::users(__value),
                super::app::ListingValue::There(__value) => super::app::Listing::users(__value),
            }
        }
        fn first(&self) -> ::core::option::Option< &super::app::User> {
            match self {
                super::app::ListingValue::Here(__value) => super::app::Listing::first(__value),
                super::app::ListingValue::There(__value) => super::app::Listing::first(__value),
            }
        }
    }
    #[derive(Debug, Clone)]
    pub struct User {
        name: ::core::option::Option< ::packvec::Utf8Bytes> ,
    }
    impl User {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { name: ::core::option::Option::None, }
        }
        /// Creates a new `User`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns the pinned view of `name`.
        #[allow(clippy::unnecessary_unwrap)]
        pub fn name(&self,) -> ::core::option::Option< & ::core::primitive::str> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            if ::core::option::Option::is_some(&self.name) {
                ::core::option::Option::Some(
                    < ::packvec::Utf8Bytes> ::as_str(
                        ::core::option::Option::unwrap(::core::option::Option::as_ref(&self.name))
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `name` by value, consuming `self`.
        pub fn into_name(self,) -> ::core::option::Option< ::packvec::Utf8Bytes> {
            self.name
        }
        /// Sets `name` and returns `self`.
        #[must_use]
        pub fn with_name(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            self.name = ::core::option::Option::Some(__vitrina_value);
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
    pub struct Here {
        users: ::std::vec::Vec<super::app::User> ,
        first: ::core::option::Option<super::app::User> ,
    }
    impl Here {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_users: ::std::vec::Vec<super::app::User>) -> Self {
            Self { users: __vitrina_users, first: ::core::option::Option::None, }
        }
        /// Creates a new `Here`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(users: ::std::vec::Vec<super::app::User>) -> Self {
            Self::__vitrina_ctor_0(users)
        }
        /// Returns the pinned view of `users`.
        pub const fn users(&self,) -> &[super::app::User] {
            ::std::vec::Vec::as_slice(&self.users)
        }
        /// Returns `users` by value, consuming `self`.
        pub fn into_users(self,) -> ::std::vec::Vec<super::app::User> {
            self.users
        }
        /// Returns `first` as an `Option` of a reference.
        pub const fn first(&self,) -> ::core::option::Option< &super::app::User> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::User> >();
            ::core::option::Option::as_ref(&self.first)
        }
        /// Returns `first` by value, consuming `self`.
        pub fn into_first(self,) -> ::core::option::Option<super::app::User> {
            self.first
        }
        /// Sets `first` and returns `self`.
        #[must_use]
        pub fn with_first(mut self, __vitrina_value: super::app::User) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::User> >();
            self.first = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl ::vitrina::Viewable for Here {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Here {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Here {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Here {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Here {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Here {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::Here {
        fn typename(&self) -> &'static ::core::primitive::str {
            "Here"
        }
    }
    impl super::app::Listing for super::app::Here {
        fn users(&self) -> &[super::app::User] {
            ::std::vec::Vec::as_slice(&self.users)
        }
        fn first(&self) -> ::core::option::Option< &super::app::User> {
            ::core::option::Option::as_ref(&self.first)
        }
    }
    impl super::app::ListingExt for super::app::Here {
        const TYPENAME: &'static ::core::primitive::str = "Here";
        type Value = super::app::ListingValue;
        fn into_value(self) -> super::app::ListingValue {
            super::app::ListingValue::Here(self)
        }
    }
    #[derive(Debug, Clone)]
    pub struct Page<T> {
        item: T,
        __phantom: ::core::marker::PhantomData<fn() -> (T,)> ,
    }
    impl<T> Page<T> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_item: T) -> Self where T: ::core::marker::Sized {
            Self { item: __vitrina_item, __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Page`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(item: T) -> Self where T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(item)
        }
        /// Returns a reference to `item`.
        pub const fn item(&self,) -> &T {
            &self.item
        }
        /// Returns `item` by value, consuming `self`.
        pub fn into_item(self,) -> T where T: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.item
        }
    }
    impl<T> ::vitrina::Viewable for Page<T> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<T> ::vitrina::ViewableMut for Page<T> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<T> ::vitrina::ConstViewable for Page<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T> ::vitrina::ConstViewableMut for Page<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewable for Page<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewableMut for Page<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Level {
        Low,
        High,
    }
    impl Level {
        /// Returns whether `self` is `Low`.
        pub const fn is_low(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Low)
        }
        /// Returns whether `self` is `High`.
        pub const fn is_high(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::High)
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            match *self {
                Self::Low => "LOW",
                Self::High => "HIGH",
            }
        }
    }
    impl ::vitrina::Viewable for Level where Self: ::core::marker::Copy {
        type View<'a> = Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            *self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> { self }
    }
    impl ::vitrina::ViewableMut for Level where Self: ::core::marker::Copy {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> { self }
    }
    impl ::vitrina::ConstViewable for Level where Self: ::core::marker::Copy {
        type Viewer = ::vitrina::CopyViewer<Self> ;
        const VIEWER: ::vitrina::CopyViewer<Self> = ::vitrina::CopyViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Level where Self: ::core::marker::Copy {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Level where Self: ::core::marker::Copy {
        type OptionViewer = ::vitrina::OptionCopyViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionCopyViewer<Self> = ::vitrina::OptionCopyViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Level where Self: ::core::marker::Copy {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Search {
        text: ::packvec::Utf8Bytes,
    }
    impl Search {
        /// Creates a new `Search`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(text: ::packvec::Utf8Bytes) -> Self {
            Self { text, }
        }
        /// Returns the pinned view of `text`.
        pub fn text(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.text)
        }
        /// Returns `text` by value, consuming `self`.
        pub fn into_text(self,) -> ::packvec::Utf8Bytes { self.text }
    }
    impl ::vitrina::Viewable for Search {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Search {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Search {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Search {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Search {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Search {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    pub mod inner {
        #[derive(Debug, Clone)]
        pub struct There {
            users: ::std::vec::Vec<super::super::app::User> ,
            first: ::core::option::Option<super::super::app::User> ,
        }
        impl There {
            #[inline(always)]
            #[allow(clippy::too_many_arguments)]
            const fn __vitrina_ctor_0(
                __vitrina_users: ::std::vec::Vec<super::super::app::User>
            ) -> Self {
                Self { users: __vitrina_users, first: ::core::option::Option::None, }
            }
            /// Creates a new `There`.
            ///
            /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
            pub const fn new(users: ::std::vec::Vec<super::super::app::User>) -> Self {
                Self::__vitrina_ctor_0(users)
            }
            /// Returns the pinned view of `users`.
            pub const fn users(&self,) -> &[super::super::app::User] {
                ::std::vec::Vec::as_slice(&self.users)
            }
            /// Returns `users` by value, consuming `self`.
            pub fn into_users(self,) -> ::std::vec::Vec<super::super::app::User> {
                self.users
            }
            /// Returns `first` as an `Option` of a reference.
            pub const fn first(&self,) -> ::core::option::Option< &super::super::app::User> {
                ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::super::app::User> >();
                ::core::option::Option::as_ref(&self.first)
            }
            /// Returns `first` by value, consuming `self`.
            pub fn into_first(self,) -> ::core::option::Option<super::super::app::User> {
                self.first
            }
            /// Sets `first` and returns `self`.
            #[must_use]
            pub fn with_first(mut self, __vitrina_value: super::super::app::User) -> Self {
                ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::super::app::User> >();
                self.first = ::core::option::Option::Some(__vitrina_value);
                self
            }
        }
        impl ::vitrina::Viewable for There {
            type View<'a> = &'a Self where Self: 'a;
            type Ref<'a> = &'a Self where Self: 'a;
            fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
                self
            }
            fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
                self
            }
        }
        impl ::vitrina::ViewableMut for There {
            type ViewMut<'a> = &'a mut Self where Self: 'a;
            type RefMut<'a> = &'a mut Self where Self: 'a;
            fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
                self
            }
            fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
                self
            }
        }
        impl ::vitrina::ConstViewable for There {
            type Viewer = ::vitrina::RefViewer<Self> ;
            const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
        }
        impl ::vitrina::ConstViewableMut for There {
            type ViewerMut = ::vitrina::RefMutViewer<Self> ;
            const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
        }
        impl ::vitrina::ConstOptionViewable for There {
            type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
            const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
        }
        impl ::vitrina::ConstOptionViewableMut for There {
            type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
            const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
        }
        impl super::super::Typename for super::super::app::inner::There {
            fn typename(&self) -> &'static ::core::primitive::str {
                "There"
            }
        }
        impl super::super::app::Listing for super::super::app::inner::There {
            fn users(&self) -> &[super::super::app::User] {
                ::std::vec::Vec::as_slice(&self.users)
            }
            fn first(&self) -> ::core::option::Option< &super::super::app::User> {
                ::core::option::Option::as_ref(&self.first)
            }
        }
        impl super::super::app::ListingExt for super::super::app::inner::There {
            const TYPENAME: &'static ::core::primitive::str = "There";
            type Value = super::super::app::ListingValue;
            fn into_value(self) -> super::super::app::ListingValue {
                super::super::app::ListingValue::There(self)
            }
        }
    }
}
