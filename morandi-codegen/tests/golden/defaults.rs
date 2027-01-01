#[cfg_attr(
    not(doctest),
    doc = "The scope of this tree's `vitrina::Nullness` impls.\n\nA type that Rust code passes to a parameter bounded by `vitrina::Nullness`, and that this tree\ndoes not implement, takes `impl vitrina::Nullness<Scope> for MyType { type NonNull = Self; }`\nin this crate, or in the crate that defines `MyType`."
)]
#[allow(rustdoc::all)]
pub enum Scope {}
pub mod app {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Color {
        Red,
        #[deprecated(note = "use RED")]
        Old,
    }
    impl Color {
        /// Returns whether `self` is `Red`.
        pub const fn is_red(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Red)
        }
        /// Returns whether `self` is `Old`.
        #[deprecated(note = "use RED")]
        pub const fn is_old(&self,) -> ::core::primitive::bool {
            #[allow(deprecated)]
            { ::core::matches!(self, Self::Old) }
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            #[allow(deprecated)]
            {
                match *self {
                    Self::Red => "RED",
                    Self::Old => "OLD",
                }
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
    #[allow(clippy::large_enum_variant)]
    pub enum Pick {
        Id(::packvec::Utf8Bytes),
        Name(::packvec::Utf8Bytes),
    }
    #[allow(clippy::large_enum_variant)]
    impl Pick {
        /// Returns whether `self` is `Id`.
        pub const fn is_id(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Id(..))
        }
        /// Returns whether `self` is `Name`.
        pub const fn is_name(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Name(..))
        }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for Pick {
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
    impl ::vitrina::ViewableMut for Pick {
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
    impl ::vitrina::ConstViewable for Pick {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for Pick {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for Pick {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for Pick {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum Filter {
        Not(::std::boxed::Box<super::app::Filter>),
        Eq(::packvec::Utf8Bytes),
    }
    #[allow(clippy::large_enum_variant)]
    impl Filter {
        /// Returns whether `self` is `Not`.
        pub const fn is_not(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Not(..))
        }
        /// Returns whether `self` is `Eq`.
        pub const fn is_eq(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Eq(..))
        }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for Filter {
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
    impl ::vitrina::ViewableMut for Filter {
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
    impl ::vitrina::ConstViewable for Filter {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for Filter {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for Filter {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for Filter {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct P {
        a: ::core::option::Option< ::core::primitive::i32> ,
        b: ::core::primitive::i32,
        c: ::core::option::Option< ::core::primitive::i32> ,
        e: ::core::option::Option< ::core::primitive::i32> ,
    }
    impl P {
        #[inline(always)]
        fn __vitrina_ctor_0_0() -> ::core::option::Option< ::core::primitive::i32> {
            ::core::option::Option::Some(3i32)
        }
        #[inline(always)]
        fn __vitrina_ctor_0_3() -> ::core::option::Option< ::core::primitive::i32> {
            ::core::option::Option::Some(7i32)
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn __vitrina_ctor_0(__vitrina_b: ::core::primitive::i32) -> Self {
            Self {
                a: Self::__vitrina_ctor_0_0(),
                b: __vitrina_b,
                c: ::core::option::Option::None,
                e: Self::__vitrina_ctor_0_3(),
            }
        }
        /// Creates a new `P`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `e` is not `const`.
        pub fn new(b: ::core::primitive::i32) -> Self {
            Self::__vitrina_ctor_0(b)
        }
        /// Returns a copy of `a`.
        pub const fn a(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.a
        }
        /// Returns `a` by value, consuming `self`.
        pub fn into_a(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.a
        }
        /// Sets `a` and returns `self`.
        #[must_use]
        pub const fn with_a(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.a = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `a` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub const fn maybe_with_a(
            mut self,
            __vitrina_value: ::core::option::Option< ::core::primitive::i32>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.a = __vitrina_value;
            self
        }
        /// Returns a copy of `b`.
        pub const fn b(&self,) -> ::core::primitive::i32 {
            self.b
        }
        /// Returns `b` by value, consuming `self`.
        pub fn into_b(self,) -> ::core::primitive::i32 {
            self.b
        }
        /// Returns a copy of `c`.
        pub const fn c(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.c
        }
        /// Returns `c` by value, consuming `self`.
        pub fn into_c(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.c
        }
        /// Sets `c` and returns `self`.
        #[must_use]
        pub const fn with_c(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.c = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns a copy of `e`.
        pub const fn e(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.e
        }
        /// Returns `e` by value, consuming `self`.
        pub fn into_e(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.e
        }
        /// Sets `e` and returns `self`.
        #[must_use]
        pub const fn with_e(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.e = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `e` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub const fn maybe_with_e(
            mut self,
            __vitrina_value: ::core::option::Option< ::core::primitive::i32>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.e = __vitrina_value;
            self
        }
    }
    impl ::vitrina::Viewable for P {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for P {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for P {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for P {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for P {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for P {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    #[allow(clippy::mutable_key_type)]
    pub struct ConstDefaults {
        i: ::core::primitive::i32,
        nz: ::core::num::NonZero< ::core::primitive::u32> ,
        f: ::core::primitive::f32,
        id: ::packvec::Utf8Bytes,
        s: ::packvec::Utf8Bytes,
        b: ::packvec::Bytes,
        c: super::app::Color,
        old: super::app::Color,
        empty_list: ::std::vec::Vec< ::core::primitive::i32> ,
        empty_set: ::std::collections::BTreeSet< ::packvec::Utf8Bytes> ,
        empty_map: ::std::collections::BTreeMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> > ,
        pick: super::app::Pick,
        opt: ::core::option::Option< ::core::primitive::i32> ,
    }
    #[allow(clippy::mutable_key_type)]
    impl ConstDefaults {
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_0() -> ::core::primitive::i32 {
            10i32
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_1() -> ::core::num::NonZero< ::core::primitive::u32> {
            match ::core::num::NonZero:: < ::core::primitive::u32> ::new(5u32) {
                ::core::option::Option::Some(value) => value,
                ::core::option::Option::None => ::core::panic!("non-zero schema default was zero"),
            }
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_2() -> ::core::primitive::f32 {
            0.1f32
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_3() -> ::packvec::Utf8Bytes {
            < ::packvec::Utf8Bytes> ::from_static("7")
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_4() -> ::packvec::Utf8Bytes {
            < ::packvec::Utf8Bytes> ::from_static("hi")
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_5() -> ::packvec::Bytes {
            < ::packvec::Bytes> ::from_static(b"\0\xFF")
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_6() -> super::app::Color {
            super::app::Color::Red
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_7() -> super::app::Color {
            {
                #[allow(deprecated)]
                let value = super::app::Color::Old;
                value
            }
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_8() -> ::std::vec::Vec< ::core::primitive::i32> {
            ::std::vec::Vec::new()
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_9() -> ::std::collections::BTreeSet< ::packvec::Utf8Bytes> {
            ::std::collections::BTreeSet::new()
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_10() -> ::std::collections::BTreeMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> > {
            ::std::collections::BTreeMap::new()
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_11() -> super::app::Pick {
            super::app::Pick::Id(< ::packvec::Utf8Bytes> ::from_static("7"))
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_12() -> ::core::option::Option< ::core::primitive::i32> {
            ::core::option::Option::None
        }
        /// Creates a new `ConstDefaults`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self {
                i: Self::__vitrina_ctor_0_0(),
                nz: Self::__vitrina_ctor_0_1(),
                f: Self::__vitrina_ctor_0_2(),
                id: Self::__vitrina_ctor_0_3(),
                s: Self::__vitrina_ctor_0_4(),
                b: Self::__vitrina_ctor_0_5(),
                c: Self::__vitrina_ctor_0_6(),
                old: Self::__vitrina_ctor_0_7(),
                empty_list: Self::__vitrina_ctor_0_8(),
                empty_set: Self::__vitrina_ctor_0_9(),
                empty_map: Self::__vitrina_ctor_0_10(),
                pick: Self::__vitrina_ctor_0_11(),
                opt: Self::__vitrina_ctor_0_12(),
            }
        }
        /// Returns a copy of `i`.
        pub const fn i(&self,) -> ::core::primitive::i32 {
            self.i
        }
        /// Returns `i` by value, consuming `self`.
        pub fn into_i(self,) -> ::core::primitive::i32 {
            self.i
        }
        /// Sets `i` and returns `self`.
        #[must_use]
        pub const fn with_i(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            self.i = __vitrina_value;
            self
        }
        /// Returns a copy of `nz`.
        pub const fn nz(&self,) -> ::core::num::NonZero< ::core::primitive::u32> {
            self.nz
        }
        /// Returns `nz` by value, consuming `self`.
        pub fn into_nz(self,) -> ::core::num::NonZero< ::core::primitive::u32> {
            self.nz
        }
        /// Sets `nz` and returns `self`.
        #[must_use]
        pub const fn with_nz(
            mut self,
            __vitrina_value: ::core::num::NonZero< ::core::primitive::u32>
        ) -> Self {
            self.nz = __vitrina_value;
            self
        }
        /// Returns a copy of `f`.
        pub const fn f(&self,) -> ::core::primitive::f32 {
            self.f
        }
        /// Returns `f` by value, consuming `self`.
        pub fn into_f(self,) -> ::core::primitive::f32 {
            self.f
        }
        /// Sets `f` and returns `self`.
        #[must_use]
        pub const fn with_f(mut self, __vitrina_value: ::core::primitive::f32) -> Self {
            self.f = __vitrina_value;
            self
        }
        /// Returns the pinned view of `id`.
        pub fn id(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        /// Returns `id` by value, consuming `self`.
        pub fn into_id(self,) -> ::packvec::Utf8Bytes {
            self.id
        }
        /// Sets `id` and returns `self`.
        #[must_use]
        pub fn with_id(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            self.id = __vitrina_value;
            self
        }
        /// Returns the pinned view of `s`.
        pub fn s(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.s)
        }
        /// Returns `s` by value, consuming `self`.
        pub fn into_s(self,) -> ::packvec::Utf8Bytes {
            self.s
        }
        /// Sets `s` and returns `self`.
        #[must_use]
        pub fn with_s(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            self.s = __vitrina_value;
            self
        }
        /// Returns the pinned view of `b`.
        pub fn b(&self,) -> &[::core::primitive::u8] {
            < ::packvec::Bytes> ::as_slice(&self.b)
        }
        /// Returns `b` by value, consuming `self`.
        pub fn into_b(self,) -> ::packvec::Bytes {
            self.b
        }
        /// Sets `b` and returns `self`.
        #[must_use]
        pub fn with_b(mut self, __vitrina_value: ::packvec::Bytes) -> Self {
            self.b = __vitrina_value;
            self
        }
        /// Returns a copy of `c`.
        pub const fn c(&self,) -> super::app::Color {
            self.c
        }
        /// Returns `c` by value, consuming `self`.
        pub fn into_c(self,) -> super::app::Color {
            self.c
        }
        /// Sets `c` and returns `self`.
        #[must_use]
        pub const fn with_c(mut self, __vitrina_value: super::app::Color) -> Self {
            self.c = __vitrina_value;
            self
        }
        /// Returns a copy of `old`.
        pub const fn old(&self,) -> super::app::Color {
            self.old
        }
        /// Returns `old` by value, consuming `self`.
        pub fn into_old(self,) -> super::app::Color {
            self.old
        }
        /// Sets `old` and returns `self`.
        #[must_use]
        pub const fn with_old(mut self, __vitrina_value: super::app::Color) -> Self {
            self.old = __vitrina_value;
            self
        }
        /// Returns the pinned view of `empty_list`.
        pub const fn empty_list(&self,) -> &[::core::primitive::i32] {
            ::std::vec::Vec::as_slice(&self.empty_list)
        }
        /// Returns `empty_list` by value, consuming `self`.
        pub fn into_empty_list(self,) -> ::std::vec::Vec< ::core::primitive::i32> {
            self.empty_list
        }
        /// Sets `empty_list` and returns `self`.
        #[must_use]
        pub fn with_empty_list(
            mut self,
            __vitrina_value: ::std::vec::Vec< ::core::primitive::i32>
        ) -> Self {
            self.empty_list = __vitrina_value;
            self
        }
        /// Returns a reference to `empty_set`.
        pub const fn empty_set(&self,) -> & ::std::collections::BTreeSet< ::packvec::Utf8Bytes> {
            &self.empty_set
        }
        /// Returns `empty_set` by value, consuming `self`.
        pub fn into_empty_set(self,) -> ::std::collections::BTreeSet< ::packvec::Utf8Bytes> {
            self.empty_set
        }
        /// Sets `empty_set` and returns `self`.
        #[must_use]
        pub fn with_empty_set(
            mut self,
            __vitrina_value: ::std::collections::BTreeSet< ::packvec::Utf8Bytes>
        ) -> Self {
            self.empty_set = __vitrina_value;
            self
        }
        /// Returns a reference to `empty_map`.
        pub const fn empty_map(&self,) -> & ::std::collections::BTreeMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> > {
            &self.empty_map
        }
        /// Returns `empty_map` by value, consuming `self`.
        pub fn into_empty_map(self,) -> ::std::collections::BTreeMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> > {
            self.empty_map
        }
        /// Sets `empty_map` and returns `self`.
        #[must_use]
        pub fn with_empty_map(
            mut self,
            __vitrina_value: ::std::collections::BTreeMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> >
        ) -> Self {
            self.empty_map = __vitrina_value;
            self
        }
        /// Returns a reference to `pick`.
        pub const fn pick(&self,) -> &super::app::Pick {
            &self.pick
        }
        /// Returns `pick` by value, consuming `self`.
        pub fn into_pick(self,) -> super::app::Pick {
            self.pick
        }
        /// Sets `pick` and returns `self`.
        #[must_use]
        pub fn with_pick(mut self, __vitrina_value: super::app::Pick) -> Self {
            self.pick = __vitrina_value;
            self
        }
        /// Returns a copy of `opt`.
        pub const fn opt(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.opt
        }
        /// Returns `opt` by value, consuming `self`.
        pub fn into_opt(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.opt
        }
        /// Sets `opt` and returns `self`.
        #[must_use]
        pub const fn with_opt(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.opt = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::Viewable for ConstDefaults {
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
    impl ::vitrina::ViewableMut for ConstDefaults {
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
    impl ::vitrina::ConstViewable for ConstDefaults {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewableMut for ConstDefaults {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewable for ConstDefaults {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewableMut for ConstDefaults {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    #[allow(clippy::mutable_key_type)]
    pub struct NonConstDefaults {
        xs: ::std::vec::Vec< ::core::primitive::i32> ,
        m: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> > ,
        p: super::app::P,
        f: super::app::Filter,
        std_str: ::std::string::String,
    }
    #[allow(clippy::mutable_key_type)]
    impl NonConstDefaults {
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0_0() -> ::std::vec::Vec< ::core::primitive::i32> {
            ::std::vec![1i32]
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0_1() -> ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> > {
            ::core::iter::FromIterator::from_iter(
                [(< ::packvec::Utf8Bytes> ::from_static("a"), ::core::option::Option::None)]
            )
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0_2() -> super::app::P {
            super::app::P::new(1i32).with_e(5i32)
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0_3() -> super::app::Filter {
            super::app::Filter::Not(
                ::std::boxed::Box::new(
                    super::app::Filter::Eq(< ::packvec::Utf8Bytes> ::from_static("x"))
                )
            )
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0_4() -> ::std::string::String {
            ::std::string::String::from("x")
        }
        /// Creates a new `NonConstDefaults`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `xs` is not `const`.
        #[allow(clippy::new_without_default)]
        pub fn new() -> Self {
            Self {
                xs: Self::__vitrina_ctor_0_0(),
                m: Self::__vitrina_ctor_0_1(),
                p: Self::__vitrina_ctor_0_2(),
                f: Self::__vitrina_ctor_0_3(),
                std_str: Self::__vitrina_ctor_0_4(),
            }
        }
        /// Returns the pinned view of `xs`.
        pub const fn xs(&self,) -> &[::core::primitive::i32] {
            ::std::vec::Vec::as_slice(&self.xs)
        }
        /// Returns `xs` by value, consuming `self`.
        pub fn into_xs(self,) -> ::std::vec::Vec< ::core::primitive::i32> {
            self.xs
        }
        /// Sets `xs` and returns `self`.
        #[must_use]
        pub fn with_xs(
            mut self,
            __vitrina_value: ::std::vec::Vec< ::core::primitive::i32>
        ) -> Self {
            self.xs = __vitrina_value;
            self
        }
        /// Returns a reference to `m`.
        pub const fn m(&self,) -> & ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> > {
            &self.m
        }
        /// Returns `m` by value, consuming `self`.
        pub fn into_m(self,) -> ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> > {
            self.m
        }
        /// Sets `m` and returns `self`.
        #[must_use]
        pub fn with_m(
            mut self,
            __vitrina_value: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::option::Option< ::core::primitive::i32> >
        ) -> Self {
            self.m = __vitrina_value;
            self
        }
        /// Returns a reference to `p`.
        pub const fn p(&self,) -> &super::app::P {
            &self.p
        }
        /// Returns `p` by value, consuming `self`.
        pub fn into_p(self,) -> super::app::P {
            self.p
        }
        /// Sets `p` and returns `self`.
        #[must_use]
        pub fn with_p(mut self, __vitrina_value: super::app::P) -> Self {
            self.p = __vitrina_value;
            self
        }
        /// Returns a reference to `f`.
        pub const fn f(&self,) -> &super::app::Filter {
            &self.f
        }
        /// Returns `f` by value, consuming `self`.
        pub fn into_f(self,) -> super::app::Filter {
            self.f
        }
        /// Sets `f` and returns `self`.
        #[must_use]
        pub fn with_f(mut self, __vitrina_value: super::app::Filter) -> Self {
            self.f = __vitrina_value;
            self
        }
        /// Returns the pinned view of `std_str`.
        pub const fn std_str(&self,) -> & ::core::primitive::str {
            ::std::string::String::as_str(&self.std_str)
        }
        /// Returns `std_str` by value, consuming `self`.
        pub fn into_std_str(self,) -> ::std::string::String {
            self.std_str
        }
        /// Sets `std_str` and returns `self`.
        #[must_use]
        pub fn with_std_str(mut self, __vitrina_value: ::std::string::String) -> Self {
            self.std_str = __vitrina_value;
            self
        }
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::Viewable for NonConstDefaults {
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
    impl ::vitrina::ViewableMut for NonConstDefaults {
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
    impl ::vitrina::ConstViewable for NonConstDefaults {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewableMut for NonConstDefaults {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewable for NonConstDefaults {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewableMut for NonConstDefaults {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
