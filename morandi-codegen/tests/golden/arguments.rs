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
    pub enum Order {
        Newest,
        Oldest,
    }
    impl Order {
        /// Returns whether `self` is `Newest`.
        pub const fn is_newest(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Newest)
        }
        /// Returns whether `self` is `Oldest`.
        pub const fn is_oldest(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Oldest)
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            match *self {
                Self::Newest => "NEWEST",
                Self::Oldest => "OLDEST",
            }
        }
    }
    impl ::vitrina::Viewable for Order where Self: ::core::marker::Copy {
        type View<'a> = Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            *self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> { self }
    }
    impl ::vitrina::ViewableMut for Order where Self: ::core::marker::Copy {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> { self }
    }
    impl ::vitrina::ConstViewable for Order where Self: ::core::marker::Copy {
        type Viewer = ::vitrina::CopyViewer<Self> ;
        const VIEWER: ::vitrina::CopyViewer<Self> = ::vitrina::CopyViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Order where Self: ::core::marker::Copy {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Order where Self: ::core::marker::Copy {
        type OptionViewer = ::vitrina::OptionCopyViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionCopyViewer<Self> = ::vitrina::OptionCopyViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Order where Self: ::core::marker::Copy {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Range {
        from: ::core::option::Option< ::core::primitive::i32> ,
        to: ::core::primitive::i32,
    }
    impl Range {
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_1() -> ::core::primitive::i32 {
            100i32
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { from: ::core::option::Option::None, to: Self::__vitrina_ctor_0_1(), }
        }
        /// Creates a new `Range`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns a copy of `from`.
        pub const fn from(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.from
        }
        /// Returns `from` by value, consuming `self`.
        pub fn into_from(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.from
        }
        /// Sets `from` and returns `self`.
        #[must_use]
        pub const fn with_from(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.from = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns a copy of `to`.
        pub const fn to(&self,) -> ::core::primitive::i32 {
            self.to
        }
        /// Returns `to` by value, consuming `self`.
        pub fn into_to(self,) -> ::core::primitive::i32 {
            self.to
        }
        /// Sets `to` and returns `self`.
        #[must_use]
        pub const fn with_to(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            self.to = __vitrina_value;
            self
        }
    }
    impl ::vitrina::Viewable for Range {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Range {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Range {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Range {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Range {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Range {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    pub trait Node: super::Typename {
        fn id(&self) -> & ::core::primitive::str;
        /// What is near.
        fn related(&self) -> ::core::primitive::i32;
    }
    /// What every object that implements `Node` has and no trait object can carry.
    pub trait NodeExt: super::app::Node {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    /// A value of any object type that implements `Node`.
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum NodeValue {
        User(super::app::User),
    }
    #[allow(clippy::large_enum_variant)]
    impl NodeValue {
        /// Returns whether `self` is `User`.
        pub const fn is_user(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for NodeValue {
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
    impl ::vitrina::ViewableMut for NodeValue {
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
    impl ::vitrina::ConstViewable for NodeValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for NodeValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for NodeValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for NodeValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::NodeValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::NodeValue::User(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Node for super::app::NodeValue {
        fn id(&self) -> & ::core::primitive::str {
            match self {
                super::app::NodeValue::User(__value) => super::app::Node::id(__value),
            }
        }
        fn related(&self) -> ::core::primitive::i32 {
            match self {
                super::app::NodeValue::User(__value) => super::app::Node::related(__value),
            }
        }
    }
    /// The arguments of `Node.related`.
    #[derive(Debug, Clone)]
    pub struct NodeRelatedArgs {
        /// How many at most.
        first: ::core::primitive::i32,
    }
    impl NodeRelatedArgs {
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_0() -> ::core::primitive::i32 {
            5i32
        }
        /// Creates a new `NodeRelatedArgs`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self { first: Self::__vitrina_ctor_0_0(), }
        }
        /// How many at most.
        ///
        /// Returns a copy of `first`.
        pub const fn first(&self,) -> ::core::primitive::i32 {
            self.first
        }
        /// How many at most.
        ///
        /// Returns `first` by value, consuming `self`.
        pub fn into_first(self,) -> ::core::primitive::i32 {
            self.first
        }
        /// How many at most.
        ///
        /// Sets `first` and returns `self`.
        #[must_use]
        pub const fn with_first(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            self.first = __vitrina_value;
            self
        }
    }
    impl ::vitrina::Viewable for NodeRelatedArgs {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for NodeRelatedArgs {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for NodeRelatedArgs {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for NodeRelatedArgs {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for NodeRelatedArgs {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for NodeRelatedArgs {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct User {
        id: ::packvec::Utf8Bytes,
        related: ::core::primitive::i32,
        orders: ::core::primitive::i32,
        friends: ::core::primitive::i32,
    }
    impl User {
        /// Creates a new `User`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            id: ::packvec::Utf8Bytes,
            related: ::core::primitive::i32,
            orders: ::core::primitive::i32,
            friends: ::core::primitive::i32
        ) -> Self {
            Self { id, related, orders, friends, }
        }
        /// Returns the pinned view of `id`.
        pub fn id(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        /// Returns `id` by value, consuming `self`.
        pub fn into_id(self,) -> ::packvec::Utf8Bytes {
            self.id
        }
        /// Returns a copy of `related`.
        pub const fn related(&self,) -> ::core::primitive::i32 {
            self.related
        }
        /// Returns `related` by value, consuming `self`.
        pub fn into_related(self,) -> ::core::primitive::i32 {
            self.related
        }
        /// Returns a copy of `orders`.
        pub const fn orders(&self,) -> ::core::primitive::i32 {
            self.orders
        }
        /// Returns `orders` by value, consuming `self`.
        pub fn into_orders(self,) -> ::core::primitive::i32 {
            self.orders
        }
        /// Returns a copy of `friends`.
        pub const fn friends(&self,) -> ::core::primitive::i32 {
            self.friends
        }
        /// Returns `friends` by value, consuming `self`.
        pub fn into_friends(self,) -> ::core::primitive::i32 { self.friends }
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
    impl super::Typename for super::app::User {
        fn typename(&self) -> &'static ::core::primitive::str {
            "User"
        }
    }
    impl super::app::Node for super::app::User {
        fn id(&self) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        fn related(&self) -> ::core::primitive::i32 {
            self.related
        }
    }
    impl super::app::NodeExt for super::app::User {
        const TYPENAME: &'static ::core::primitive::str = "User";
        type Value = super::app::NodeValue;
        fn into_value(self) -> super::app::NodeValue {
            super::app::NodeValue::User(self)
        }
    }
    /// The arguments of `User.related`.
    #[derive(Debug, Clone)]
    pub struct UserRelatedArgs {
        first: ::core::primitive::i32,
        by: ::core::option::Option<super::app::Order> ,
    }
    impl UserRelatedArgs {
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0_0() -> ::core::primitive::i32 {
            8i32
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { first: Self::__vitrina_ctor_0_0(), by: ::core::option::Option::None, }
        }
        /// Creates a new `UserRelatedArgs`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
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
        /// Returns a copy of `by`.
        pub const fn by(&self,) -> ::core::option::Option<super::app::Order> {
            self.by
        }
        /// Returns `by` by value, consuming `self`.
        pub fn into_by(self,) -> ::core::option::Option<super::app::Order> {
            self.by
        }
        /// Sets `by` and returns `self`.
        #[must_use]
        pub const fn with_by(mut self, __vitrina_value: super::app::Order) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Order> >();
            self.by = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl ::vitrina::Viewable for UserRelatedArgs {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for UserRelatedArgs {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for UserRelatedArgs {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for UserRelatedArgs {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for UserRelatedArgs {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for UserRelatedArgs {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    /// The arguments of `User.orders`.
    #[derive(Debug, Clone)]
    pub struct UserOrdersArgs {
        first: ::core::primitive::i32,
        after: ::core::option::Option<crate::Cursor> ,
        by: super::app::Order,
        tags: ::std::vec::Vec< ::packvec::Utf8Bytes> ,
        within: super::app::Range,
        near: ::core::option::Option< ::std::boxed::Box<super::app::Range> > ,
        note: ::vitrina::Presence< ::packvec::Utf8Bytes> ,
        #[deprecated(note = "use `within`")]
        old: ::core::option::Option< ::core::primitive::bool> ,
    }
    impl UserOrdersArgs {
        #[inline(always)]
        const fn __vitrina_ctor_0_0() -> ::core::primitive::i32 {
            10i32
        }
        #[inline(always)]
        const fn __vitrina_ctor_0_2() -> super::app::Order {
            super::app::Order::Newest
        }
        #[inline(always)]
        const fn __vitrina_ctor_0_4() -> super::app::Range {
            super::app::Range::new().with_from(1i32)
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0_build(
            __vitrina_f0: ::core::primitive::i32,
            __vitrina_f1: ::core::option::Option<crate::Cursor> ,
            __vitrina_f2: super::app::Order,
            __vitrina_f3: ::std::vec::Vec< ::packvec::Utf8Bytes> ,
            __vitrina_f4: super::app::Range,
            __vitrina_f5: ::core::option::Option< ::std::boxed::Box<super::app::Range> > ,
            __vitrina_f6: ::vitrina::Presence< ::packvec::Utf8Bytes> ,
            __vitrina_f7: ::core::option::Option< ::core::primitive::bool>
        ) -> Self {
            Self {
                first: __vitrina_f0,
                after: __vitrina_f1,
                by: __vitrina_f2,
                tags: __vitrina_f3,
                within: __vitrina_f4,
                near: __vitrina_f5,
                note: __vitrina_f6,
                #[allow(deprecated)]
                old: __vitrina_f7,
            }
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_tags: ::std::vec::Vec< ::packvec::Utf8Bytes>) -> Self {
            Self::__vitrina_ctor_0_build(
                Self::__vitrina_ctor_0_0(),
                ::core::option::Option::None,
                Self::__vitrina_ctor_0_2(),
                __vitrina_tags,
                Self::__vitrina_ctor_0_4(),
                ::core::option::Option::None,
                ::vitrina::Presence::Absent,
                ::core::option::Option::None
            )
        }
        /// Creates a new `UserOrdersArgs`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(tags: ::std::vec::Vec< ::packvec::Utf8Bytes>) -> Self {
            Self::__vitrina_ctor_0(tags)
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
        /// Returns `after` as an `Option` of a reference.
        pub const fn after(&self,) -> ::core::option::Option< &crate::Cursor> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<crate::Cursor> >();
            ::core::option::Option::as_ref(&self.after)
        }
        /// Returns `after` by value, consuming `self`.
        pub fn into_after(self,) -> ::core::option::Option<crate::Cursor> {
            self.after
        }
        /// Sets `after` and returns `self`.
        #[must_use]
        pub fn with_after(mut self, __vitrina_value: crate::Cursor) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<crate::Cursor> >();
            self.after = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns a copy of `by`.
        pub const fn by(&self,) -> super::app::Order {
            self.by
        }
        /// Returns `by` by value, consuming `self`.
        pub fn into_by(self,) -> super::app::Order {
            self.by
        }
        /// Sets `by` and returns `self`.
        #[must_use]
        pub const fn with_by(mut self, __vitrina_value: super::app::Order) -> Self {
            self.by = __vitrina_value;
            self
        }
        /// Returns the pinned view of `tags`.
        pub const fn tags(&self,) -> &[::packvec::Utf8Bytes] {
            ::std::vec::Vec::as_slice(&self.tags)
        }
        /// Returns `tags` by value, consuming `self`.
        pub fn into_tags(self,) -> ::std::vec::Vec< ::packvec::Utf8Bytes> {
            self.tags
        }
        /// Returns a reference to `within`.
        pub const fn within(&self,) -> &super::app::Range {
            &self.within
        }
        /// Returns `within` by value, consuming `self`.
        pub fn into_within(self,) -> super::app::Range {
            self.within
        }
        /// Sets `within` and returns `self`.
        #[must_use]
        pub fn with_within(mut self, __vitrina_value: super::app::Range) -> Self {
            self.within = __vitrina_value;
            self
        }
        /// Returns the view of `near`.
        pub const fn near(&self,) -> ::vitrina::View<'_, ::core::option::Option< ::std::boxed::Box<super::app::Range> > > {
            << ::core::option::Option< ::std::boxed::Box<super::app::Range> > as ::vitrina::ConstViewable> ::Viewer> ::view(
                & < ::core::option::Option< ::std::boxed::Box<super::app::Range> > as ::vitrina::ConstViewable> ::VIEWER,
                &self.near
            )
        }
        /// Returns `near` by value, consuming `self`.
        pub fn into_near(self,) -> ::core::option::Option< ::std::boxed::Box<super::app::Range> > {
            self.near
        }
        /// Sets `near` and returns `self`.
        #[must_use]
        pub fn with_near(mut self, __vitrina_value: ::std::boxed::Box<super::app::Range>) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::boxed::Box<super::app::Range> > >();
            self.near = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns the pinned view of `note`.
        pub fn note(&self,) -> ::vitrina::Presence< & ::core::primitive::str> {
            ::vitrina::Presence::as_deref(&self.note)
        }
        /// Returns `note` by value, consuming `self`.
        pub fn into_note(self,) -> ::vitrina::Presence< ::packvec::Utf8Bytes> {
            self.note
        }
        /// Sets `note` and returns `self`.
        #[must_use]
        pub fn with_note(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            self.note = ::vitrina::Presence::Value(__vitrina_value);
            self
        }
        /// Sets `note` to `value`: absent, null or a value, and returns `self`.
        #[must_use]
        pub fn maybe_with_note(
            mut self,
            __vitrina_value: ::vitrina::Presence< ::packvec::Utf8Bytes>
        ) -> Self {
            self.note = __vitrina_value;
            self
        }
        /// Returns a copy of `old`.
        #[deprecated(note = "use `within`")]
        pub const fn old(&self,) -> ::core::option::Option< ::core::primitive::bool> {
            {
                #[allow(deprecated)]
                let __vitrina_dep = self.old;
                __vitrina_dep
            }
        }
        /// Returns `old` by value, consuming `self`.
        #[deprecated(note = "use `within`")]
        pub fn into_old(self,) -> ::core::option::Option< ::core::primitive::bool> {
            {
                #[allow(deprecated)]
                let __vitrina_dep = self.old;
                __vitrina_dep
            }
        }
        /// Sets `old` and returns `self`.
        #[deprecated(note = "use `within`")]
        #[must_use]
        pub const fn with_old(mut self, __vitrina_value: ::core::primitive::bool) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::bool> >();
            let __vitrina_rhs = __vitrina_value;
            #[allow(deprecated)]
            {
                self.old = ::core::option::Option::Some(__vitrina_rhs);
            }
            self
        }
    }
    impl ::vitrina::Viewable for UserOrdersArgs {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for UserOrdersArgs {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for UserOrdersArgs {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for UserOrdersArgs {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for UserOrdersArgs {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for UserOrdersArgs {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone)]
    pub struct Query {
        user: ::core::option::Option<super::app::User> ,
        users: ::std::vec::Vec<super::app::User> ,
    }
    impl Query {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_users: ::std::vec::Vec<super::app::User>) -> Self {
            Self { user: ::core::option::Option::None, users: __vitrina_users, }
        }
        /// Creates a new `Query`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(users: ::std::vec::Vec<super::app::User>) -> Self {
            Self::__vitrina_ctor_0(users)
        }
        /// Returns `user` as an `Option` of a reference.
        pub const fn user(&self,) -> ::core::option::Option< &super::app::User> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::User> >();
            ::core::option::Option::as_ref(&self.user)
        }
        /// Returns `user` by value, consuming `self`.
        pub fn into_user(self,) -> ::core::option::Option<super::app::User> {
            self.user
        }
        /// Sets `user` and returns `self`.
        #[must_use]
        pub fn with_user(mut self, __vitrina_value: super::app::User) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::User> >();
            self.user = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns the pinned view of `users`.
        pub const fn users(&self,) -> &[super::app::User] {
            ::std::vec::Vec::as_slice(&self.users)
        }
        /// Returns `users` by value, consuming `self`.
        pub fn into_users(self,) -> ::std::vec::Vec<super::app::User> { self.users }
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
    /// The arguments of `Query.user`.
    #[derive(Debug, Clone)]
    pub struct QueryUserArgs {
        id: ::packvec::Utf8Bytes,
    }
    impl QueryUserArgs {
        /// Creates a new `QueryUserArgs`.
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
    impl ::vitrina::Viewable for QueryUserArgs {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for QueryUserArgs {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for QueryUserArgs {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for QueryUserArgs {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for QueryUserArgs {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for QueryUserArgs {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
