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
    impl ::core::default::Default for super::app::Color {
        fn default() -> Self {
            super::app::Color::Green
        }
    }
    pub trait Shape: super::Typename {
        fn name(&self) -> & ::core::primitive::str;
    }
    /// What every object that implements `Shape` has and no trait object can carry.
    pub trait ShapeExt: super::app::Shape {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    /// A value of any object type that implements `Shape`.
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum ShapeValue {
        Circle(super::app::Circle),
    }
    #[allow(clippy::large_enum_variant)]
    impl ShapeValue {
        /// Returns whether `self` is `Circle`.
        pub const fn is_circle(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for ShapeValue {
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
    impl ::vitrina::ViewableMut for ShapeValue {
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
    impl ::vitrina::ConstViewable for ShapeValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for ShapeValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for ShapeValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for ShapeValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::ShapeValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::ShapeValue::Circle(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Shape for super::app::ShapeValue {
        fn name(&self) -> & ::core::primitive::str {
            match self {
                super::app::ShapeValue::Circle(__value) => super::app::Shape::name(__value),
            }
        }
    }
    impl ::core::default::Default for super::app::ShapeValue {
        fn default() -> Self {
            super::app::ShapeValue::Circle(
                <super::app::Circle as ::core::default::Default> ::default()
            )
        }
    }
    pub trait Named: super::Typename {
        fn name(&self) -> & ::core::primitive::str;
    }
    /// What every object that implements `Named` has and no trait object can carry.
    pub trait NamedExt: super::app::Named {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    /// A value of any object type that implements `Named`.
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum NamedValue {
        Circle(super::app::Circle),
    }
    #[allow(clippy::large_enum_variant)]
    impl NamedValue {
        /// Returns whether `self` is `Circle`.
        pub const fn is_circle(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for NamedValue {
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
    impl ::vitrina::ViewableMut for NamedValue {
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
    impl ::vitrina::ConstViewable for NamedValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for NamedValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for NamedValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for NamedValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::NamedValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::NamedValue::Circle(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Named for super::app::NamedValue {
        fn name(&self) -> & ::core::primitive::str {
            match self {
                super::app::NamedValue::Circle(__value) => super::app::Named::name(__value),
            }
        }
    }
    impl ::core::default::Default for super::app::NamedValue {
        fn default() -> Self {
            super::app::NamedValue::Circle(
                super::app::Circle::new(
                    < ::packvec::Utf8Bytes> ::from_static("named"),
                    super::app::Color::Green
                )
            )
        }
    }
    #[derive(Debug, Clone)]
    pub struct Circle {
        name: ::packvec::Utf8Bytes,
        radius: ::core::primitive::f64,
        fill: super::app::Color,
    }
    impl Circle {
        #[inline(always)]
        const fn __vitrina_ctor_0_1() -> ::core::primitive::f64 {
            1.0f64
        }
        /// Creates a new `Circle`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(name: ::packvec::Utf8Bytes, fill: super::app::Color) -> Self {
            Self { name, radius: Self::__vitrina_ctor_0_1(), fill, }
        }
        /// Returns the pinned view of `name`.
        pub fn name(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.name)
        }
        /// Returns `name` by value, consuming `self`.
        pub fn into_name(self,) -> ::packvec::Utf8Bytes {
            self.name
        }
        /// Returns a copy of `radius`.
        pub const fn radius(&self,) -> ::core::primitive::f64 {
            self.radius
        }
        /// Returns `radius` by value, consuming `self`.
        pub fn into_radius(self,) -> ::core::primitive::f64 {
            self.radius
        }
        /// Sets `radius` and returns `self`.
        #[must_use]
        pub const fn with_radius(mut self, __vitrina_value: ::core::primitive::f64) -> Self {
            self.radius = __vitrina_value;
            self
        }
        /// Returns a copy of `fill`.
        pub const fn fill(&self,) -> super::app::Color {
            self.fill
        }
        /// Returns `fill` by value, consuming `self`.
        pub fn into_fill(self,) -> super::app::Color { self.fill }
    }
    impl Circle {
        #[inline(always)]
        fn __vitrina_default_0() -> ::packvec::Utf8Bytes {
            < ::packvec::Utf8Bytes> ::from_static("")
        }
    }
    impl Circle {
        #[inline(always)]
        fn __vitrina_default_1() -> ::core::primitive::f64 {
            1.0f64
        }
    }
    impl Circle {
        #[inline(always)]
        fn __vitrina_default_2() -> super::app::Color {
            super::app::Color::Green
        }
    }
    #[automatically_derived]
    impl ::core::default::Default for Circle {
        fn default() -> Self {
            Self {
                name: Self::__vitrina_default_0(),
                radius: Self::__vitrina_default_1(),
                fill: Self::__vitrina_default_2(),
            }
        }
    }
    impl ::vitrina::Viewable for Circle {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Circle {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Circle {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Circle {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Circle {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Circle {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::Circle {
        fn typename(&self) -> &'static ::core::primitive::str {
            "Circle"
        }
    }
    impl super::app::Shape for super::app::Circle {
        fn name(&self) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.name)
        }
    }
    impl super::app::ShapeExt for super::app::Circle {
        const TYPENAME: &'static ::core::primitive::str = "Circle";
        type Value = super::app::ShapeValue;
        fn into_value(self) -> super::app::ShapeValue {
            super::app::ShapeValue::Circle(self)
        }
    }
    impl super::app::Named for super::app::Circle {
        fn name(&self) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.name)
        }
    }
    impl super::app::NamedExt for super::app::Circle {
        const TYPENAME: &'static ::core::primitive::str = "Circle";
        type Value = super::app::NamedValue;
        fn into_value(self) -> super::app::NamedValue {
            super::app::NamedValue::Circle(self)
        }
    }
    #[derive(Debug, Clone)]
    pub struct Page {
        count: ::core::primitive::i32,
        sizes: ::std::vec::Vec< ::core::primitive::i32> ,
        next: ::core::option::Option< ::std::boxed::Box<super::app::Page> > ,
    }
    impl Page {
        #[inline(always)]
        fn __vitrina_ctor_0_0() -> ::core::primitive::i32 {
            7i32
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn __vitrina_ctor_0(__vitrina_sizes: ::std::vec::Vec< ::core::primitive::i32>) -> Self {
            Self {
                count: Self::__vitrina_ctor_0_0(),
                sizes: __vitrina_sizes,
                next: ::core::option::Option::None,
            }
        }
        /// Creates a new `Page`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `count` is not `const`.
        pub fn new(sizes: ::std::vec::Vec< ::core::primitive::i32>) -> Self {
            Self::__vitrina_ctor_0(sizes)
        }
        /// Returns a copy of `count`.
        pub const fn count(&self,) -> ::core::primitive::i32 {
            self.count
        }
        /// Returns `count` by value, consuming `self`.
        pub fn into_count(self,) -> ::core::primitive::i32 {
            self.count
        }
        /// Sets `count` and returns `self`.
        #[must_use]
        pub const fn with_count(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            self.count = __vitrina_value;
            self
        }
        /// Returns the pinned view of `sizes`.
        pub const fn sizes(&self,) -> &[::core::primitive::i32] {
            ::std::vec::Vec::as_slice(&self.sizes)
        }
        /// Returns `sizes` by value, consuming `self`.
        pub fn into_sizes(self,) -> ::std::vec::Vec< ::core::primitive::i32> {
            self.sizes
        }
        /// Returns the view of `next`.
        pub const fn next(&self,) -> ::vitrina::View<'_, ::core::option::Option< ::std::boxed::Box<super::app::Page> > > {
            << ::core::option::Option< ::std::boxed::Box<super::app::Page> > as ::vitrina::ConstViewable> ::Viewer> ::view(
                & < ::core::option::Option< ::std::boxed::Box<super::app::Page> > as ::vitrina::ConstViewable> ::VIEWER,
                &self.next
            )
        }
        /// Returns `next` by value, consuming `self`.
        pub fn into_next(self,) -> ::core::option::Option< ::std::boxed::Box<super::app::Page> > {
            self.next
        }
        /// Sets `next` and returns `self`.
        #[must_use]
        pub fn with_next(mut self, __vitrina_value: ::std::boxed::Box<super::app::Page>) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::boxed::Box<super::app::Page> > >();
            self.next = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl Page {
        #[inline(always)]
        fn __vitrina_default_0() -> ::core::primitive::i32 {
            7i32
        }
    }
    impl Page {
        #[inline(always)]
        fn __vitrina_default_1() -> ::std::vec::Vec< ::core::primitive::i32> {
            ::std::vec::Vec::new()
        }
    }
    #[automatically_derived]
    impl ::core::default::Default for Page {
        fn default() -> Self {
            Self {
                count: Self::__vitrina_default_0(),
                sizes: Self::__vitrina_default_1(),
                next: ::core::default::Default::default(),
            }
        }
    }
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
    impl ::vitrina::ConstViewable for Page {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Page {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Page {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Page {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Settings {
        wait: crate::facts_types::Cents,
        shape: super::app::ShapeValue,
        named: super::app::NamedValue,
        last: super::app::Circle,
        page: super::app::Page,
        first: super::app::Page,
    }
    impl Settings {
        #[inline(always)]
        fn __vitrina_ctor_0_3() -> super::app::Circle {
            super::app::Circle::new(
                < ::packvec::Utf8Bytes> ::from_static("unit"),
                super::app::Color::Green
            )
        }
        #[inline(always)]
        fn __vitrina_ctor_0_4() -> super::app::Page {
            super::app::Page::new(::std::vec::Vec::new()).with_count(5i32)
        }
        /// Creates a new `Settings`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `page` is not `const`.
        pub fn new(
            wait: crate::facts_types::Cents,
            shape: super::app::ShapeValue,
            named: super::app::NamedValue,
            first: super::app::Page
        ) -> Self {
            Self {
                wait,
                shape,
                named,
                last: Self::__vitrina_ctor_0_3(),
                page: Self::__vitrina_ctor_0_4(),
                first,
            }
        }
        /// Returns a copy of `wait`.
        pub const fn wait(&self,) -> crate::facts_types::Cents {
            self.wait
        }
        /// Returns `wait` by value, consuming `self`.
        pub fn into_wait(self,) -> crate::facts_types::Cents {
            self.wait
        }
        /// Returns a reference to `shape`.
        pub const fn shape(&self,) -> &super::app::ShapeValue {
            &self.shape
        }
        /// Returns `shape` by value, consuming `self`.
        pub fn into_shape(self,) -> super::app::ShapeValue {
            self.shape
        }
        /// Returns a reference to `named`.
        pub const fn named(&self,) -> &super::app::NamedValue {
            &self.named
        }
        /// Returns `named` by value, consuming `self`.
        pub fn into_named(self,) -> super::app::NamedValue {
            self.named
        }
        /// Returns a reference to `last`.
        pub const fn last(&self,) -> &super::app::Circle {
            &self.last
        }
        /// Returns `last` by value, consuming `self`.
        pub fn into_last(self,) -> super::app::Circle {
            self.last
        }
        /// Sets `last` and returns `self`.
        #[must_use]
        pub fn with_last(mut self, __vitrina_value: super::app::Circle) -> Self {
            self.last = __vitrina_value;
            self
        }
        /// Returns a reference to `page`.
        pub const fn page(&self,) -> &super::app::Page {
            &self.page
        }
        /// Returns `page` by value, consuming `self`.
        pub fn into_page(self,) -> super::app::Page {
            self.page
        }
        /// Sets `page` and returns `self`.
        #[must_use]
        pub fn with_page(mut self, __vitrina_value: super::app::Page) -> Self {
            self.page = __vitrina_value;
            self
        }
        /// Returns a reference to `first`.
        pub const fn first(&self,) -> &super::app::Page {
            &self.first
        }
        /// Returns `first` by value, consuming `self`.
        pub fn into_first(self,) -> super::app::Page { self.first }
    }
    impl Settings {
        #[inline(always)]
        fn __vitrina_default_0() -> crate::facts_types::Cents {
            crate::facts_types::cents("30")
        }
    }
    impl Settings {
        #[inline(always)]
        fn __vitrina_default_1() -> super::app::ShapeValue {
            <super::app::ShapeValue as ::core::default::Default> ::default()
        }
    }
    impl Settings {
        #[inline(always)]
        fn __vitrina_default_2() -> super::app::NamedValue {
            <super::app::NamedValue as ::core::default::Default> ::default()
        }
    }
    impl Settings {
        #[inline(always)]
        fn __vitrina_default_3() -> super::app::Circle {
            super::app::Circle::new(
                < ::packvec::Utf8Bytes> ::from_static("unit"),
                super::app::Color::Green
            )
        }
    }
    impl Settings {
        #[inline(always)]
        fn __vitrina_default_4() -> super::app::Page {
            super::app::Page::new(::std::vec::Vec::new()).with_count(5i32)
        }
    }
    impl Settings {
        #[inline(always)]
        fn __vitrina_default_5() -> super::app::Page {
            <super::app::Page as ::core::default::Default> ::default()
        }
    }
    #[automatically_derived]
    impl ::core::default::Default for Settings {
        fn default() -> Self {
            Self {
                wait: Self::__vitrina_default_0(),
                shape: Self::__vitrina_default_1(),
                named: Self::__vitrina_default_2(),
                last: Self::__vitrina_default_3(),
                page: Self::__vitrina_default_4(),
                first: Self::__vitrina_default_5(),
            }
        }
    }
    impl ::vitrina::Viewable for Settings {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Settings {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Settings {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Settings {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Settings {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Settings {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct NoDefault {
        id: ::packvec::Utf8Bytes,
        color: super::app::Color,
    }
    impl NoDefault {
        /// Creates a new `NoDefault`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(id: ::packvec::Utf8Bytes, color: super::app::Color) -> Self {
            Self { id, color, }
        }
        /// Returns the pinned view of `id`.
        pub fn id(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        /// Returns `id` by value, consuming `self`.
        pub fn into_id(self,) -> ::packvec::Utf8Bytes {
            self.id
        }
        /// Returns a copy of `color`.
        pub const fn color(&self,) -> super::app::Color {
            self.color
        }
        /// Returns `color` by value, consuming `self`.
        pub fn into_color(self,) -> super::app::Color { self.color }
    }
    impl ::vitrina::Viewable for NoDefault {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for NoDefault {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for NoDefault {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for NoDefault {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for NoDefault {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for NoDefault {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
