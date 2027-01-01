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
        Green,
    }
    /// The error returned when parsing `Color` from a string fails.
    pub struct ParseColorError<'a>(::vitrina::__private::Cow<'a, ::core::primitive::str>);
    impl<'a> ParseColorError<'a> {
        #[inline(always)]
        const fn __vitrina_new(
            __vitrina_input: ::vitrina::__private::Cow<'a, ::core::primitive::str> ,
        ) -> Self {
            Self(__vitrina_input)
        }
        /// Returns the input that was rejected.
        pub const fn input(&self) -> & ::core::primitive::str {
            ::vitrina::__private::cow_as_str(&self.0)
        }
        /// Converts this error into an owned `'static` error.
        pub fn into_owned(self) -> ParseColorError<'static> {
            ParseColorError(::vitrina::__private::into_owned_str(self.0))
        }
    }
    impl ::core::fmt::Debug for ParseColorError<'_> {
        fn fmt(&self, __vitrina_f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
            ::core::fmt::DebugTuple::finish(
                ::core::fmt::DebugTuple::field(
                    &mut ::core::fmt::Formatter::debug_tuple(__vitrina_f, "ParseColorError"),
                    & ::vitrina::__private::cow_as_str(&self.0),
                )
            )
        }
    }
    #[automatically_derived]
    impl ::core::clone::Clone for ParseColorError<'_> {
        fn clone(&self) -> Self { Self(::core::clone::Clone::clone(&self.0)) }
    }
    impl ::core::cmp::PartialEq for ParseColorError<'_> {
        fn eq(&self, __vitrina_other: &Self) -> ::core::primitive::bool {
            ::core::cmp::PartialEq::eq(
                ::vitrina::__private::cow_as_str(&self.0),
                ::vitrina::__private::cow_as_str(&__vitrina_other.0),
            )
        }
    }
    impl ::core::cmp::Eq for ParseColorError<'_> {}
    impl ::core::fmt::Display for ParseColorError<'_> {
        fn fmt(&self, __vitrina_f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
            ::vitrina::__private::fmt_parse_error(
                __vitrina_f,
                "Color",
                ::vitrina::__private::cow_as_str(&self.0),
                &["RED", "GREEN",],
            )
        }
    }
    impl ::core::error::Error for ParseColorError<'_> {}
    impl Color {
        /// Returns whether `self` is `Red`.
        pub const fn is_red(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Red)
        }
        /// Returns whether `self` is `Green`.
        pub const fn is_green(&self,) -> ::core::primitive::bool {
            ::core::matches!(self, Self::Green)
        }
        #[inline(always)]
        const fn __vitrina_as_str(&self) -> &'static ::core::primitive::str {
            match *self {
                Self::Red => "RED",
                Self::Green => "GREEN",
            }
        }
        /// Returns the string form of this variant.
        pub const fn as_str(&self,) -> &'static ::core::primitive::str {
            Self::__vitrina_as_str(self)
        }
        /// Parses a variant from its string form.
        #[allow(clippy::needless_lifetimes)]
        pub const fn try_from_str<'__vitrina>(
            __vitrina_s: &'__vitrina ::core::primitive::str
        ) -> ::core::result::Result<Self, ParseColorError<'__vitrina>> {
            match < ::core::primitive::str> ::as_bytes(__vitrina_s) {
                b"RED" => ::core::result::Result::Ok(Self::Red),
                b"GREEN" => ::core::result::Result::Ok(Self::Green),
                _ => ::core::result::Result::Err(
                    <ParseColorError<'__vitrina>> ::__vitrina_new(
                        ::vitrina::__private::Cow:: <'__vitrina, ::core::primitive::str> ::from_ref(
                            __vitrina_s
                        ),
                    )
                ),
            }
        }
    }
    impl ::core::fmt::Display for Color {
        fn fmt(&self, __vitrina_f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
            ::core::fmt::Formatter::write_str(__vitrina_f, Self::__vitrina_as_str(self))
        }
    }
    impl ::core::str::FromStr for Color {
        type Err = ParseColorError<'static> ;
        fn from_str(__vitrina_s: & ::core::primitive::str,) -> ::core::result::Result<Self, <Self as ::core::str::FromStr> ::Err> {
            ::core::result::Result::map_err(
                Self::try_from_str(__vitrina_s),
                ParseColorError::into_owned
            )
        }
    }
    impl<'__vitrina> ::core::convert::TryFrom< &'__vitrina ::core::primitive::str>
    for Color {
        type Error = ParseColorError<'__vitrina> ;
        fn try_from(
            __vitrina_s: &'__vitrina ::core::primitive::str,
        ) -> ::core::result::Result<
            Self,
            <Self as ::core::convert::TryFrom< &'__vitrina ::core::primitive::str>> ::Error,
        > {
            Self::try_from_str(__vitrina_s)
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
    pub struct Opts {
        limit: ::core::primitive::i32,
        color: super::app::Color,
        tags: ::std::vec::Vec< ::packvec::Utf8Bytes> ,
        s: ::packvec::Utf8Bytes,
    }
    impl Opts {
        /// The default value of `limit`.
        pub const DEFAULT_LIMIT: ::core::primitive::i32 = 10i32;
        /// Returns the default value of `limit`.
        pub const fn default_limit() -> ::core::primitive::i32 {
            Self::DEFAULT_LIMIT
        }
        /// The default value of `color`.
        pub const DEFAULT_COLOR: super::app::Color = super::app::Color::Red;
        /// Returns the default value of `color`.
        pub const fn default_color() -> super::app::Color {
            Self::DEFAULT_COLOR
        }
        /// Returns the default value of `tags`.
        pub fn default_tags() -> ::std::vec::Vec< ::packvec::Utf8Bytes> {
            ::std::vec![< ::packvec::Utf8Bytes> ::from_static("a")]
        }
        /// The default value of `s`.
        #[allow(clippy::declare_interior_mutable_const)]
        pub const DEFAULT_S: ::packvec::Utf8Bytes = < ::packvec::Utf8Bytes> ::from_static("hi");
        /// Returns the default value of `s`.
        pub const fn default_s() -> ::packvec::Utf8Bytes {
            Self::DEFAULT_S
        }
        /// Creates a new `Opts`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `tags` is not `const`.
        pub fn new() -> Self {
            Self {
                limit: Self::default_limit(),
                color: Self::default_color(),
                tags: Self::default_tags(),
                s: Self::default_s(),
            }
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
        /// Returns a copy of `color`.
        pub const fn color(&self,) -> super::app::Color {
            self.color
        }
        /// Returns `color` by value, consuming `self`.
        pub fn into_color(self,) -> super::app::Color {
            self.color
        }
        /// Sets `color` and returns `self`.
        #[must_use]
        pub const fn with_color(mut self, __vitrina_value: super::app::Color) -> Self {
            self.color = __vitrina_value;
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
        /// Sets `tags` and returns `self`.
        #[must_use]
        pub fn with_tags(
            mut self,
            __vitrina_value: ::std::vec::Vec< ::packvec::Utf8Bytes>
        ) -> Self {
            self.tags = __vitrina_value;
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
    }
    #[automatically_derived]
    impl ::core::default::Default for Opts {
        fn default() -> Self { Self::new() }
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
    #[derive(Debug, Clone)]
    pub struct Query {
        opts: super::app::Opts,
        after: ::core::option::Option< ::packvec::Utf8Bytes> ,
    }
    impl Query {
        /// Returns the default value of `opts`.
        pub fn default_opts() -> super::app::Opts {
            super::app::Opts::new()
        }
        #[inline(always)]
        #[allow(clippy::too_many_arguments)]
        fn __vitrina_ctor_0() -> Self {
            Self { opts: Self::default_opts(), after: ::core::option::Option::None, }
        }
        /// Creates a new `Query`.
        ///
        /// Parameters follow the field order of the schema; reordering fields of the same Rust type changes the argument order without a compile error.
        ///
        /// Not `const`, because the default of `opts` is not `const`.
        pub fn new() -> Self {
            Self::__vitrina_ctor_0()
        }
        /// Returns a reference to `opts`.
        pub const fn opts(&self,) -> &super::app::Opts {
            &self.opts
        }
        /// Returns `opts` by value, consuming `self`.
        pub fn into_opts(self,) -> super::app::Opts {
            self.opts
        }
        /// Sets `opts` and returns `self`.
        #[must_use]
        pub fn with_opts(mut self, __vitrina_value: super::app::Opts) -> Self {
            self.opts = __vitrina_value;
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
    #[automatically_derived]
    impl ::core::default::Default for Query {
        fn default() -> Self { Self::new() }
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
