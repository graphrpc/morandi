#![doc = include_str!("../README.md")]
#![doc(
  html_logo_url = "https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo.webp",
  html_favicon_url = "https://raw.githubusercontent.com/graphrpc/morandi/main/art/logo_72x72.png"
)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![cfg_attr(
  not(test),
  deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::indexing_slicing,
    clippy::integer_division,
    clippy::arithmetic_side_effects,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::string_slice
  )
)]

mod adapter;
mod admission;
mod clock;
mod conn;
mod download;
mod fields;
mod handler;
mod memory;
mod options;
mod pieces;
#[cfg(feature = "resolver")]
#[cfg_attr(docsrs, doc(cfg(feature = "resolver")))]
pub mod resolver;
mod revoke;
mod running;
mod server;
mod shutdown;
mod spool;
mod stop;
mod task;
#[cfg(all(test, feature = "tokio"))]
mod tests;
#[cfg(any(feature = "tls-aws-lc-rs", feature = "tls-ring"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "tls-aws-lc-rs", feature = "tls-ring"))))]
pub mod tls;
mod uploads;
mod wire;

pub use agnostic_net;
pub use bytes_1::Bytes;
pub use download::{Download, DownloadRequest, DownloadSource, PullSource};
pub use futures_util::{future::BoxFuture, stream::BoxStream};
pub use graphql_http_proto::{
  self, App, AuthInput, Authorized, Body, Challenge, Denial, DownloadError, DownloadMethod, Event,
  Expiry, Representation, RequestContext, ResponseHeaderError, ResponseHeaders, Ticket,
  UploadContentType, UploadError,
};
pub use handler::{
  Answer, AsyncHandler, AuthRequest, ConnectionId, ServerApp, ServerEvent, SourceAnswer,
  SourceStream,
};
pub use memory::MemoryUse;
pub use morandi_proto::{
  self, FieldRequest, Owned, SourceField,
  session::{FieldCx, FieldError, SourceCx},
};
pub use options::{Options, OptionsError, Resolved};
pub use revoke::Revoker;
pub use server::Server;
pub use shutdown::{Shutdown, ShutdownTrigger, shutdown};
pub use uploads::{UploadHandle, UploadMetadata, UploadReader, Uploads};
