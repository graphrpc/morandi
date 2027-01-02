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
#[allow(clippy::mutable_key_type)]
pub mod app {
    pub type Key = ::core::primitive::u64;
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::mutable_key_type)]
    #[allow(clippy::too_many_arguments)]
    pub struct Record {
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Text>")]
        a: ::core::primitive::i64,
        #[serde(default)]
        #[serde(with = "::morandi_client::wire::As::<::core::option::Option<::morandi_client::wire::Text>>")]
        b: ::core::option::Option< ::core::primitive::u64> ,
        #[serde(with = "::morandi_client::wire::As::<::std::vec::Vec<::morandi_client::wire::Text>>")]
        c: ::std::vec::Vec< ::core::primitive::i128> ,
        #[serde(default)]
        #[serde(with = "::morandi_client::wire::As::<::core::option::Option<::std::vec::Vec<::core::option::Option<::morandi_client::wire::Text>>>>")]
        d: ::core::option::Option< ::std::vec::Vec< ::core::option::Option< ::core::primitive::u64> > > ,
        e: ::core::primitive::i32,
        f: ::core::primitive::u32,
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Text>")]
        g: ::core::primitive::u64,
        ratio: ::core::primitive::f64,
        label: ::packvec::Utf8Bytes,
        note: ::core::option::Option< ::packvec::Utf8Bytes> ,
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Entries<::morandi_client::wire::Same,::morandi_client::wire::Same>>")]
        counts: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32> ,
        #[serde(rename = "byId")]
        #[serde(default)]
        #[serde(with = "::morandi_client::wire::As::<::core::option::Option<::morandi_client::wire::Entries<::morandi_client::wire::Text,::std::vec::Vec<::morandi_client::wire::Text>>>>")]
        by_id: ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, ::std::vec::Vec< ::core::primitive::i64> > > ,
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Entries<::morandi_client::wire::Same,::morandi_client::wire::Entries<::morandi_client::wire::Same,::morandi_client::wire::Text>>>")]
        nested: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > ,
        #[serde(rename = "wideSet")]
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Members<::morandi_client::wire::Text>>")]
        wide_set: ::std::collections::HashSet< ::core::primitive::u64> ,
        #[serde(rename = "textSet")]
        text_set: ::std::collections::HashSet< ::packvec::Utf8Bytes> ,
    }
    #[allow(clippy::mutable_key_type)]
    #[allow(clippy::too_many_arguments)]
    impl Record {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(
            __vitrina_a: ::core::primitive::i64,
            __vitrina_c: ::std::vec::Vec< ::core::primitive::i128> ,
            __vitrina_e: ::core::primitive::i32,
            __vitrina_f: ::core::primitive::u32,
            __vitrina_g: ::core::primitive::u64,
            __vitrina_ratio: ::core::primitive::f64,
            __vitrina_label: ::packvec::Utf8Bytes,
            __vitrina_counts: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32> ,
            __vitrina_nested: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > ,
            __vitrina_wide_set: ::std::collections::HashSet< ::core::primitive::u64> ,
            __vitrina_text_set: ::std::collections::HashSet< ::packvec::Utf8Bytes>
        ) -> Self {
            Self {
                a: __vitrina_a,
                b: ::core::option::Option::None,
                c: __vitrina_c,
                d: ::core::option::Option::None,
                e: __vitrina_e,
                f: __vitrina_f,
                g: __vitrina_g,
                ratio: __vitrina_ratio,
                label: __vitrina_label,
                note: ::core::option::Option::None,
                counts: __vitrina_counts,
                by_id: ::core::option::Option::None,
                nested: __vitrina_nested,
                wide_set: __vitrina_wide_set,
                text_set: __vitrina_text_set,
            }
        }
        /// Creates a new `Record`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            a: ::core::primitive::i64,
            c: ::std::vec::Vec< ::core::primitive::i128> ,
            e: ::core::primitive::i32,
            f: ::core::primitive::u32,
            g: ::core::primitive::u64,
            ratio: ::core::primitive::f64,
            label: ::packvec::Utf8Bytes,
            counts: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32> ,
            nested: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > ,
            wide_set: ::std::collections::HashSet< ::core::primitive::u64> ,
            text_set: ::std::collections::HashSet< ::packvec::Utf8Bytes>
        ) -> Self {
            Self::__vitrina_ctor_0(
                a,
                c,
                e,
                f,
                g,
                ratio,
                label,
                counts,
                nested,
                wide_set,
                text_set
            )
        }
        /// Returns a copy of `a`.
        pub const fn a(&self,) -> ::core::primitive::i64 {
            self.a
        }
        /// Returns `a` by value, consuming `self`.
        pub fn into_a(self,) -> ::core::primitive::i64 {
            self.a
        }
        /// Returns a copy of `b`.
        pub const fn b(&self,) -> ::core::option::Option< ::core::primitive::u64> {
            self.b
        }
        /// Returns `b` by value, consuming `self`.
        pub fn into_b(self,) -> ::core::option::Option< ::core::primitive::u64> {
            self.b
        }
        /// Sets `b` and returns `self`.
        #[must_use]
        pub const fn with_b(mut self, __vitrina_value: ::core::primitive::u64) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::u64> >();
            self.b = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns the pinned view of `c`.
        pub const fn c(&self,) -> &[::core::primitive::i128] {
            ::std::vec::Vec::as_slice(&self.c)
        }
        /// Returns `c` by value, consuming `self`.
        pub fn into_c(self,) -> ::std::vec::Vec< ::core::primitive::i128> {
            self.c
        }
        /// Returns the pinned view of `d`.
        #[allow(clippy::unnecessary_unwrap)]
        pub const fn d(
            &self,
        ) -> ::core::option::Option< &[::core::option::Option< ::core::primitive::u64>]> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec< ::core::option::Option< ::core::primitive::u64> > > >();
            if ::core::option::Option::is_some(&self.d) {
                ::core::option::Option::Some(
                    ::std::vec::Vec::as_slice(
                        ::core::option::Option::unwrap(::core::option::Option::as_ref(&self.d))
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `d` by value, consuming `self`.
        pub fn into_d(
            self,
        ) -> ::core::option::Option< ::std::vec::Vec< ::core::option::Option< ::core::primitive::u64> > > {
            self.d
        }
        /// Sets `d` and returns `self`.
        #[must_use]
        pub fn with_d(
            mut self,
            __vitrina_value: ::std::vec::Vec< ::core::option::Option< ::core::primitive::u64> >
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec< ::core::option::Option< ::core::primitive::u64> > > >();
            self.d = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns a copy of `e`.
        pub const fn e(&self,) -> ::core::primitive::i32 {
            self.e
        }
        /// Returns `e` by value, consuming `self`.
        pub fn into_e(self,) -> ::core::primitive::i32 {
            self.e
        }
        /// Returns a copy of `f`.
        pub const fn f(&self,) -> ::core::primitive::u32 {
            self.f
        }
        /// Returns `f` by value, consuming `self`.
        pub fn into_f(self,) -> ::core::primitive::u32 {
            self.f
        }
        /// Returns a copy of `g`.
        pub const fn g(&self,) -> ::core::primitive::u64 {
            self.g
        }
        /// Returns `g` by value, consuming `self`.
        pub fn into_g(self,) -> ::core::primitive::u64 {
            self.g
        }
        /// Returns a copy of `ratio`.
        pub const fn ratio(&self,) -> ::core::primitive::f64 {
            self.ratio
        }
        /// Returns `ratio` by value, consuming `self`.
        pub fn into_ratio(self,) -> ::core::primitive::f64 {
            self.ratio
        }
        /// Returns the pinned view of `label`.
        pub fn label(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.label)
        }
        /// Returns `label` by value, consuming `self`.
        pub fn into_label(self,) -> ::packvec::Utf8Bytes {
            self.label
        }
        /// Returns the pinned view of `note`.
        #[allow(clippy::unnecessary_unwrap)]
        pub fn note(&self,) -> ::core::option::Option< & ::core::primitive::str> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            if ::core::option::Option::is_some(&self.note) {
                ::core::option::Option::Some(
                    < ::packvec::Utf8Bytes> ::as_str(
                        ::core::option::Option::unwrap(::core::option::Option::as_ref(&self.note))
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `note` by value, consuming `self`.
        pub fn into_note(self,) -> ::core::option::Option< ::packvec::Utf8Bytes> {
            self.note
        }
        /// Sets `note` and returns `self`.
        #[must_use]
        pub fn with_note(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            self.note = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns a reference to `counts`.
        pub const fn counts(&self,) -> & ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32> {
            &self.counts
        }
        /// Returns `counts` by value, consuming `self`.
        pub fn into_counts(self,) -> ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i32> {
            self.counts
        }
        /// Returns `by_id` as an `Option` of a reference.
        pub const fn by_id(
            &self,
        ) -> ::core::option::Option< & ::std::collections::HashMap< ::core::primitive::u64, ::std::vec::Vec< ::core::primitive::i64> > > {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, ::std::vec::Vec< ::core::primitive::i64> > > >();
            ::core::option::Option::as_ref(&self.by_id)
        }
        /// Returns `by_id` by value, consuming `self`.
        pub fn into_by_id(
            self,
        ) -> ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, ::std::vec::Vec< ::core::primitive::i64> > > {
            self.by_id
        }
        /// Sets `by_id` and returns `self`.
        #[must_use]
        pub fn with_by_id(
            mut self,
            __vitrina_value: ::std::collections::HashMap< ::core::primitive::u64, ::std::vec::Vec< ::core::primitive::i64> >
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, ::std::vec::Vec< ::core::primitive::i64> > > >();
            self.by_id = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns a reference to `nested`.
        pub const fn nested(&self,) -> & ::std::collections::HashMap< ::packvec::Utf8Bytes, ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > {
            &self.nested
        }
        /// Returns `nested` by value, consuming `self`.
        pub fn into_nested(self,) -> ::std::collections::HashMap< ::packvec::Utf8Bytes, ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > {
            self.nested
        }
        /// Returns a reference to `wide_set`.
        pub const fn wide_set(&self,) -> & ::std::collections::HashSet< ::core::primitive::u64> {
            &self.wide_set
        }
        /// Returns `wide_set` by value, consuming `self`.
        pub fn into_wide_set(self,) -> ::std::collections::HashSet< ::core::primitive::u64> {
            self.wide_set
        }
        /// Returns a reference to `text_set`.
        pub const fn text_set(&self,) -> & ::std::collections::HashSet< ::packvec::Utf8Bytes> {
            &self.text_set
        }
        /// Returns `text_set` by value, consuming `self`.
        pub fn into_text_set(self,) -> ::std::collections::HashSet< ::packvec::Utf8Bytes> {
            self.text_set
        }
    }
    #[allow(clippy::mutable_key_type)]
    #[allow(clippy::too_many_arguments)]
    impl ::vitrina::Viewable for Record {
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
    #[allow(clippy::too_many_arguments)]
    impl ::vitrina::ViewableMut for Record {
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
    #[allow(clippy::too_many_arguments)]
    impl ::vitrina::ConstViewable for Record {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    #[allow(clippy::too_many_arguments)]
    impl ::vitrina::ConstViewableMut for Record {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    #[allow(clippy::too_many_arguments)]
    impl ::vitrina::ConstOptionViewable for Record {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    #[allow(clippy::too_many_arguments)]
    impl ::vitrina::ConstOptionViewableMut for Record {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    pub trait Scored: super::Typename {
        fn scores(&self) -> & ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> ;
    }
    /// What every object that implements `Scored` has and no trait object can carry.
    pub trait ScoredExt: super::app::Scored {
        /// The name of the object type in the schema.
        const TYPENAME: &'static ::core::primitive::str;
        /// The enum that holds any object that implements the interface.
        type Value;
        /// This object, as a value of that enum.
        fn into_value(self) -> Self::Value
        where
            Self: ::core::marker::Sized;
    }
    /// A value of any object type that implements `Scored`.
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::large_enum_variant)]
    #[serde(tag = "__typename")]
    pub enum ScoredValue { Scores(super::app::Scores), }
    #[allow(clippy::large_enum_variant)]
    impl ScoredValue {
        /// Returns whether `self` is `Scores`.
        pub const fn is_scores(&self,) -> ::core::primitive::bool { true }
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::Viewable for ScoredValue {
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
    impl ::vitrina::ViewableMut for ScoredValue {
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
    impl ::vitrina::ConstViewable for ScoredValue {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstViewableMut for ScoredValue {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewable for ScoredValue {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::large_enum_variant)]
    impl ::vitrina::ConstOptionViewableMut for ScoredValue {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    impl super::Typename for super::app::ScoredValue {
        fn typename(&self) -> &'static ::core::primitive::str {
            match self {
                super::app::ScoredValue::Scores(__value) => super::Typename::typename(__value),
            }
        }
    }
    impl super::app::Scored for super::app::ScoredValue {
        fn scores(&self) -> & ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> {
            match self {
                super::app::ScoredValue::Scores(__value) => super::app::Scored::scores(__value),
            }
        }
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Scores {
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Entries<::morandi_client::wire::Same,::morandi_client::wire::Same>>")]
        scores: ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> ,
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Text>")]
        wide: ::core::primitive::i128,
    }
    impl Scores {
        /// Creates a new `Scores`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(
            scores: ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> ,
            wide: ::core::primitive::i128
        ) -> Self {
            Self { scores, wide, }
        }
        /// Returns a reference to `scores`.
        pub const fn scores(&self,) -> & ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> {
            &self.scores
        }
        /// Returns `scores` by value, consuming `self`.
        pub fn into_scores(self,) -> ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> {
            self.scores
        }
        /// Returns a copy of `wide`.
        pub const fn wide(&self,) -> ::core::primitive::i128 {
            self.wide
        }
        /// Returns `wide` by value, consuming `self`.
        pub fn into_wide(self,) -> ::core::primitive::i128 { self.wide }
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
    impl super::Typename for super::app::Scores {
        fn typename(&self) -> &'static ::core::primitive::str {
            "Scores"
        }
    }
    impl super::app::Scored for super::app::Scores {
        fn scores(&self) -> & ::std::collections::HashMap< ::core::primitive::i32, ::core::primitive::i32> {
            &self.scores
        }
    }
    impl super::app::ScoredExt for super::app::Scores {
        const TYPENAME: &'static ::core::primitive::str = "Scores";
        type Value = super::app::ScoredValue;
        fn into_value(self) -> super::app::ScoredValue {
            super::app::ScoredValue::Scores(self)
        }
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Note {
        text: ::packvec::Utf8Bytes,
    }
    impl Note {
        /// Creates a new `Note`.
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
    impl ::vitrina::Viewable for Note {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for Note {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for Note {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for Note {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for Note {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for Note {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::large_enum_variant)]
    #[serde(tag = "__typename")]
    pub enum Hit { Scores(super::app::Scores), Note(super::app::Note), }
    #[allow(clippy::large_enum_variant)]
    impl Hit {
        /// Returns whether `self` is `Scores`.
        pub const fn is_scores(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Scores(..))
        }
        /// Returns whether `self` is `Note`.
        pub const fn is_note(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Note(..))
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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::mutable_key_type)]
    pub struct Opts {
        #[serde(default = "super::app::Opts::__default_first")]
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Text>")]
        first: ::core::primitive::i64,
        #[serde(default = "super::app::Opts::__default_max")]
        #[serde(with = "::morandi_client::wire::As::<::core::option::Option<::morandi_client::wire::Text>>")]
        max: ::core::option::Option< ::core::primitive::u64> ,
        #[serde(default = "super::app::Opts::__default_plain")]
        plain: ::core::primitive::i32,
        #[serde(default)]
        #[serde(with = "::morandi_client::wire::As::<::core::option::Option<::morandi_client::wire::Entries<::morandi_client::wire::Same,::morandi_client::wire::Text>>>")]
        by: ::core::option::Option< ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i64> > ,
        note: ::core::option::Option< ::packvec::Utf8Bytes> ,
    }
    #[allow(clippy::mutable_key_type)]
    impl Opts {
        /// Returns the default value of `first`.
        const fn __default_first() -> ::core::primitive::i64 {
            10i64
        }
        /// Returns the default value of `max`.
        const fn __default_max() -> ::core::option::Option< ::core::primitive::u64> {
            ::core::option::Option::Some(5u64)
        }
        /// Returns the default value of `plain`.
        const fn __default_plain() -> ::core::primitive::i32 {
            1i32
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self {
                first: Self::__default_first(),
                max: Self::__default_max(),
                plain: Self::__default_plain(),
                by: ::core::option::Option::None,
                note: ::core::option::Option::None,
            }
        }
        /// Creates a new `Opts`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns a copy of `first`.
        pub const fn first(&self,) -> ::core::primitive::i64 {
            self.first
        }
        /// Returns `first` by value, consuming `self`.
        pub fn into_first(self,) -> ::core::primitive::i64 {
            self.first
        }
        /// Sets `first` and returns `self`.
        #[must_use]
        pub const fn with_first(mut self, __vitrina_value: ::core::primitive::i64) -> Self {
            self.first = __vitrina_value;
            self
        }
        /// Returns a copy of `max`.
        pub const fn max(&self,) -> ::core::option::Option< ::core::primitive::u64> {
            self.max
        }
        /// Returns `max` by value, consuming `self`.
        pub fn into_max(self,) -> ::core::option::Option< ::core::primitive::u64> {
            self.max
        }
        /// Sets `max` and returns `self`.
        #[must_use]
        pub const fn with_max(mut self, __vitrina_value: ::core::primitive::u64) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::u64> >();
            self.max = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `max` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub const fn maybe_with_max(
            mut self,
            __vitrina_value: ::core::option::Option< ::core::primitive::u64>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::core::primitive::u64> >();
            self.max = __vitrina_value;
            self
        }
        /// Returns a copy of `plain`.
        pub const fn plain(&self,) -> ::core::primitive::i32 {
            self.plain
        }
        /// Returns `plain` by value, consuming `self`.
        pub fn into_plain(self,) -> ::core::primitive::i32 {
            self.plain
        }
        /// Sets `plain` and returns `self`.
        #[must_use]
        pub const fn with_plain(mut self, __vitrina_value: ::core::primitive::i32) -> Self {
            self.plain = __vitrina_value;
            self
        }
        /// Returns `by` as an `Option` of a reference.
        pub const fn by(
            &self,
        ) -> ::core::option::Option< & ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i64> > {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i64> > >();
            ::core::option::Option::as_ref(&self.by)
        }
        /// Returns `by` by value, consuming `self`.
        pub fn into_by(
            self,
        ) -> ::core::option::Option< ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i64> > {
            self.by
        }
        /// Sets `by` and returns `self`.
        #[must_use]
        pub fn with_by(
            mut self,
            __vitrina_value: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i64>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::i64> > >();
            self.by = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Returns the pinned view of `note`.
        #[allow(clippy::unnecessary_unwrap)]
        pub fn note(&self,) -> ::core::option::Option< & ::core::primitive::str> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            if ::core::option::Option::is_some(&self.note) {
                ::core::option::Option::Some(
                    < ::packvec::Utf8Bytes> ::as_str(
                        ::core::option::Option::unwrap(::core::option::Option::as_ref(&self.note))
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `note` by value, consuming `self`.
        pub fn into_note(self,) -> ::core::option::Option< ::packvec::Utf8Bytes> {
            self.note
        }
        /// Sets `note` and returns `self`.
        #[must_use]
        pub fn with_note(mut self, __vitrina_value: ::packvec::Utf8Bytes) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::packvec::Utf8Bytes> >();
            self.note = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    #[allow(clippy::mutable_key_type)]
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
    #[allow(clippy::mutable_key_type)]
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
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewable for Opts {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewableMut for Opts {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewable for Opts {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewableMut for Opts {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[serde(bound(serialize = "T: ::serde::Serialize", deserialize = "T: ::serde::Deserialize<'de>"))]
    pub struct Bounded<T = ::core::option::Option< ::core::primitive::i32> > {
        #[serde(with = "::morandi_client::wire::As::<::core::option::Option<::morandi_client::wire::Entries<::morandi_client::wire::Text,::morandi_client::wire::Same>>>")]
        l: ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, T> > ,
        #[serde(deserialize_with = "::serde::Deserialize::deserialize")]
        plain: ::core::option::Option< ::std::vec::Vec<T> > ,
        #[serde(skip)]
        __phantom: ::core::marker::PhantomData<fn() ->(T,)> ,
    }
    impl<T> Bounded<T> {
        /// Returns the default value of `l`.
        fn __default_l() -> ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, T> > {
            ::core::option::Option::None
        }
        /// Returns the default value of `plain`.
        fn __default_plain() -> ::core::option::Option< ::std::vec::Vec<T> > {
            ::core::option::Option::None
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        fn __vitrina_ctor_0() -> Self {
            Self {
                l: Self::__default_l(),
                plain: Self::__default_plain(),
                __phantom: ::core::marker::PhantomData,
            }
        }
        /// Creates a new `Bounded`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `l` is not `const`.
        #[allow(clippy::new_without_default)]
        pub fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns `l` as an `Option` of a reference.
        pub const fn l(
            &self,
        ) -> ::core::option::Option< & ::std::collections::HashMap< ::core::primitive::u64, T> > {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, T> > >();
            ::core::option::Option::as_ref(&self.l)
        }
        /// Returns `l` by value, consuming `self`.
        pub fn into_l(
            self,
        ) -> ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, T> >
        where
            Self: ::core::marker::Sized {
            self.l
        }
        /// Sets `l` and returns `self`.
        #[must_use]
        pub fn with_l(
            mut self,
            __vitrina_value: ::std::collections::HashMap< ::core::primitive::u64, T>
        ) -> Self where Self: ::core::marker::Sized {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, T> > >();
            self.l = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `l` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub fn maybe_with_l(
            mut self,
            __vitrina_value: ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, T> >
        ) -> Self where Self: ::core::marker::Sized {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::core::primitive::u64, T> > >();
            self.l = __vitrina_value;
            self
        }
        /// Returns the pinned view of `plain`.
        #[allow(clippy::unnecessary_unwrap)]
        pub const fn plain(&self,) -> ::core::option::Option< &[T]> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec<T> > >();
            if ::core::option::Option::is_some(&self.plain) {
                ::core::option::Option::Some(
                    ::std::vec::Vec::as_slice(
                        ::core::option::Option::unwrap(::core::option::Option::as_ref(&self.plain))
                    )
                )
            } else { ::core::option::Option::None }
        }
        /// Returns `plain` by value, consuming `self`.
        pub fn into_plain(
            self,
        ) -> ::core::option::Option< ::std::vec::Vec<T> > where Self: ::core::marker::Sized {
            self.plain
        }
        /// Sets `plain` and returns `self`.
        #[must_use]
        pub fn with_plain(
            mut self,
            __vitrina_value: ::std::vec::Vec<T>
        ) -> Self where Self: ::core::marker::Sized {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec<T> > >();
            self.plain = ::core::option::Option::Some(__vitrina_value);
            self
        }
        /// Sets `plain` to `value` (or `None` to clear it) and returns `self`.
        #[must_use]
        pub fn maybe_with_plain(
            mut self,
            __vitrina_value: ::core::option::Option< ::std::vec::Vec<T> >
        ) -> Self where Self: ::core::marker::Sized {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::vec::Vec<T> > >();
            self.plain = __vitrina_value;
            self
        }
    }
    impl<T> ::vitrina::Viewable for Bounded<T> {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl<T> ::vitrina::ViewableMut for Bounded<T> {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl<T> ::vitrina::ConstViewable for Bounded<T> {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl<T> ::vitrina::ConstViewableMut for Bounded<T> {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewable for Bounded<T> {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl<T> ::vitrina::ConstOptionViewableMut for Bounded<T> {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Patch {
        #[serde(default, skip_serializing_if = "::vitrina::Presence::is_absent")]
        #[serde(with = "::morandi_client::wire::As::<::vitrina::Presence<::morandi_client::wire::Text>>")]
        limit: ::vitrina::Presence< ::core::primitive::u64> ,
        #[serde(default, skip_serializing_if = "::vitrina::Presence::is_absent")]
        bio: ::vitrina::Presence< ::packvec::Utf8Bytes> ,
    }
    impl Patch {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { limit: ::vitrina::Presence::Absent, bio: ::vitrina::Presence::Absent, }
        }
        /// Creates a new `Patch`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns a copy of `limit`.
        pub const fn limit(&self,) -> ::vitrina::Presence< ::core::primitive::u64> {
            self.limit
        }
        /// Returns `limit` by value, consuming `self`.
        pub fn into_limit(self,) -> ::vitrina::Presence< ::core::primitive::u64> {
            self.limit
        }
        /// Sets `limit` and returns `self`.
        #[must_use]
        pub const fn with_limit(mut self, __vitrina_value: ::core::primitive::u64) -> Self {
            self.limit = ::vitrina::Presence::Value(__vitrina_value);
            self
        }
        /// Sets `limit` to `value`: absent, null or a value, and returns `self`.
        #[must_use]
        pub const fn maybe_with_limit(
            mut self,
            __vitrina_value: ::vitrina::Presence< ::core::primitive::u64>
        ) -> Self {
            self.limit = __vitrina_value;
            self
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
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Text>")]
        Id(::core::primitive::u64),
        #[serde(rename = "name")]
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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct ByName {
        name: ::packvec::Utf8Bytes,
    }
    impl ByName {
        /// Creates a new `ByName`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(name: ::packvec::Utf8Bytes) -> Self {
            Self { name, }
        }
        /// Returns the pinned view of `name`.
        pub fn name(&self,) -> & ::core::primitive::str {
            < ::packvec::Utf8Bytes> ::as_str(&self.name)
        }
        /// Returns `name` by value, consuming `self`.
        pub fn into_name(self,) -> ::packvec::Utf8Bytes { self.name }
    }
    impl ::vitrina::Viewable for ByName {
        type View<'a> = &'a Self where Self: 'a;
        type Ref<'a> = &'a Self where Self: 'a;
        fn view(&self) -> <Self as ::vitrina::Viewable> ::View<'_> {
            self
        }
        fn view_ref(&self) -> <Self as ::vitrina::Viewable> ::Ref<'_> {
            self
        }
    }
    impl ::vitrina::ViewableMut for ByName {
        type ViewMut<'a> = &'a mut Self where Self: 'a;
        type RefMut<'a> = &'a mut Self where Self: 'a;
        fn view_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::ViewMut<'_> {
            self
        }
        fn view_ref_mut(&mut self) -> <Self as ::vitrina::ViewableMut> ::RefMut<'_> {
            self
        }
    }
    impl ::vitrina::ConstViewable for ByName {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    impl ::vitrina::ConstViewableMut for ByName {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    impl ::vitrina::ConstOptionViewable for ByName {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    impl ::vitrina::ConstOptionViewableMut for ByName {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::large_enum_variant)]
    pub enum Filter {
        #[serde(rename = "u64")]
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Text>")]
        U64(::core::primitive::u64),
        #[serde(rename = "byName")]
        ByName(super::app::ByName),
    }
    #[allow(clippy::large_enum_variant)]
    impl Filter {
        /// Returns whether `self` is `U64`.
        pub const fn is_u64(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::U64(..))
        }
        /// Returns whether `self` is `ByName`.
        pub const fn is_by_name(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::ByName(..))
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
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    pub struct Query {
        find: ::core::option::Option<super::app::Record> ,
    }
    impl Query {
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        #[allow(clippy::new_without_default)]
        const fn __vitrina_ctor_0() -> Self {
            Self { find: ::core::option::Option::None, }
        }
        /// Creates a new `Query`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        #[allow(clippy::new_without_default)]
        pub const fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns `find` as an `Option` of a reference.
        pub const fn find(&self,) -> ::core::option::Option< &super::app::Record> {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Record> >();
            ::core::option::Option::as_ref(&self.find)
        }
        /// Returns `find` by value, consuming `self`.
        pub fn into_find(self,) -> ::core::option::Option<super::app::Record> {
            self.find
        }
        /// Sets `find` and returns `self`.
        #[must_use]
        pub fn with_find(mut self, __vitrina_value: super::app::Record) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option<super::app::Record> >();
            self.find = ::core::option::Option::Some(__vitrina_value);
            self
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
    /// The arguments of `Query.find`.
    #[derive(Debug, Clone, ::serde::Serialize, ::serde::Deserialize)]
    #[allow(clippy::mutable_key_type)]
    pub struct QueryFindArgs {
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Text>")]
        id: ::core::primitive::u64,
        #[serde(default = "super::app::QueryFindArgs::__default_first")]
        #[serde(with = "::morandi_client::wire::As::<::morandi_client::wire::Text>")]
        first: ::core::primitive::i64,
        #[serde(default)]
        #[serde(with = "::morandi_client::wire::As::<::core::option::Option<::morandi_client::wire::Entries<::morandi_client::wire::Same,::morandi_client::wire::Text>>>")]
        by: ::core::option::Option< ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > ,
    }
    #[allow(clippy::mutable_key_type)]
    impl QueryFindArgs {
        /// Returns the default value of `first`.
        const fn __default_first() -> ::core::primitive::i64 {
            10i64
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        const fn __vitrina_ctor_0(__vitrina_id: ::core::primitive::u64) -> Self {
            Self {
                id: __vitrina_id,
                first: Self::__default_first(),
                by: ::core::option::Option::None,
            }
        }
        /// Creates a new `QueryFindArgs`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        pub const fn new(id: ::core::primitive::u64) -> Self {
            Self::__vitrina_ctor_0(id)
        }
        /// Returns a copy of `id`.
        pub const fn id(&self,) -> ::core::primitive::u64 {
            self.id
        }
        /// Returns `id` by value, consuming `self`.
        pub fn into_id(self,) -> ::core::primitive::u64 {
            self.id
        }
        /// Returns a copy of `first`.
        pub const fn first(&self,) -> ::core::primitive::i64 {
            self.first
        }
        /// Returns `first` by value, consuming `self`.
        pub fn into_first(self,) -> ::core::primitive::i64 {
            self.first
        }
        /// Sets `first` and returns `self`.
        #[must_use]
        pub const fn with_first(mut self, __vitrina_value: ::core::primitive::i64) -> Self {
            self.first = __vitrina_value;
            self
        }
        /// Returns `by` as an `Option` of a reference.
        pub const fn by(
            &self,
        ) -> ::core::option::Option< & ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > >();
            ::core::option::Option::as_ref(&self.by)
        }
        /// Returns `by` by value, consuming `self`.
        pub fn into_by(
            self,
        ) -> ::core::option::Option< ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > {
            self.by
        }
        /// Sets `by` and returns `self`.
        #[must_use]
        pub fn with_by(
            mut self,
            __vitrina_value: ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64>
        ) -> Self {
            ::vitrina::__private::__assert_optional:: < ::core::option::Option< ::std::collections::HashMap< ::packvec::Utf8Bytes, ::core::primitive::u64> > >();
            self.by = ::core::option::Option::Some(__vitrina_value);
            self
        }
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::Viewable for QueryFindArgs {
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
    impl ::vitrina::ViewableMut for QueryFindArgs {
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
    impl ::vitrina::ConstViewable for QueryFindArgs {
        type Viewer = ::vitrina::RefViewer<Self> ;
        const VIEWER: ::vitrina::RefViewer<Self> = ::vitrina::RefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstViewableMut for QueryFindArgs {
        type ViewerMut = ::vitrina::RefMutViewer<Self> ;
        const VIEWER_MUT: ::vitrina::RefMutViewer<Self> = ::vitrina::RefMutViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewable for QueryFindArgs {
        type OptionViewer = ::vitrina::OptionRefViewer<Self> ;
        const OPTION_VIEWER: ::vitrina::OptionRefViewer<Self> = ::vitrina::OptionRefViewer::new();
    }
    #[allow(clippy::mutable_key_type)]
    impl ::vitrina::ConstOptionViewableMut for QueryFindArgs {
        type OptionViewerMut = ::vitrina::OptionRefMutViewer<Self> ;
        const OPTION_VIEWER_MUT: ::vitrina::OptionRefMutViewer<Self> = ::vitrina::OptionRefMutViewer::new();
    }
}
