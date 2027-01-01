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
impl ::vitrina::Nullness<self::Scope> for self::app::User {
    type NonNull = Self;
}
pub mod app {
    /// A thing with an identity.
    pub trait Node: super::Typename {
        fn id(&self) -> & ::core::primitive::str;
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
    }
    /// What leads to one thing.
    pub trait Edge<T> : super::Typename {
        fn node(&self) -> &T;
    }
    /// What every object that implements `Edge` has and no trait object can carry.
    pub trait EdgeExt<T> : super::app::Edge<T> {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    #[cfg_attr(
        not(doctest),
        doc = "What leads to one thing.\n\nA value of any object type that implements `Edge<User>`."
    )]
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    #[allow(rustdoc::all)]
    pub enum EdgeUserValue {
        UserEdge(super::app::UserEdge),
    }
    #[allow(clippy::large_enum_variant)]
    impl EdgeUserValue {
        /// Returns whether `self` is `UserEdge`.
        pub const fn is_user_edge(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for EdgeUserValue {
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
    impl ::vitrina::ViewableMut for EdgeUserValue {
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
    impl ::vitrina::ConstViewable for EdgeUserValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for EdgeUserValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for EdgeUserValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for EdgeUserValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::EdgeUserValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::EdgeUserValue::UserEdge(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Edge<super::app::User> for super::app::EdgeUserValue {
        fn node(&self) -> &super::app::User {
            match self {
                super::app::EdgeUserValue::UserEdge(
                    __value
                ) => <super::app::UserEdge as super::app::Edge<super::app::User> > ::node(__value),
            }
        }
    }
    /// What holds things of one kind.
    pub trait Holder<T: ::vitrina::Nullness<super::Scope> > : super::Typename {
        fn item(&self) -> &T::NonNull;
        fn maybe(&self) -> &T;
        fn items(&self) -> &[T::NonNull];
    }
    /// What every object that implements `Holder` has and no trait object can carry.
    pub trait HolderExt<T: ::vitrina::Nullness<super::Scope> > : super::app::Holder<T> {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
    }
    pub trait Shelf<T: ::vitrina::Nullness<super::Scope> > : super::Typename + super::app::Holder<T>
    where
        T::NonNull: super::app::Node {}
    /// What every object that implements `Shelf` has and no trait object can carry.
    pub trait ShelfExt<T: ::vitrina::Nullness<super::Scope> > : super::app::Shelf<T>
    where
        T::NonNull: super::app::Node {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
    }
    pub trait Count<T> : super::Typename {
        fn n(&self) -> ::core::option::Option< ::core::primitive::i32> ;
    }
    /// What every object that implements `Count` has and no trait object can carry.
    pub trait CountExt<T> : super::app::Count<T> {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    #[cfg_attr(
        not(doctest),
        doc = "A value of any object type that implements `Count<Int>`."
    )]
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    #[allow(rustdoc::all)]
    pub enum CountIntValue {
        Twice(super::app::Twice),
    }
    #[allow(clippy::large_enum_variant)]
    impl CountIntValue {
        /// Returns whether `self` is `Twice`.
        pub const fn is_twice(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for CountIntValue {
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
    impl ::vitrina::ViewableMut for CountIntValue {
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
    impl ::vitrina::ConstViewable for CountIntValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for CountIntValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for CountIntValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for CountIntValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::CountIntValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::CountIntValue::Twice(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Count< ::core::option::Option< ::core::primitive::i32> > for super::app::CountIntValue {
        fn n(&self) -> ::core::option::Option< ::core::primitive::i32> {
            match self {
                super::app::CountIntValue::Twice(
                    __value
                ) => <super::app::Twice as super::app::Count< ::core::option::Option< ::core::primitive::i32> > > ::n(
                    __value
                ),
            }
        }
    }
    #[cfg_attr(
        not(doctest),
        doc = "A value of any object type that implements `Count<Int!>`."
    )]
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    #[allow(rustdoc::all)]
    pub enum CountIntNonNullValue {
        Twice(super::app::Twice),
    }
    #[allow(clippy::large_enum_variant)]
    impl CountIntNonNullValue {
        /// Returns whether `self` is `Twice`.
        pub const fn is_twice(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for CountIntNonNullValue {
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
    impl ::vitrina::ViewableMut for CountIntNonNullValue {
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
    impl ::vitrina::ConstViewable for CountIntNonNullValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for CountIntNonNullValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for CountIntNonNullValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for CountIntNonNullValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::CountIntNonNullValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::CountIntNonNullValue::Twice(
                    __value
                ) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Count< ::core::primitive::i32> for super::app::CountIntNonNullValue {
        fn n(&self) -> ::core::option::Option< ::core::primitive::i32> {
            match self {
                super::app::CountIntNonNullValue::Twice(
                    __value
                ) => <super::app::Twice as super::app::Count< ::core::primitive::i32> > ::n(
                    __value
                ),
            }
        }
    }
    pub trait Named: super::Typename + super::app::Count< ::core::option::Option< ::core::primitive::i32> > {}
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
        Twice(super::app::Twice),
    }
    #[allow(clippy::large_enum_variant)]
    impl NamedValue {
        /// Returns whether `self` is `Twice`.
        pub const fn is_twice(&self,) -> ::core::primitive::bool { true }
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
                super::app::NamedValue::Twice(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Named for super::app::NamedValue {}
    impl super::app::Count< ::core::option::Option< ::core::primitive::i32> > for super::app::NamedValue {
        fn n(&self) -> ::core::option::Option< ::core::primitive::i32> {
            match self {
                super::app::NamedValue::Twice(
                    __value
                ) => <super::app::Twice as super::app::Count< ::core::option::Option< ::core::primitive::i32> > > ::n(
                    __value
                ),
            }
        }
    }
    /// What lends another.
    pub trait Rack: super::Typename {
        fn count(
            &self
        ) -> ::core::option::Option< &dyn super::app::Count< ::core::option::Option< ::core::primitive::i32> > > ;
    }
    /// What every object that implements `Rack` has and no trait object can carry.
    pub trait RackExt: super::app::Rack {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    /// What lends another.
    ///
    /// A value of any object type that implements `Rack`.
    #[derive(Debug, Clone)]
    #[allow(clippy::large_enum_variant)]
    pub enum RackValue {
        Stand(super::app::Stand),
    }
    #[allow(clippy::large_enum_variant)]
    impl RackValue {
        /// Returns whether `self` is `Stand`.
        pub const fn is_stand(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for RackValue {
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
    impl ::vitrina::ViewableMut for RackValue {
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
    impl ::vitrina::ConstViewable for RackValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for RackValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for RackValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for RackValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::RackValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::RackValue::Stand(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Rack for super::app::RackValue {
        fn count(
            &self
        ) -> ::core::option::Option< &dyn super::app::Count< ::core::option::Option< ::core::primitive::i32> > > {
            match self {
                super::app::RackValue::Stand(__value) => super::app::Rack::count(__value),
            }
        }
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
    impl super::Typename for super::app::User {
        fn typename(&self) -> &'static ::core::primitive::str {
            "User"
        }
    }
    impl super::app::Node for super::app::User {
        fn id(&self) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.id)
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
    pub struct UserEdge {
        node: super::app::User,
    }
    impl UserEdge {
        /// Creates a new `UserEdge`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(node: super::app::User) -> Self {
            Self { node, }
        }
        /// Returns a reference to `node`.
        pub const fn node(&self,) -> &super::app::User {
            &self.node
        }
        /// Returns `node` by value, consuming `self`.
        pub fn into_node(self,) -> super::app::User { self.node }
    }
    impl ::vitrina::Viewable for UserEdge {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for UserEdge {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for UserEdge {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for UserEdge {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for UserEdge {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for UserEdge {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::UserEdge {
        fn typename(&self) -> &'static ::core::primitive::str {
            "UserEdge"
        }
    }
    impl super::app::Edge<super::app::User> for super::app::UserEdge {
        fn node(&self) -> &super::app::User {
            &self.node
        }
    }
    impl super::app::EdgeExt<super::app::User> for super::app::UserEdge {
        const TYPENAME: &'static ::core::primitive::str = "UserEdge";
        type Value = super::app::EdgeUserValue;
        fn into_value(self) -> super::app::EdgeUserValue {
            super::app::EdgeUserValue::UserEdge(self)
        }
    }
    #[derive(Debug, Clone)]
    pub struct Users {
        item: super::app::User,
        maybe: ::core::option::Option<super::app::User> ,
        items: ::std::vec::Vec<super::app::User> ,
    }
    impl Users {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_item: super::app::User,
            __vitrina_items: ::std::vec::Vec<super::app::User>
        ) -> Self {
            Self {
                item: __vitrina_item,
                maybe: ::core::option::Option::None,
                items: __vitrina_items,
            }
        }
        /// Creates a new `Users`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(item: super::app::User, items: ::std::vec::Vec<super::app::User>) -> Self {
            Self::__vitrina_ctor_0(item, items)
        }
        /// Returns a reference to `item`.
        pub const fn item(&self,) -> &super::app::User {
            &self.item
        }
        /// Returns `item` by value, consuming `self`.
        pub fn into_item(self,) -> super::app::User {
            self.item
        }
        /// Returns `maybe` as an `Option` of a reference.
        pub const fn maybe(&self,) -> ::core::option::Option< &super::app::User> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::User> >();
            ::core::option::Option::as_ref(&self.maybe)
        }
        /// Returns `maybe` by value, consuming `self`.
        pub fn into_maybe(self,) -> ::core::option::Option<super::app::User> {
            self.maybe
        }
        /// Sets `maybe` and returns `self`.
        #[must_use]
        pub fn with_maybe(mut self, __vitrina_value: super::app::User) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::User> >();
            self.maybe = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns the pinned view of `items`.
        pub const fn items(&self,) -> &[super::app::User] {
            ::std::vec::Vec::as_slice(&self.items)
        }
        /// Returns `items` by value, consuming `self`.
        pub fn into_items(self,) -> ::std::vec::Vec<super::app::User> { self.items }
    }
    impl ::vitrina::Viewable for Users {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Users {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Users {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Users {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Users {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Users {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::Users {
        fn typename(&self) -> &'static ::core::primitive::str {
            "Users"
        }
    }
    impl super::app::Holder< ::core::option::Option<super::app::User> >
    for super::app::Users {
        fn item(&self) -> &super::app::User {
            &self.item
        }
        fn maybe(&self) -> & ::core::option::Option<super::app::User> {
            &self.maybe
        }
        fn items(&self) -> &[super::app::User] {
            ::std::vec::Vec::as_slice(&self.items)
        }
    }
    impl super::app::HolderExt< ::core::option::Option<super::app::User> >
    for super::app::Users {
        const TYPENAME: &'static ::core::primitive::str = "Users";
    }
    #[derive(Debug, Clone)]
    pub struct Row<T: ::vitrina::Nullness<super::Scope> > where T::NonNull: super::app::Node {
        item: T::NonNull,
        maybe: T,
        items: ::std::vec::Vec<T::NonNull> ,
        __phantom: ::core::marker::PhantomData<fn() ->(T, T::NonNull)> ,
    }
    impl<T: ::vitrina::Nullness<super::Scope> > Row<T> where T::NonNull: super::app::Node {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_item: T::NonNull,
            __vitrina_maybe: T,
            __vitrina_items: ::std::vec::Vec<T::NonNull>
        ) -> Self where T::NonNull: ::core::marker::Sized, T: ::core::marker::Sized {
            Self {
                item: __vitrina_item,
                maybe: __vitrina_maybe,
                items: __vitrina_items,
                __phantom: ::core::marker::PhantomData,
            }
        }
        /// Creates a new `Row`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            item: T::NonNull,
            maybe: T,
            items: ::std::vec::Vec<T::NonNull>
        ) -> Self where T::NonNull: ::core::marker::Sized, T: ::core::marker::Sized {
            Self::__vitrina_ctor_0(item, maybe, items)
        }
        /// Returns a reference to `item`.
        pub const fn item(&self,) -> &T::NonNull {
            &self.item
        }
        /// Returns `item` by value, consuming `self`.
        pub fn into_item(self,) -> T::NonNull
        where
            T::NonNull: ::core::marker::Sized,
            Self: ::core::marker::Sized {
            self.item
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
        pub const fn items(&self,) -> &[T::NonNull] {
            ::std::vec::Vec::as_slice(&self.items)
        }
        /// Returns `items` by value, consuming `self`.
        pub fn into_items(self,) -> ::std::vec::Vec<T::NonNull> where Self: ::core::marker::Sized {
            self.items
        }
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::Viewable for Row<T>
    where
        T::NonNull: super::app::Node {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> { self }
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ViewableMut for Row<T>
    where
        T::NonNull: super::app::Node {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> { self }
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstViewable for Row<T>
    where
        T::NonNull: super::app::Node {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstViewableMut for Row<T>
    where
        T::NonNull: super::app::Node {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstOptionViewable for Row<T>
    where
        T::NonNull: super::app::Node {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T: ::vitrina::Nullness<super::Scope> > ::vitrina::ConstOptionViewableMut for Row<T>
    where
        T::NonNull: super::app::Node {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl<T: ::vitrina::Nullness<super::Scope> > super::Typename for super::app::Row<T>
    where
        T::NonNull: super::app::Node {
        fn typename(&self) -> &'static ::core::primitive::str { "Row" }
    }
    impl<T: ::vitrina::Nullness<super::Scope> > super::app::Holder<T> for super::app::Row<T>
    where
        T::NonNull: super::app::Node {
        fn item(&self) -> &T::NonNull { &self.item }
        fn maybe(&self) -> &T { &self.maybe }
        fn items(&self) -> &[T::NonNull] { ::std::vec::Vec::as_slice(&self.items) }
    }
    impl<T: ::vitrina::Nullness<super::Scope> > super::app::HolderExt<T> for super::app::Row<T>
    where
        T::NonNull: super::app::Node {
        const TYPENAME: &'static ::core::primitive::str = "Row";
    }
    impl<T: ::vitrina::Nullness<super::Scope> > super::app::Shelf<T> for super::app::Row<T>
    where
        T::NonNull: super::app::Node {}
    impl<T: ::vitrina::Nullness<super::Scope> > super::app::ShelfExt<T> for super::app::Row<T>
    where
        T::NonNull: super::app::Node {
        const TYPENAME: &'static ::core::primitive::str = "Row";
    }
    #[derive(Debug, Clone)]
    pub struct Twice {
        n: ::core::option::Option< ::core::primitive::i32> ,
    }
    impl Twice {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { n: ::core::option::Option::None, }
        }
        /// Creates a new `Twice`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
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
    }
    impl ::vitrina::Viewable for Twice {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Twice {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Twice {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Twice {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Twice {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Twice {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::Twice {
        fn typename(&self) -> &'static ::core::primitive::str {
            "Twice"
        }
    }
    impl super::app::Named for super::app::Twice {}
    impl super::app::NamedExt for super::app::Twice {
        const TYPENAME: &'static ::core::primitive::str = "Twice";
        type Value = super::app::NamedValue;
        fn into_value(self) -> super::app::NamedValue {
            super::app::NamedValue::Twice(self)
        }
    }
    impl super::app::Count< ::core::option::Option< ::core::primitive::i32> >
    for super::app::Twice {
        fn n(&self) -> ::core::option::Option< ::core::primitive::i32> {
            self.n
        }
    }
    impl super::app::CountExt< ::core::option::Option< ::core::primitive::i32> >
    for super::app::Twice {
        const TYPENAME: &'static ::core::primitive::str = "Twice";
        type Value = super::app::CountIntValue;
        fn into_value(self) -> super::app::CountIntValue {
            super::app::CountIntValue::Twice(self)
        }
    }
    impl super::app::Count< ::core::primitive::i32> for super::app::Twice {
        fn n(&self) -> ::core::option::Option< ::core::primitive::i32> {
            self.n
        }
    }
    impl super::app::CountExt< ::core::primitive::i32> for super::app::Twice {
        const TYPENAME: &'static ::core::primitive::str = "Twice";
        type Value = super::app::CountIntNonNullValue;
        fn into_value(self) -> super::app::CountIntNonNullValue {
            super::app::CountIntNonNullValue::Twice(self)
        }
    }
    #[derive(Debug, Clone)]
    pub struct Stand {
        count: ::core::option::Option<super::app::Twice> ,
    }
    impl Stand {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { count: ::core::option::Option::None, }
        }
        /// Creates a new `Stand`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns `count` as an `Option` of a reference.
        pub const fn count(&self,) -> ::core::option::Option< &super::app::Twice> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Twice> >();
            ::core::option::Option::as_ref(&self.count)
        }
        /// Returns `count` by value, consuming `self`.
        pub fn into_count(self,) -> ::core::option::Option<super::app::Twice> {
            self.count
        }
        /// Sets `count` and returns `self`.
        #[must_use]
        pub fn with_count(mut self, __vitrina_value: super::app::Twice) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Twice> >();
            self.count = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    impl ::vitrina::Viewable for Stand {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Stand {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Stand {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Stand {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Stand {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Stand {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::Stand {
        fn typename(&self) -> &'static ::core::primitive::str {
            "Stand"
        }
    }
    impl super::app::Rack for super::app::Stand {
        fn count(
            &self
        ) -> ::core::option::Option< &dyn super::app::Count< ::core::option::Option< ::core::primitive::i32> > > {
            match &self.count {
                ::core::option::Option::Some(__value) => ::core::option::Option::Some(__value),
                ::core::option::Option::None => ::core::option::Option::None,
            }
        }
    }
    impl super::app::RackExt for super::app::Stand {
        const TYPENAME: &'static ::core::primitive::str = "Stand";
        type Value = super::app::RackValue;
        fn into_value(self) -> super::app::RackValue {
            super::app::RackValue::Stand(self)
        }
    }
    #[derive(Debug, Clone)]
    pub struct Page {
        rows: super::app::Row< ::core::option::Option<super::app::User> > ,
        named: ::core::option::Option<super::app::NamedValue> ,
    }
    impl Page {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_rows: super::app::Row< ::core::option::Option<super::app::User> >
        ) -> Self {
            Self { rows: __vitrina_rows, named: ::core::option::Option::None, }
        }
        /// Creates a new `Page`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            rows: super::app::Row< ::core::option::Option<super::app::User> >
        ) -> Self {
            Self::__vitrina_ctor_0(rows)
        }
        /// Returns a reference to `rows`.
        pub const fn rows(&self,) -> &super::app::Row< ::core::option::Option<super::app::User> > {
            &self.rows
        }
        /// Returns `rows` by value, consuming `self`.
        pub fn into_rows(self,) -> super::app::Row< ::core::option::Option<super::app::User> > {
            self.rows
        }
        /// Returns `named` as an `Option` of a reference.
        pub const fn named(&self,) -> ::core::option::Option< &super::app::NamedValue> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::NamedValue> >();
            ::core::option::Option::as_ref(&self.named)
        }
        /// Returns `named` by value, consuming `self`.
        pub fn into_named(self,) -> ::core::option::Option<super::app::NamedValue> {
            self.named
        }
        /// Sets `named` and returns `self`.
        #[must_use]
        pub fn with_named(mut self, __vitrina_value: super::app::NamedValue) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::NamedValue> >();
            self.named = ::core::option::Option::Some(__vitrina_value);
            self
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
    pub struct Tally {
        one: ::core::option::Option<super::app::CountIntValue> ,
        other: ::core::option::Option<super::app::CountIntNonNullValue> ,
        edges: ::std::vec::Vec<super::app::EdgeUserValue> ,
    }
    impl Tally {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_edges: ::std::vec::Vec<super::app::EdgeUserValue>
        ) -> Self {
            Self {
                one: ::core::option::Option::None,
                other: ::core::option::Option::None,
                edges: __vitrina_edges,
            }
        }
        /// Creates a new `Tally`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(edges: ::std::vec::Vec<super::app::EdgeUserValue>) -> Self {
            Self::__vitrina_ctor_0(edges)
        }
        /// Returns `one` as an `Option` of a reference.
        pub const fn one(&self,) -> ::core::option::Option< &super::app::CountIntValue> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::CountIntValue> >();
            ::core::option::Option::as_ref(&self.one)
        }
        /// Returns `one` by value, consuming `self`.
        pub fn into_one(self,) -> ::core::option::Option<super::app::CountIntValue> {
            self.one
        }
        /// Sets `one` and returns `self`.
        #[must_use]
        pub fn with_one(mut self, __vitrina_value: super::app::CountIntValue) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::CountIntValue> >();
            self.one = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns `other` as an `Option` of a reference.
        pub const fn other(&self,) -> ::core::option::Option< &super::app::CountIntNonNullValue> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::CountIntNonNullValue> >();
            ::core::option::Option::as_ref(&self.other)
        }
        /// Returns `other` by value, consuming `self`.
        pub fn into_other(self,) -> ::core::option::Option<super::app::CountIntNonNullValue> {
            self.other
        }
        /// Sets `other` and returns `self`.
        #[must_use]
        pub fn with_other(mut self, __vitrina_value: super::app::CountIntNonNullValue) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::CountIntNonNullValue> >();
            self.other = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns the pinned view of `edges`.
        pub const fn edges(&self,) -> &[super::app::EdgeUserValue] {
            ::std::vec::Vec::as_slice(&self.edges)
        }
        /// Returns `edges` by value, consuming `self`.
        pub fn into_edges(self,) -> ::std::vec::Vec<super::app::EdgeUserValue> { self.edges }
    }
    impl ::vitrina::Viewable for Tally {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Tally {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Tally {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Tally {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Tally {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Tally {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    /// What a type is told apart by.
    pub trait Tag<X> {}
    impl super::app::Tag<super::app::Level> for super::app::Level {}
    impl super::app::Tag< ::core::option::Option< ::core::primitive::i32> >
    for super::app::Level {}
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub enum Level {
        Low,
    }
    impl Level {
        /// Returns whether `self` is `Low`.
        pub const fn is_low(&self,) -> ::core::primitive::bool {
            true
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            match *self {
                Self::Low => "LOW",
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
}
