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
    /// A thing with an identity.
    pub trait Node: super::Typename {
        /// Its identity.
        fn id(&self) -> & ::core::primitive::str;
        fn name(&self) -> ::core::option::Option< & ::core::primitive::str> ;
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
    /// A thing with an identity.
    ///
    /// A value of any object type that implements `Node`.
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum NodeValue {
        User(super::app::User),
        Repo(super::app::Repo),
    }
    #[allow(clippy::large_enum_variant)]
    impl NodeValue {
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
                super::app::NodeValue::Repo(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Node for super::app::NodeValue {
        fn id(&self) -> & ::core::primitive::str {
            match self {
                super::app::NodeValue::User(__value) => super::app::Node::id(__value),
                super::app::NodeValue::Repo(__value) => super::app::Node::id(__value),
            }
        }
        fn name(&self) -> ::core::option::Option< & ::core::primitive::str> {
            match self {
                super::app::NodeValue::User(__value) => super::app::Node::name(__value),
                super::app::NodeValue::Repo(__value) => super::app::Node::name(__value),
            }
        }
    }
    pub trait Resource: super::Typename + super::app::Node {
        fn url(&self) -> & ::core::primitive::str;
        /// Those who watch it.
        fn watchers(&self) -> &[super::app::User];
        #[deprecated(note = "read `name`")]
        fn label(&self) -> ::core::option::Option< & ::core::primitive::str> ;
    }
    /// What every object that implements `Resource` has and no trait object can carry.
    pub trait ResourceExt: super::app::Resource {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    /// A value of any object type that implements `Resource`.
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum ResourceValue {
        Repo(super::app::Repo),
    }
    #[allow(clippy::large_enum_variant)]
    impl ResourceValue {
        /// Returns whether `self` is `Repo`.
        pub const fn is_repo(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for ResourceValue {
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
    impl ::vitrina::ViewableMut for ResourceValue {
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
    impl ::vitrina::ConstViewable for ResourceValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for ResourceValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for ResourceValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for ResourceValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::ResourceValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::ResourceValue::Repo(__value) => super::Typename::typename(__value),
            }
        }
    }
    #[allow(deprecated)]
    impl super::app::Resource for super::app::ResourceValue {
        fn url(&self) -> & ::core::primitive::str {
            match self {
                super::app::ResourceValue::Repo(__value) => super::app::Resource::url(__value),
            }
        }
        fn watchers(&self) -> &[super::app::User] {
            match self {
                super::app::ResourceValue::Repo(__value) => super::app::Resource::watchers(__value),
            }
        }
        fn label(&self) -> ::core::option::Option< & ::core::primitive::str> {
            match self {
                super::app::ResourceValue::Repo(__value) => super::app::Resource::label(__value),
            }
        }
    }
    impl super::app::Node for super::app::ResourceValue {
        fn id(&self) -> & ::core::primitive::str {
            match self {
                super::app::ResourceValue::Repo(__value) => super::app::Node::id(__value),
            }
        }
        fn name(&self) -> ::core::option::Option< & ::core::primitive::str> {
            match self {
                super::app::ResourceValue::Repo(__value) => super::app::Node::name(__value),
            }
        }
    }
    /// Nothing implements it.
    pub trait Lonely: super::Typename {
        fn n(&self) -> ::core::primitive::i32;
    }
    /// What every object that implements `Lonely` has and no trait object can carry.
    pub trait LonelyExt: super::app::Lonely {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    /// Nothing implements it.
    ///
    /// A value of any object type that implements `Lonely`.
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum LonelyValue {}
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for LonelyValue {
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
    impl ::vitrina::ViewableMut for LonelyValue {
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
    impl ::vitrina::ConstViewable for LonelyValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for LonelyValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for LonelyValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for LonelyValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::LonelyValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match *self {}
        }
    }
    impl super::app::Lonely for super::app::LonelyValue {
        fn n(&self) -> ::core::primitive::i32 {
            match *self {}
        }
    }
    /// Someone.
    #[derive(Debug, Clone)]
    pub struct User {
        id: ::packvec::Utf8Bytes,
        name: ::packvec::Utf8Bytes,
    }
    impl User {
        /// Creates a new `User`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(id: ::packvec::Utf8Bytes, name: ::packvec::Utf8Bytes) -> Self {
            Self { id, name, }
        }
        /// Returns the pinned view of `id`.
        pub fn id(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        /// Returns `id` by value, consuming `self`.
        pub fn into_id(self,) -> ::packvec::Utf8Bytes {
            self.id
        }
        /// Returns the pinned view of `name`.
        pub fn name(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.name)
        }
        /// Returns `name` by value, consuming `self`.
        pub fn into_name(self,) -> ::packvec::Utf8Bytes { self.name }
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
        fn name(&self) -> ::core::option::Option< & ::core::primitive::str> {
            ::core::option::Option::Some(< ::packvec::Utf8Bytes> ::as_str(&self.name))
        }
    }
    impl super::app::NodeExt for super::app::User {
        const TYPENAME: &'static ::core::primitive::str = "User";
        type Value = super::app::NodeValue;
        fn into_value(self) -> super::app::NodeValue {
            super::app::NodeValue::User(self)
        }
    }
    #[derive(Debug, Clone)]
    pub struct Repo {
        id: ::packvec::Utf8Bytes,
        name: ::core::option::Option< ::packvec::Utf8Bytes> ,
        url: ::packvec::Utf8Bytes,
        watchers: ::std::vec::Vec<super::app::User> ,
        #[deprecated(note = "read `name`")]
        label: ::core::option::Option< ::packvec::Utf8Bytes> ,
        owner: ::core::option::Option< ::std::boxed::Box<super::app::NodeValue> > ,
    }
    impl Repo {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0_build(
            __vitrina_f0: ::packvec::Utf8Bytes,
            __vitrina_f1: ::core::option::Option< ::packvec::Utf8Bytes> ,
            __vitrina_f2: ::packvec::Utf8Bytes,
            __vitrina_f3: ::std::vec::Vec<super::app::User> ,
            __vitrina_f4: ::core::option::Option< ::packvec::Utf8Bytes> ,
            __vitrina_f5: ::core::option::Option< ::std::boxed::Box<super::app::NodeValue> >
        ) -> Self {
            Self {
                id: __vitrina_f0,
                name: __vitrina_f1,
                url: __vitrina_f2,
                watchers: __vitrina_f3,
                #[allow(deprecated)]
                label: __vitrina_f4,
                owner: __vitrina_f5,
            }
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_id: ::packvec::Utf8Bytes,
            __vitrina_url: ::packvec::Utf8Bytes,
            __vitrina_watchers: ::std::vec::Vec<super::app::User>
        ) -> Self {
            Self::__vitrina_ctor_0_build(
                __vitrina_id,
                ::core::option::Option::None,
                __vitrina_url,
                __vitrina_watchers,
                ::core::option::Option::None,
                ::core::option::Option::None
            )
        }
        /// Creates a new `Repo`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            id: ::packvec::Utf8Bytes,
            url: ::packvec::Utf8Bytes,
            watchers: ::std::vec::Vec<super::app::User>
        ) -> Self {
            Self::__vitrina_ctor_0(id, url, watchers)
        }
        /// Returns the pinned view of `id`.
        pub fn id(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        /// Returns `id` by value, consuming `self`.
        pub fn into_id(self,) -> ::packvec::Utf8Bytes {
            self.id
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
        /// Returns the pinned view of `url`.
        pub fn url(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.url)
        }
        /// Returns `url` by value, consuming `self`.
        pub fn into_url(self,) -> ::packvec::Utf8Bytes {
            self.url
        }
        /// Returns the pinned view of `watchers`.
        pub const fn watchers(&self,) -> &[super::app::User] {
            ::std::vec::Vec::as_slice(&self.watchers)
        }
        /// Returns `watchers` by value, consuming `self`.
        pub fn into_watchers(self,) -> ::std::vec::Vec<super::app::User> {
            self.watchers
        }
        /// Returns the pinned view of `label`.
        #[deprecated(note = "read `name`")]
        #[allow(clippy::unnecessary_unwrap)]
        pub fn label(&self,) -> ::core::option::Option< & ::core::primitive::str> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            if ::core::option::Option::is_some(
                {
                    #[allow(deprecated)]
                    let __vitrina_dep = &self.label;
                    __vitrina_dep
                }
            ) {
                ::core::option::Option::Some(
                    < ::packvec::Utf8Bytes> ::as_str(
                        ::core::option::Option::unwrap(
                            ::core::option::Option::as_ref(
                                {
                                    #[allow(deprecated)]
                                    let __vitrina_dep = &self.label;
                                    __vitrina_dep
                                }
                            )
                        )
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `label` by value, consuming `self`.
        #[deprecated(note = "read `name`")]
        pub fn into_label(self,) -> ::core::option::Option< ::packvec::Utf8Bytes> {
            {
                #[allow(deprecated)]
                let __vitrina_dep = self.label;
                __vitrina_dep
            }
        }
        /// Sets `label` and returns `self`.
        #[deprecated(note = "read `name`")]
        #[must_use]
        pub fn with_label(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            let __vitrina_rhs = __vitrina_value;
            #[allow(deprecated)]
            {
                self.label = ::core::option::Option::Some(__vitrina_rhs);
            }
            self
        }
        /// Returns the view of `owner`.
        pub const fn owner(&self,) -> ::vitrina::View<'_, ::core::option::Option< ::std::boxed::Box<super::app::NodeValue> > > {
            << ::core::option::Option< ::std::boxed::Box<super::app::NodeValue> > as ::vitrina::ConstViewable> ::Viewer> ::view(
                & < ::core::option::Option< ::std::boxed::Box<super::app::NodeValue> > as ::vitrina::ConstViewable> ::VIEWER,
                &self.owner
            )
        }
        /// Returns `owner` by value, consuming `self`.
        pub fn into_owner(
            self,
        ) -> ::core::option::Option< ::std::boxed::Box<super::app::NodeValue> > {
            self.owner
        }
        /// Sets `owner` and returns `self`.
        #[must_use]
        pub fn with_owner(
            mut self,
            __vitrina_value: ::std::boxed::Box<super::app::NodeValue>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::boxed::Box<super::app::NodeValue> > >();
            self.owner = ::core::option::Option::Some(__vitrina_value);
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
    impl super::Typename for super::app::Repo {
        fn typename(&self) -> &'static ::core::primitive::str {
            "Repo"
        }
    }
    impl super::app::Node for super::app::Repo {
        fn id(&self) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
        }
        fn name(&self) -> ::core::option::Option< & ::core::primitive::str> {
            match &self.name {
                ::core::option::Option::Some(
                    __value
                ) => ::core::option::Option::Some(< ::packvec::Utf8Bytes> ::as_str(__value)),
                ::core::option::Option::None => ::core::option::Option::None,
            }
        }
    }
    impl super::app::NodeExt for super::app::Repo {
        const TYPENAME: &'static ::core::primitive::str = "Repo";
        type Value = super::app::NodeValue;
        fn into_value(self) -> super::app::NodeValue {
            super::app::NodeValue::Repo(self)
        }
    }
    #[allow(deprecated)]
    impl super::app::Resource for super::app::Repo {
        fn url(&self) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.url)
        }
        fn watchers(&self) -> &[super::app::User] {
            ::std::vec::Vec::as_slice(&self.watchers)
        }
        fn label(&self) -> ::core::option::Option< & ::core::primitive::str> {
            match &self.label {
                ::core::option::Option::Some(
                    __value
                ) => ::core::option::Option::Some(< ::packvec::Utf8Bytes> ::as_str(__value)),
                ::core::option::Option::None => ::core::option::Option::None,
            }
        }
    }
    impl super::app::ResourceExt for super::app::Repo {
        const TYPENAME: &'static ::core::primitive::str = "Repo";
        type Value = super::app::ResourceValue;
        fn into_value(self) -> super::app::ResourceValue {
            super::app::ResourceValue::Repo(self)
        }
    }
}
