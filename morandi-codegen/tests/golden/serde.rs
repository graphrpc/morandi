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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct User {
        #[serde(rename = "userID")]
        user_id: ::packvec::Utf8Bytes,
        name: ::core::option::Option< ::packvec::Utf8Bytes> ,
    }
    impl User {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_user_id: ::packvec::Utf8Bytes) -> Self {
            Self { user_id: __vitrina_user_id, name: ::core::option::Option::None, }
        }
        /// Creates a new `User`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(user_id: ::packvec::Utf8Bytes) -> Self {
            Self::__vitrina_ctor_0(user_id)
        }
        /// Returns the pinned view of `user_id`.
        pub fn user_id(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.user_id)
        }
        /// Returns `user_id` by value, consuming `self`.
        pub fn into_user_id(self,) -> ::packvec::Utf8Bytes {
            self.user_id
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
    pub trait Node: super::Typename {
        fn key(&self) -> & ::core::primitive::str;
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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::large_enum_variant)]
    #[serde(tag = "__typename")]
    pub enum NodeValue { Tag(super::app::Tag), }
    #[allow(clippy::large_enum_variant)]
    impl NodeValue {
        /// Returns whether `self` is `Tag`.
        pub const fn is_tag(&self,) -> ::core::primitive::bool { true }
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
                super::app::NodeValue::Tag(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Node for super::app::NodeValue {
        fn key(&self) -> & ::core::primitive::str {
            match self {
                super::app::NodeValue::Tag(__value) => super::app::Node::key(__value),
            }
        }
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Tag {
        key: ::packvec::Utf8Bytes,
    }
    impl Tag {
        /// Creates a new `Tag`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(key: ::packvec::Utf8Bytes) -> Self {
            Self { key, }
        }
        /// Returns the pinned view of `key`.
        pub fn key(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.key)
        }
        /// Returns `key` by value, consuming `self`.
        pub fn into_key(self,) -> ::packvec::Utf8Bytes { self.key }
    }
    impl ::vitrina::Viewable for Tag {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Tag {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Tag {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Tag {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Tag {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Tag {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::Tag {
        fn typename(&self) -> &'static ::core::primitive::str {
            "Tag"
        }
    }
    impl super::app::Node for super::app::Tag {
        fn key(&self) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.key)
        }
    }
    impl super::app::NodeExt for super::app::Tag {
        const TYPENAME: &'static ::core::primitive::str = "Tag";
        type Value = super::app::NodeValue;
        fn into_value(self) -> super::app::NodeValue {
            super::app::NodeValue::Tag(self)
        }
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Repo {
        stars: ::core::primitive::i32,
        note: ::core::option::Option< ::core::primitive::i32> ,
    }
    impl Repo {
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0_0() -> ::core::primitive::i32 {
            0i32
        }
        #[inline(always)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0_1() -> ::core::option::Option< ::core::primitive::i32> {
            ::core::option::Option::Some(1i32)
        }
        /// Creates a new `Repo`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `stars` is not `const`.
        #[allow(clippy::new_without_default)]
        pub fn new() -> Self {
            Self { stars: Self::__vitrina_ctor_0_0(), note: Self::__vitrina_ctor_0_1(), }
        }
        /// Returns a copy of `stars`.
        pub const fn stars(&self,) -> ::core::primitive::i32 {
            self.stars
        }
        /// Returns `stars` by value, consuming `self`.
        pub fn into_stars(self,) -> ::core::primitive::i32 {
            self.stars
        }
        /// Sets `stars` and returns `self`.
        #[must_use]
        pub const fn with_stars(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            self.stars = __vitrina_value;
            self
        }
        /// Returns a copy of `note`.
        pub const fn note(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.note
        }
        /// Returns `note` by value, consuming `self`.
        pub fn into_note(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.note
        }
        /// Sets `note` and returns `self`.
        #[must_use]
        pub const fn with_note(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.note = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `note` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub const fn maybe_with_note(
            mut self,
            __vitrina_value: ::core::option::Option< ::core::primitive::i32>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.note = __vitrina_value;
            self
        }
    }
    impl ::vitrina::Viewable for Repo {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Repo {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Repo {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Repo {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Repo {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Repo {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Scores {
        scores: ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> ,
    }
    impl Scores {
        /// Creates a new `Scores`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            scores: ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32>
        ) -> Self {
            Self { scores, }
        }
        /// Returns a reference to `scores`.
        pub const fn scores(&self,) -> & ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> {
            &self.scores
        }
        /// Returns `scores` by value, consuming `self`.
        pub fn into_scores(self,) -> ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> {
            self.scores
        }
    }
    impl ::vitrina::Viewable for Scores {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Scores {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Scores {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Scores {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Scores {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Scores {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::large_enum_variant)]
    #[serde(tag = "__typename")]
    pub enum Hit { User(super::app::User), Repo(super::app::Repo), }
    #[allow(clippy::large_enum_variant)]
    impl Hit {
        /// Returns whether `self` is `User`.
        pub const fn is_user(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::User(..))
        }
        /// Returns whether `self` is `Repo`.
        pub const fn is_repo(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Repo(..))
        }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for Hit {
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
    impl ::vitrina::ViewableMut for Hit {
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
    impl ::vitrina::ConstViewable for Hit {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for Hit {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for Hit {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for Hit {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, ::serde::Serialize, ::serde::Deserialize)]
    pub enum Color {
        #[serde(rename = "IN_PROGRESS")]
        InProgress,
        #[serde(rename = "DONE")]
        Done,
    }
    impl Color {
        /// Returns whether `self` is `InProgress`.
        pub const fn is_in_progress(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::InProgress)
        }
        /// Returns whether `self` is `Done`.
        pub const fn is_done(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Done)
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            match *self {
                Self::InProgress => "IN_PROGRESS",
                Self::Done => "DONE",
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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Opts {
        #[serde(default = "super::app::Opts::__default_limit")]
        limit: ::core::primitive::i32,
        after: ::core::option::Option< ::packvec::Utf8Bytes> ,
    }
    impl Opts {
        /// Returns the default value of `limit`.
        const fn __default_limit() -> ::core::primitive::i32 {
            10i32
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { limit: Self::__default_limit(), after: ::core::option::Option::None, }
        }
        /// Creates a new `Opts`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns a copy of `limit`.
        pub const fn limit(&self,) -> ::core::primitive::i32 {
            self.limit
        }
        /// Returns `limit` by value, consuming `self`.
        pub fn into_limit(self,) -> ::core::primitive::i32 {
            self.limit
        }
        /// Sets `limit` and returns `self`.
        #[must_use]
        pub const fn with_limit(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            self.limit = __vitrina_value;
            self
        }
        /// Returns the pinned view of `after`.
        #[allow(clippy::unnecessary_unwrap)]
        pub fn after(&self,) -> ::core::option::Option< & ::core::primitive::str> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            if ::core::option::Option::is_some(&self.after) {
                ::core::option::Option::Some(
                    < ::packvec::Utf8Bytes> ::as_str(
                        ::core::option::Option::unwrap(::core::option::Option::as_ref(&self.after))
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `after` by value, consuming `self`.
        pub fn into_after(self,) -> ::core::option::Option< ::packvec::Utf8Bytes> {
            self.after
        }
        /// Sets `after` and returns `self`.
        #[must_use]
        pub fn with_after(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            self.after = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl ::vitrina::Viewable for Opts {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Opts {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Opts {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Opts {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Opts {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Opts {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Taken {
        #[serde(default = "super::app::Taken::__default_limit")]
        limit: ::core::option::Option< ::core::primitive::i32> ,
        default_limit: ::core::option::Option< ::core::primitive::i32> ,
    }
    impl Taken {
        /// Returns the default value of `limit`.
        const fn __default_limit() -> ::core::option::Option< ::core::primitive::i32> {
            ::core::option::Option::Some(10i32)
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { limit: Self::__default_limit(), default_limit: ::core::option::Option::None, }
        }
        /// Creates a new `Taken`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns a copy of `limit`.
        pub const fn limit(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.limit
        }
        /// Returns `limit` by value, consuming `self`.
        pub fn into_limit(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.limit
        }
        /// Sets `limit` and returns `self`.
        #[must_use]
        pub const fn with_limit(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.limit = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `limit` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub const fn maybe_with_limit(
            mut self,
            __vitrina_value: ::core::option::Option< ::core::primitive::i32>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.limit = __vitrina_value;
            self
        }
        /// Returns a copy of `default_limit`.
        pub const fn default_limit(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.default_limit
        }
        /// Returns `default_limit` by value, consuming `self`.
        pub fn into_default_limit(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.default_limit
        }
        /// Sets `default_limit` and returns `self`.
        #[must_use]
        pub const fn with_default_limit(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.default_limit = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl ::vitrina::Viewable for Taken {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Taken {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Taken {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Taken {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Taken {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Taken {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Patch {
        #[serde(default, skip_serializing_if = "::vitrina::Presence::is_absent")]
        bio: ::vitrina::Presence< ::packvec::Utf8Bytes> ,
    }
    impl Patch {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { bio: ::vitrina::Presence::Absent, }
        }
        /// Creates a new `Patch`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns the pinned view of `bio`.
        pub fn bio(&self,) -> ::vitrina::Presence< & ::core::primitive::str> {
            ::vitrina::Presence::as_deref(&self.bio)
        }
        /// Returns `bio` by value, consuming `self`.
        pub fn into_bio(self,) -> ::vitrina::Presence< ::packvec::Utf8Bytes> {
            self.bio
        }
        /// Sets `bio` and returns `self`.
        #[must_use]
        pub fn with_bio(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            self.bio = ::vitrina::Presence::Value(__vitrina_value);
            self
        }
        /// Sets `bio` to `value`: absent, null or a value, and returns `self`.
        #[must_use]
        pub fn maybe_with_bio(
            mut self,
            __vitrina_value: ::vitrina::Presence< ::packvec::Utf8Bytes>
        ) -> Self {
            self.bio = __vitrina_value;
            self
        }
    }
    impl ::vitrina::Viewable for Patch {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Patch {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Patch {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Patch {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Patch {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Patch {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::large_enum_variant)]
    pub enum Pick {
        #[serde(rename = "id")]
        Id(::packvec::Utf8Bytes),
        #[serde(rename = "byName")]
        ByName(::packvec::Utf8Bytes),
    }
    #[allow(clippy::large_enum_variant)]
    impl Pick {
        /// Returns whether `self` is `Id`.
        pub const fn is_id(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Id(..))
        }
        /// Returns whether `self` is `ByName`.
        pub const fn is_by_name(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::ByName(..))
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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[serde(bound(serialize = "T: ::serde::Serialize", deserialize = "T: ::serde::Deserialize<'de>"))]
    pub struct Range<T = ::core::option::Option< ::core::primitive::i32> > {
        #[serde(deserialize_with = "::serde::Deserialize::deserialize")]
        max: T,
        min: T,
        #[serde(skip)]
        __phantom: ::core::marker::PhantomData<fn() ->(T,)> ,
    }
    impl<T> Range<T> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_max: T,
            __vitrina_min: T
        ) -> Self where T: ::core::marker::Sized {
            Self {
                max: __vitrina_max,
                min: __vitrina_min,
                __phantom: ::core::marker::PhantomData,
            }
        }
        /// Creates a new `Range`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// `max`: its default in the schema is `10`.
        pub const fn new(max: T, min: T) -> Self where T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(max, min)
        }
        /// Returns a reference to `max`.
        pub const fn max(&self,) -> &T {
            &self.max
        }
        /// Returns `max` by value, consuming `self`.
        pub fn into_max(self,) -> T where T: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.max
        }
        /// Returns a reference to `min`.
        pub const fn min(&self,) -> &T {
            &self.min
        }
        /// Returns `min` by value, consuming `self`.
        pub fn into_min(self,) -> T where T: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.min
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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[serde(bound(serialize = "T: ::serde::Serialize", deserialize = "T: ::serde::Deserialize<'de>"))]
    pub struct Listed<T = ::core::option::Option< ::core::primitive::i32> > {
        #[serde(deserialize_with = "::serde::Deserialize::deserialize")]
        l: ::core::option::Option< ::std::vec::Vec<T> > ,
        #[serde(skip)]
        __phantom: ::core::marker::PhantomData<fn() ->(T,)> ,
    }
    impl<T> Listed<T> {
        /// Returns the default value of `l`.
        fn __default_l() -> ::core::option::Option< ::std::vec::Vec<T> > {
            ::core::option::Option::None
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0() -> Self {
            Self { l: Self::__default_l(), __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Listed`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `l` is not `const`.
        #[allow(clippy::new_without_default)]
        pub fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns the pinned view of `l`.
        #[allow(clippy::unnecessary_unwrap)]
        pub const fn l(&self,) -> ::core::option::Option< &[T]> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec<T> > >();
            if ::core::option::Option::is_some(&self.l) {
                ::core::option::Option::Some(
                    ::std::vec::Vec::as_slice(
                        ::core::option::Option::unwrap(::core::option::Option::as_ref(&self.l))
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `l` by value, consuming `self`.
        pub fn into_l(
            self,
        ) -> ::core::option::Option< ::std::vec::Vec<T> > where Self: ::core::marker::Sized {
            self.l
        }
        /// Sets `l` and returns `self`.
        #[must_use]
        pub fn with_l(
            mut self,
            __vitrina_value: ::std::vec::Vec<T>
        ) -> Self where Self: ::core::marker::Sized {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec<T> > >();
            self.l = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `l` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub fn maybe_with_l(
            mut self,
            __vitrina_value: ::core::option::Option< ::std::vec::Vec<T> >
        ) -> Self where Self: ::core::marker::Sized {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec<T> > >();
            self.l = __vitrina_value;
            self
        }
    }
    impl<T> ::vitrina::Viewable for Listed<T> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<T> ::vitrina::ViewableMut for Listed<T> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<T> ::vitrina::ConstViewable for Listed<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T> ::vitrina::ConstViewableMut for Listed<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewable for Listed<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewableMut for Listed<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Both {
        #[serde(default = "super::app::Both::__default_n")]
        n: ::core::option::Option< ::core::primitive::i32> ,
    }
    impl Both {
        /// Returns the default value of `n`.
        fn __default_n() -> ::core::option::Option< ::core::primitive::i32> {
            ::core::option::Option::Some(7i32)
        }
        /// Creates a new `Both`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `n` is not `const`.
        #[allow(clippy::new_without_default)]
        pub fn new() -> Self {
            Self { n: Self::__default_n(), }
        }
        /// Returns a copy of `n`.
        pub const fn n(&self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.n
        }
        /// Returns `n` by value, consuming `self`.
        pub fn into_n(self,) -> ::core::option::Option< ::core::primitive::i32> {
            self.n
        }
        /// Sets `n` and returns `self`.
        #[must_use]
        pub const fn with_n(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.n = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `n` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub const fn maybe_with_n(
            mut self,
            __vitrina_value: ::core::option::Option< ::core::primitive::i32>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::i32> >();
            self.n = __vitrina_value;
            self
        }
    }
    impl ::vitrina::Viewable for Both {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Both {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Both {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Both {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Both {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Both {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[serde(bound(serialize = "T: ::serde::Serialize", deserialize = "T: ::serde::Deserialize<'de>"))]
    pub struct Wrapped<T> {
        v: T,
        #[serde(skip)]
        __phantom: ::core::marker::PhantomData<fn() ->(T,)> ,
    }
    impl<T> Wrapped<T> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_v: T) -> Self where T: ::core::marker::Sized {
            Self { v: __vitrina_v, __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Wrapped`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(v: T) -> Self where T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(v)
        }
        /// Returns a reference to `v`.
        pub const fn v(&self,) -> &T {
            &self.v
        }
        /// Returns `v` by value, consuming `self`.
        pub fn into_v(self,) -> T where T: ::core::marker::Sized, Self: ::core::marker::Sized {
            self.v
        }
    }
    impl<T> ::vitrina::Viewable for Wrapped<T> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<T> ::vitrina::ViewableMut for Wrapped<T> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<T> ::vitrina::ConstViewable for Wrapped<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T> ::vitrina::ConstViewableMut for Wrapped<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewable for Wrapped<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewableMut for Wrapped<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[serde(bound(serialize = "T: ::serde::Serialize, T::NonNull: ::serde::Serialize", deserialize = "T: ::serde::Deserialize<'de>, T::NonNull: ::serde::Deserialize<'de>"))]
    pub struct Page<T: ::vitrina::Nullness<super::Scope> > {
        first: T::NonNull,
        maybe: T,
        #[serde(skip)]
        __phantom: ::core::marker::PhantomData<fn() ->(T, T::NonNull)> ,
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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[serde(bound(serialize = "U: ::serde::Serialize, U::NonNull: ::serde::Serialize", deserialize = "U: ::serde::Deserialize<'de>, U::NonNull: ::serde::Deserialize<'de>"))]
    pub struct Shelf<U: ::vitrina::Nullness<super::Scope> > {
        page: super::app::Page<U> ,
        #[serde(skip)]
        __phantom: ::core::marker::PhantomData<fn() ->(U, U::NonNull)> ,
    }
    impl<U: ::vitrina::Nullness<super::Scope> > Shelf<U> {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_page: super::app::Page<U>) -> Self {
            Self { page: __vitrina_page, __phantom: ::core::marker::PhantomData, }
        }
        /// Creates a new `Shelf`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(page: super::app::Page<U>) -> Self {
            Self::__vitrina_ctor_0(page)
        }
        /// Returns a reference to `page`.
        pub const fn page(&self,) -> &super::app::Page<U> {
            &self.page
        }
        /// Returns `page` by value, consuming `self`.
        pub fn into_page(self,) -> super::app::Page<U> where Self: ::core::marker::Sized {
            self.page
        }
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::Viewable for Shelf<U> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ViewableMut for Shelf<U> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstViewable for Shelf<U> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstViewableMut for Shelf<U> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstOptionViewable
    for Shelf<U> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<U: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstOptionViewableMut
    for Shelf<U> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Holder {
        node: ::core::option::Option<super::app::NodeValue> ,
        hit: ::core::option::Option<super::app::Hit> ,
        color: super::app::Color,
    }
    impl Holder {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_color: super::app::Color) -> Self {
            Self {
                node: ::core::option::Option::None,
                hit: ::core::option::Option::None,
                color: __vitrina_color,
            }
        }
        /// Creates a new `Holder`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(color: super::app::Color) -> Self {
            Self::__vitrina_ctor_0(color)
        }
        /// Returns `node` as an `Option` of a reference.
        pub const fn node(&self,) -> ::core::option::Option< &super::app::NodeValue> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::NodeValue> >();
            ::core::option::Option::as_ref(&self.node)
        }
        /// Returns `node` by value, consuming `self`.
        pub fn into_node(self,) -> ::core::option::Option<super::app::NodeValue> {
            self.node
        }
        /// Sets `node` and returns `self`.
        #[must_use]
        pub fn with_node(mut self, __vitrina_value: super::app::NodeValue) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::NodeValue> >();
            self.node = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns `hit` as an `Option` of a reference.
        pub const fn hit(&self,) -> ::core::option::Option< &super::app::Hit> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Hit> >();
            ::core::option::Option::as_ref(&self.hit)
        }
        /// Returns `hit` by value, consuming `self`.
        pub fn into_hit(self,) -> ::core::option::Option<super::app::Hit> {
            self.hit
        }
        /// Sets `hit` and returns `self`.
        #[must_use]
        pub fn with_hit(mut self, __vitrina_value: super::app::Hit) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Hit> >();
            self.hit = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns a copy of `color`.
        pub const fn color(&self,) -> super::app::Color {
            self.color
        }
        /// Returns `color` by value, consuming `self`.
        pub fn into_color(self,) -> super::app::Color { self.color }
    }
    impl ::vitrina::Viewable for Holder {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Holder {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Holder {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Holder {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Holder {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Holder {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
