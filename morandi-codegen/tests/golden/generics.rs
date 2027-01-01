#[cfg_attr(
    not(doctest),
    doc = "The scope of this tree's `vitrina::Nullness` impls.\n\nA type that Rust code passes to a parameter bounded by `vitrina::Nullness`, and that this tree\ndoes not implement, takes `impl vitrina::Nullness<Scope> for MyType { type NonNull = Self; }`\nin this crate, or in the crate that defines `MyType`."
)]
#[allow(rustdoc::all)]
pub enum Scope {}
impl ::vitrina::Nullness<self::Scope> for self::app::Color {
    type NonNull = Self;
}
pub mod app {
    /// Ordered by declaration, because a B-tree map or set of this schema keys on it.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub enum Color {
        Red,
        Blue,
    }
    impl Color {
        /// Returns whether `self` is `Red`.
        pub const fn is_red(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Red)
        }
        /// Returns whether `self` is `Blue`.
        pub const fn is_blue(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Blue)
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            match *self {
                Self::Red => "RED",
                Self::Blue => "BLUE",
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
    pub struct Page<T: ::vitrina::Nullness<super::Scope> > {
        first: T::NonNull,
        maybe: T,
        items: ::std::vec::Vec<T> ,
        __phantom: ::core::marker::PhantomData<fn() -> (T, T::NonNull)> ,
    }
    impl<T: ::vitrina::Nullness<super::Scope> > Page<T> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_first: T::NonNull,
            __vitrina_maybe: T,
            __vitrina_items: ::std::vec::Vec<T>
        ) -> Self where T::NonNull: ::core::marker::Sized, T: ::core::marker::Sized {
            Self {
                first: __vitrina_first,
                maybe: __vitrina_maybe,
                items: __vitrina_items,
                __phantom: ::core::marker::PhantomData,
            }
        }
        /// Creates a new `Page`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            first: T::NonNull,
            maybe: T,
            items: ::std::vec::Vec<T>
        ) -> Self where T::NonNull: ::core::marker::Sized, T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(first, maybe, items)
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
        /// Returns the pinned view of `items`.
        pub const fn items(&self,) -> &[T] {
            ::std::vec::Vec::as_slice(&self.items)
        }
        /// Returns `items` by value, consuming `self`.
        pub fn into_items(self,) -> ::std::vec::Vec<T> where Self: ::core::marker::Sized {
            self.items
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
    #[derive(Debug, Clone)]
    pub struct Wrap<T> {
        value: T,
        __phantom: ::core::marker::PhantomData<fn() -> (T,)> ,
    }
    impl<T> Wrap<T> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_value: T) -> Self where T: ::core::marker::Sized {
            Self { value: __vitrina_value, __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Wrap`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(value: T) -> Self where T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(value)
        }
        /// Returns a reference to `value`.
        pub const fn value(&self,) -> &T {
            &self.value
        }
        /// Returns `value` by value, consuming `self`.
        pub fn into_value(self,) -> T where T: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.value
        }
    }
    impl<T> ::vitrina::Viewable for Wrap<T> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<T> ::vitrina::ViewableMut for Wrap<T> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<T> ::vitrina::ConstViewable for Wrap<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T> ::vitrina::ConstViewableMut for Wrap<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewable for Wrap<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewableMut for Wrap<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Outer<U: ::vitrina::Nullness<super::Scope> > {
        p: ::core::option::Option<super::app::Page<U> > ,
        w: ::core::option::Option<super::app::Wrap<U::NonNull> > ,
        __phantom: ::core::marker::PhantomData<fn() -> (U, U::NonNull)> ,
    }
    impl<U: ::vitrina::Nullness<super::Scope> > Outer<U> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self {
                p: ::core::option::Option::None,
                w: ::core::option::Option::None,
                __phantom: ::core::marker::PhantomData,
            }
        }
        /// Creates a new `Outer`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns `p` as an `Option` of a reference.
        pub const fn p(&self,) -> ::core::option::Option< &super::app::Page<U> > {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Page<U> > >();
            ::core::option::Option::as_ref(&self.p)
        }
        /// Returns `p` by value, consuming `self`.
        pub fn into_p(
            self,
        ) -> ::core::option::Option<super::app::Page<U> > where Self: ::core::marker::Sized {
            self.p
        }
        /// Sets `p` and returns `self`.
        #[must_use]
        pub fn with_p(
            mut self,
            __vitrina_value: super::app::Page<U>
        ) -> Self where Self: ::core::marker::Sized {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Page<U> > >();
            self.p = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns `w` as an `Option` of a reference.
        pub const fn w(&self,) -> ::core::option::Option< &super::app::Wrap<U::NonNull> > {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Wrap<U::NonNull> > >();
            ::core::option::Option::as_ref(&self.w)
        }
        /// Returns `w` by value, consuming `self`.
        pub fn into_w(
            self,
        ) -> ::core::option::Option<super::app::Wrap<U::NonNull> > where Self: ::core::marker::Sized {
            self.w
        }
        /// Sets `w` and returns `self`.
        #[must_use]
        pub fn with_w(
            mut self,
            __vitrina_value: super::app::Wrap<U::NonNull>
        ) -> Self where Self: ::core::marker::Sized {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Wrap<U::NonNull> > >();
            self.w = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::Viewable for Outer<U> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ViewableMut for Outer<U> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstViewable for Outer<U> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstViewableMut for Outer<U> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstOptionViewable
    for Outer<U> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstOptionViewableMut
    for Outer<U> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Tree<T> {
        v: T,
        children: ::std::vec::Vec<super::app::Tree<T> > ,
        __phantom: ::core::marker::PhantomData<fn() -> (T,)> ,
    }
    impl<T> Tree<T> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_v: T,
            __vitrina_children: ::std::vec::Vec<super::app::Tree<T> >
        ) -> Self where T: ::core::marker::Sized {
            Self {
                v: __vitrina_v,
                children: __vitrina_children,
                __phantom: ::core::marker::PhantomData,
            }
        }
        /// Creates a new `Tree`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            v: T,
            children: ::std::vec::Vec<super::app::Tree<T> >
        ) -> Self where T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(v, children)
        }
        /// Returns a reference to `v`.
        pub const fn v(&self,) -> &T {
            &self.v
        }
        /// Returns `v` by value, consuming `self`.
        pub fn into_v(self,) -> T where T: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.v
        }
        /// Returns the pinned view of `children`.
        pub const fn children(&self,) -> &[super::app::Tree<T>] {
            ::std::vec::Vec::as_slice(&self.children)
        }
        /// Returns `children` by value, consuming `self`.
        pub fn into_children(
            self,
        ) -> ::std::vec::Vec<super::app::Tree<T> > where Self: ::core::marker::Sized {
            self.children
        }
    }
    impl<T> ::vitrina::Viewable for Tree<T> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<T> ::vitrina::ViewableMut for Tree<T> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<T> ::vitrina::ConstViewable for Tree<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T> ::vitrina::ConstViewableMut for Tree<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewable for Tree<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewableMut for Tree<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum Choice<T> {
        X(T),
    }
    #[allow(clippy::large_enum_variant)]
    impl<T> Choice<T> {
        /// Returns whether `self` is `X`.
        pub const fn is_x(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl<T> ::vitrina::Viewable for Choice<T> {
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
    impl<T> ::vitrina::ViewableMut for Choice<T> {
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
    impl<T> ::vitrina::ConstViewable for Choice<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl<T> ::vitrina::ConstViewableMut for Choice<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl<T> ::vitrina::ConstOptionViewable for Choice<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl<T> ::vitrina::ConstOptionViewableMut for Choice<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Index<K, V> {
        m: ::std::collections::HashMap<K, V> ,
        s: ::std::collections::BTreeSet<K> ,
        __phantom: ::core::marker::PhantomData<fn() -> (K, V)> ,
    }
    impl<K, V> Index<K, V> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_m: ::std::collections::HashMap<K, V> ,
            __vitrina_s: ::std::collections::BTreeSet<K>
        ) -> Self {
            Self { m: __vitrina_m, s: __vitrina_s, __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Index`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            m: ::std::collections::HashMap<K, V> ,
            s: ::std::collections::BTreeSet<K>
        ) -> Self {
            Self::__vitrina_ctor_0(m, s)
        }
        /// Returns a reference to `m`.
        pub const fn m(&self,) -> & ::std::collections::HashMap<K, V> {
            &self.m
        }
        /// Returns `m` by value, consuming `self`.
        pub fn into_m(self,) -> ::std::collections::HashMap<K, V> where Self: ::core::marker::Sized {
            self.m
        }
        /// Returns a reference to `s`.
        pub const fn s(&self,) -> & ::std::collections::BTreeSet<K> {
            &self.s
        }
        /// Returns `s` by value, consuming `self`.
        pub fn into_s(self,) -> ::std::collections::BTreeSet<K> where Self: ::core::marker::Sized {
            self.s
        }
    }
    impl<K, V> ::vitrina::Viewable for Index<K, V> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<K, V> ::vitrina::ViewableMut for Index<K, V> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<K, V> ::vitrina::ConstViewable for Index<K, V> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<K, V> ::vitrina::ConstViewableMut for Index<K, V> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<K, V> ::vitrina::ConstOptionViewable for Index<K, V> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<K, V> ::vitrina::ConstOptionViewableMut for Index<K, V> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Suffix<A, B, C = ::core::option::Option< ::core::primitive::i32> > {
        a: A,
        b: B,
        c: C,
        __phantom: ::core::marker::PhantomData<fn() -> (A, B, C)> ,
    }
    impl<A, B, C> Suffix<A, B, C> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_a: A,
            __vitrina_b: B,
            __vitrina_c: C
        ) -> Self where A: ::core::marker::Sized, B: ::core::marker::Sized, C: ::core::marker::Sized {
            Self {
                a: __vitrina_a,
                b: __vitrina_b,
                c: __vitrina_c,
                __phantom: ::core::marker::PhantomData,
            }
        }
        /// Creates a new `Suffix`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(a: A, b: B, c: C) -> Self
        where
            A: ::core::marker::Sized,
            B: ::core::marker::Sized,
            C: ::core::marker::Sized {
            Self::__vitrina_ctor_0(a, b, c)
        }
        /// Returns a reference to `a`.
        pub const fn a(&self,) -> &A {
            &self.a
        }
        /// Returns `a` by value, consuming `self`.
        pub fn into_a(self,) -> A where A: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.a
        }
        /// Returns a reference to `b`.
        pub const fn b(&self,) -> &B {
            &self.b
        }
        /// Returns `b` by value, consuming `self`.
        pub fn into_b(self,) -> B where B: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.b
        }
        /// Returns a reference to `c`.
        pub const fn c(&self,) -> &C {
            &self.c
        }
        /// Returns `c` by value, consuming `self`.
        pub fn into_c(self,) -> C where C: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.c
        }
    }
    impl<A, B, C> ::vitrina::Viewable for Suffix<A, B, C> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<A, B, C> ::vitrina::ViewableMut for Suffix<A, B, C> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<A, B, C> ::vitrina::ConstViewable for Suffix<A, B, C> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<A, B, C> ::vitrina::ConstViewableMut for Suffix<A, B, C> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<A, B, C> ::vitrina::ConstOptionViewable for Suffix<A, B, C> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<A, B, C> ::vitrina::ConstOptionViewableMut for Suffix<A, B, C> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    #[allow(non_camel_case_types)]
    pub struct Lowercase<t> {
        item: t,
        __phantom: ::core::marker::PhantomData<fn() -> (t,)> ,
    }
    #[allow(non_camel_case_types)]
    impl<t> Lowercase<t> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_item: t) -> Self where t: ::core::marker::Sized {
            Self { item: __vitrina_item, __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Lowercase`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(item: t) -> Self where t: ::core::marker::Sized {
            Self::__vitrina_ctor_0(item)
        }
        /// Returns a reference to `item`.
        pub const fn item(&self,) -> &t {
            &self.item
        }
        /// Returns `item` by value, consuming `self`.
        pub fn into_item(self,) -> t where t: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.item
        }
    }
    #[allow(non_camel_case_types)]
    impl<t> ::vitrina::Viewable for Lowercase<t> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    #[allow(non_camel_case_types)]
    impl<t> ::vitrina::ViewableMut for Lowercase<t> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    #[allow(non_camel_case_types)]
    impl<t> ::vitrina::ConstViewable for Lowercase<t> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(non_camel_case_types)]
    impl<t> ::vitrina::ConstViewableMut for Lowercase<t> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(non_camel_case_types)]
    impl<t> ::vitrina::ConstOptionViewable for Lowercase<t> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(non_camel_case_types)]
    impl<t> ::vitrina::ConstOptionViewableMut for Lowercase<t> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Ranked<K> {
        m: ::std::collections::BTreeMap<K, ::core::option::Option< ::core::primitive::i32> > ,
        __phantom: ::core::marker::PhantomData<fn() ->(K,)> ,
    }
    impl<K> Ranked<K> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_m: ::std::collections::BTreeMap<K, ::core::option::Option< ::core::primitive::i32> >
        ) -> Self {
            Self { m: __vitrina_m, __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Ranked`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            m: ::std::collections::BTreeMap<K, ::core::option::Option< ::core::primitive::i32> >
        ) -> Self {
            Self::__vitrina_ctor_0(m)
        }
        /// Returns a reference to `m`.
        pub const fn m(&self,) -> & ::std::collections::BTreeMap<K, ::core::option::Option< ::core::primitive::i32> > {
            &self.m
        }
        /// Returns `m` by value, consuming `self`.
        pub fn into_m(self,) -> ::std::collections::BTreeMap<K, ::core::option::Option< ::core::primitive::i32> >
        where
            Self: ::core::marker::Sized { self.m }
    }
    impl<K> ::vitrina::Viewable for Ranked<K> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<K> ::vitrina::ViewableMut for Ranked<K> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<K> ::vitrina::ConstViewable for Ranked<K> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<K> ::vitrina::ConstViewableMut for Ranked<K> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<K> ::vitrina::ConstOptionViewable for Ranked<K> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<K> ::vitrina::ConstOptionViewableMut for Ranked<K> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Query {
        a: super::app::Page< ::core::option::Option<super::app::Color> > ,
        b: super::app::Page<super::app::Color> ,
        r: super::app::Ranked<super::app::Color> ,
    }
    impl Query {
        /// Creates a new `Query`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            a: super::app::Page< ::core::option::Option<super::app::Color> > ,
            b: super::app::Page<super::app::Color> ,
            r: super::app::Ranked<super::app::Color>
        ) -> Self {
            Self { a, b, r, }
        }
        /// Returns a reference to `a`.
        pub const fn a(&self,) -> &super::app::Page< ::core::option::Option<super::app::Color> > {
            &self.a
        }
        /// Returns `a` by value, consuming `self`.
        pub fn into_a(self,) -> super::app::Page< ::core::option::Option<super::app::Color> > {
            self.a
        }
        /// Returns a reference to `b`.
        pub const fn b(&self,) -> &super::app::Page<super::app::Color> {
            &self.b
        }
        /// Returns `b` by value, consuming `self`.
        pub fn into_b(self,) -> super::app::Page<super::app::Color> {
            self.b
        }
        /// Returns a reference to `r`.
        pub const fn r(&self,) -> &super::app::Ranked<super::app::Color> {
            &self.r
        }
        /// Returns `r` by value, consuming `self`.
        pub fn into_r(self,) -> super::app::Ranked<super::app::Color> { self.r }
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
}
