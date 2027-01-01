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
impl ::vitrina::Nullness<self::Scope> for ::core::primitive::i32 {
    type NonNull = Self;
}
impl ::vitrina::Nullness<self::Scope> for ::std::string::String {
    type NonNull = Self;
}
impl<T: ::vitrina::Nullness<self::Scope> > ::vitrina::Nullness<self::Scope>
for self::app::Page<T> {
    type NonNull = Self;
}
impl<T> ::vitrina::Nullness<self::Scope> for self::app::Wrap<T> {
    type NonNull = Self;
}
impl<A0> ::vitrina::Nullness<self::Scope> for ::std::vec::Vec<A0> {
    type NonNull = Self;
}
impl<A0, A1> ::vitrina::Nullness<self::Scope> for ::std::collections::HashMap<A0, A1> {
    type NonNull = Self;
}
pub mod app {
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
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Color {
        Red,
    }
    impl Color {
        /// Returns whether `self` is `Red`.
        pub const fn is_red(&self,) -> ::core::primitive::bool {
            true
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            match *self {
                Self::Red => "RED",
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
    pub struct Range<T = ::core::option::Option< ::core::primitive::i32> > {
        max: T,
        __phantom: ::core::marker::PhantomData<fn() -> (T,)> ,
    }
    impl<T> Range<T> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_max: T) -> Self where T: ::core::marker::Sized {
            Self { max: __vitrina_max, __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Range`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// `max`: its default in the schema is `10`.
        pub const fn new(max: T) -> Self where T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(max)
        }
        /// Returns a reference to `max`.
        pub const fn max(&self,) -> &T {
            &self.max
        }
        /// Returns `max` by value, consuming `self`.
        pub fn into_max(self,) -> T where T: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.max
        }
    }
    impl<T> ::vitrina::Viewable for Range<T> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<T> ::vitrina::ViewableMut for Range<T> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<T> ::vitrina::ConstViewable for Range<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T> ::vitrina::ConstViewableMut for Range<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewable for Range<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewableMut for Range<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Q {
        r: ::core::option::Option<super::app::Range< ::core::option::Option< ::core::primitive::i32> > > ,
    }
    impl Q {
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_0() -> ::core::option::Option<super::app::Range< ::core::option::Option< ::core::primitive::i32> > > {
            ::core::option::Option::Some(
                super::app::Range:: < ::core::option::Option< ::core::primitive::i32> > ::new(
                    ::core::option::Option::Some(10i32)
                )
            )
        }
        /// Creates a new `Q`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self { r: Self::__vitrina_ctor_0_0(), }
        }
        /// Returns `r` as an `Option` of a reference.
        pub const fn r(
            &self,
        ) -> ::core::option::Option< &super::app::Range< ::core::option::Option< ::core::primitive::i32> > > {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Range< ::core::option::Option< ::core::primitive::i32> > > >();
            ::core::option::Option::as_ref(&self.r)
        }
        /// Returns `r` by value, consuming `self`.
        pub fn into_r(
            self,
        ) -> ::core::option::Option<super::app::Range< ::core::option::Option< ::core::primitive::i32> > > {
            self.r
        }
        /// Sets `r` and returns `self`.
        #[must_use]
        pub fn with_r(
            mut self,
            __vitrina_value: super::app::Range< ::core::option::Option< ::core::primitive::i32> >
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Range< ::core::option::Option< ::core::primitive::i32> > > >();
            self.r = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `r` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub fn maybe_with_r(
            mut self,
            __vitrina_value: ::core::option::Option<super::app::Range< ::core::option::Option< ::core::primitive::i32> > >
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Range< ::core::option::Option< ::core::primitive::i32> > > >();
            self.r = __vitrina_value;
            self
        }
    }
    impl ::vitrina::Viewable for Q {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Q {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Q {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Q {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Q {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Q {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Query {
        a: super::app::Page< ::core::option::Option<super::app::User> > ,
        b: super::app::Page<super::app::User> ,
        c: super::app::Page< ::core::option::Option<super::app::Color> > ,
        d: super::app::Page< ::core::option::Option< ::core::primitive::i32> > ,
        e: super::app::Page< ::core::option::Option< ::std::string::String> > ,
        f: super::app::Page< ::core::option::Option<super::app::Page< ::core::option::Option<super::app::User> > > > ,
        h: super::app::Page< ::core::option::Option<super::app::Wrap< ::core::option::Option<super::app::User> > > > ,
        i: super::app::Page< ::std::vec::Vec< ::core::option::Option<super::app::User> > > ,
        l: super::app::Page< ::core::option::Option< ::std::collections::HashMap< ::std::string::String, ::core::option::Option< ::core::primitive::i32> > > > ,
    }
    impl Query {
        /// Creates a new `Query`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::too_many_arguments)]
        pub const fn new(
            a: super::app::Page< ::core::option::Option<super::app::User> > ,
            b: super::app::Page<super::app::User> ,
            c: super::app::Page< ::core::option::Option<super::app::Color> > ,
            d: super::app::Page< ::core::option::Option< ::core::primitive::i32> > ,
            e: super::app::Page< ::core::option::Option< ::std::string::String> > ,
            f: super::app::Page< ::core::option::Option<super::app::Page< ::core::option::Option<super::app::User> > > > ,
            h: super::app::Page< ::core::option::Option<super::app::Wrap< ::core::option::Option<super::app::User> > > > ,
            i: super::app::Page< ::std::vec::Vec< ::core::option::Option<super::app::User> > > ,
            l: super::app::Page< ::core::option::Option< ::std::collections::HashMap< ::std::string::String, ::core::option::Option< ::core::primitive::i32> > > >
        ) -> Self {
            Self { a, b, c, d, e, f, h, i, l, }
        }
        /// Returns a reference to `a`.
        pub const fn a(&self,) -> &super::app::Page< ::core::option::Option<super::app::User> > {
            &self.a
        }
        /// Returns `a` by value, consuming `self`.
        pub fn into_a(self,) -> super::app::Page< ::core::option::Option<super::app::User> > {
            self.a
        }
        /// Returns a reference to `b`.
        pub const fn b(&self,) -> &super::app::Page<super::app::User> {
            &self.b
        }
        /// Returns `b` by value, consuming `self`.
        pub fn into_b(self,) -> super::app::Page<super::app::User> {
            self.b
        }
        /// Returns a reference to `c`.
        pub const fn c(&self,) -> &super::app::Page< ::core::option::Option<super::app::Color> > {
            &self.c
        }
        /// Returns `c` by value, consuming `self`.
        pub fn into_c(self,) -> super::app::Page< ::core::option::Option<super::app::Color> > {
            self.c
        }
        /// Returns a reference to `d`.
        pub const fn d(
            &self,
        ) -> &super::app::Page< ::core::option::Option< ::core::primitive::i32> > {
            &self.d
        }
        /// Returns `d` by value, consuming `self`.
        pub fn into_d(
            self,
        ) -> super::app::Page< ::core::option::Option< ::core::primitive::i32> > {
            self.d
        }
        /// Returns a reference to `e`.
        pub const fn e(
            &self,
        ) -> &super::app::Page< ::core::option::Option< ::std::string::String> > {
            &self.e
        }
        /// Returns `e` by value, consuming `self`.
        pub fn into_e(self,) -> super::app::Page< ::core::option::Option< ::std::string::String> > {
            self.e
        }
        /// Returns a reference to `f`.
        pub const fn f(
            &self,
        ) -> &super::app::Page< ::core::option::Option<super::app::Page< ::core::option::Option<super::app::User> > > > {
            &self.f
        }
        /// Returns `f` by value, consuming `self`.
        pub fn into_f(
            self,
        ) -> super::app::Page< ::core::option::Option<super::app::Page< ::core::option::Option<super::app::User> > > > {
            self.f
        }
        /// Returns a reference to `h`.
        pub const fn h(
            &self,
        ) -> &super::app::Page< ::core::option::Option<super::app::Wrap< ::core::option::Option<super::app::User> > > > {
            &self.h
        }
        /// Returns `h` by value, consuming `self`.
        pub fn into_h(
            self,
        ) -> super::app::Page< ::core::option::Option<super::app::Wrap< ::core::option::Option<super::app::User> > > > {
            self.h
        }
        /// Returns a reference to `i`.
        pub const fn i(
            &self,
        ) -> &super::app::Page< ::std::vec::Vec< ::core::option::Option<super::app::User> > > {
            &self.i
        }
        /// Returns `i` by value, consuming `self`.
        pub fn into_i(
            self,
        ) -> super::app::Page< ::std::vec::Vec< ::core::option::Option<super::app::User> > > {
            self.i
        }
        /// Returns a reference to `l`.
        pub const fn l(
            &self,
        ) -> &super::app::Page< ::core::option::Option< ::std::collections::HashMap< ::std::string::String, ::core::option::Option< ::core::primitive::i32> > > > {
            &self.l
        }
        /// Returns `l` by value, consuming `self`.
        pub fn into_l(
            self,
        ) -> super::app::Page< ::core::option::Option< ::std::collections::HashMap< ::std::string::String, ::core::option::Option< ::core::primitive::i32> > > > {
            self.l
        }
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
