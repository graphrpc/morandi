//! What a server is configured with: [`Options`], and [`Resolved`], which is that once checked.

use core::{
  fmt,
  num::{NonZeroU32, NonZeroU64},
  time::Duration,
};
use std::{env, path::PathBuf, sync::Arc};

use crate::spool::SpoolOptions;

const fn nz(value: u32) -> NonZeroU32 {
  NonZeroU32::MIN.saturating_add(value.saturating_sub(1))
}

/// `value`, or 1 where that is 0.
const fn nz64(value: u64) -> NonZeroU64 {
  NonZeroU64::MIN.saturating_add(value.saturating_sub(1))
}

const DEFAULT_MAX_CONNECTIONS: NonZeroU32 = nz(10_000);
const DEFAULT_MAX_CONNECTIONS_PER_ADDRESS: NonZeroU32 = nz(256);
const DEFAULT_MAX_REFUSING: NonZeroU32 = nz(64);
const DEFAULT_REFUSING_TIMEOUT: Duration = Duration::from_secs(2);
const DEFAULT_SPLICE_COPY_BUFFER: NonZeroU32 = nz(65_536);
const DEFAULT_SPOOL_TOTAL: NonZeroU64 = nz64(17_179_869_184);
const DEFAULT_SPOOL_SHARE: NonZeroU64 = nz64(4_294_967_296);
const DEFAULT_MAX_BLOCKING_CALLS: NonZeroU32 = nz(16);
const DEFAULT_MAX_BLOCKING_SOURCES: NonZeroU32 = nz(32);
const DEFAULT_MEMORY_MAX: NonZeroU64 = nz64(536_870_912);

/// The options of a server.
///
/// [`resolve`](Self::resolve) checks them together.
#[derive(Clone, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default, deny_unknown_fields))]
pub struct Options {
  machine: graphql_http_proto::Options,
  max_connections: NonZeroU32,
  max_connections_per_address: NonZeroU32,
  max_refusing: NonZeroU32,
  refusing_timeout: Duration,
  spool_total: NonZeroU64,
  spool_share: NonZeroU64,
  spool_dir: PathBuf,
  splice_copy_buffer: NonZeroU32,
  memory_max: NonZeroU64,
  max_blocking_calls: NonZeroU32,
  max_blocking_sources: NonZeroU32,
}

impl Default for Options {
  fn default() -> Self {
    Self::new()
  }
}

impl Options {
  /// Creates the default options.
  pub fn new() -> Self {
    Self {
      machine: graphql_http_proto::Options::new(),
      max_connections: DEFAULT_MAX_CONNECTIONS,
      max_connections_per_address: DEFAULT_MAX_CONNECTIONS_PER_ADDRESS,
      max_refusing: DEFAULT_MAX_REFUSING,
      refusing_timeout: DEFAULT_REFUSING_TIMEOUT,
      spool_total: DEFAULT_SPOOL_TOTAL,
      spool_share: DEFAULT_SPOOL_SHARE,
      spool_dir: env::temp_dir(),
      splice_copy_buffer: DEFAULT_SPLICE_COPY_BUFFER,
      memory_max: DEFAULT_MEMORY_MAX,
      max_blocking_calls: DEFAULT_MAX_BLOCKING_CALLS,
      max_blocking_sources: DEFAULT_MAX_BLOCKING_SOURCES,
    }
  }

  /// Sets what each connection's machine is configured with.
  #[must_use]
  pub fn with_machine(mut self, machine: graphql_http_proto::Options) -> Self {
    self.machine = machine;
    self
  }

  /// Sets how many connections are served at once (default 10,000). One holds its place until its
  /// last mutation has ended, the last file that it stored is deleted and the last resolver that
  /// blocks for it has returned, and each can be after its client has gone.
  #[must_use]
  pub const fn with_max_connections(mut self, max: NonZeroU32) -> Self {
    self.max_connections = max;
    self
  }

  /// Sets how many connections of one address are served at once (default 256).
  ///
  /// An IPv4 client counts as one address, whether it comes to an IPv4 listener or to one for both
  /// families. An IPv6 client is counted by its first 64 bits, since whoever has one such network
  /// has all of its addresses. So the link-local clients of one listener count as one, too.
  #[must_use]
  pub const fn with_max_connections_per_address(mut self, max: NonZeroU32) -> Self {
    self.max_connections_per_address = max;
    self
  }

  /// Sets how many connections over a limit are answered 503 at once (default 64). Any more are
  /// closed without an answer.
  #[must_use]
  pub const fn with_max_refusing(mut self, max: NonZeroU32) -> Self {
    self.max_refusing = max;
    self
  }

  /// Sets how long a client that is refused may take over each step: to send its request, to read
  /// the 503 and to close (default 2 s). Zero is refused by [`resolve`](Self::resolve).
  #[must_use]
  pub const fn with_refusing_timeout(mut self, timeout: Duration) -> Self {
    self.refusing_timeout = timeout;
    self
  }

  /// Sets how many octets of uploads may be on disk at once, of every client (default 16 GiB).
  #[must_use]
  pub const fn with_spool_total(mut self, octets: NonZeroU64) -> Self {
    self.spool_total = octets;
    self
  }

  /// Sets how many of them may be of principals with one
  /// [`share_key`](graphql_http_proto::Principal::share_key) (default 4 GiB). It may not be above
  /// the total, nor below what one request may bring, the machine's `upload_total_max`.
  #[must_use]
  pub const fn with_spool_share(mut self, octets: NonZeroU64) -> Self {
    self.spool_share = octets;
    self
  }

  /// Sets where a server makes its own directory for uploads (default the system's temporary
  /// directory). Whoever else may write there may not be able to rename what is not theirs, as in
  /// `/tmp`.
  #[must_use]
  pub fn with_spool_dir(mut self, directory: PathBuf) -> Self {
    self.spool_dir = directory;
    self
  }

  /// Sets how many octets of a file that is served are read at once, and so are in memory for it
  /// (default 65,536).
  #[must_use]
  pub const fn with_splice_copy_buffer(mut self, octets: NonZeroU32) -> Self {
    self.splice_copy_buffer = octets;
    self
  }

  /// Sets how many octets all connections together may keep before nothing new begins (default
  /// 512 MiB).
  ///
  /// They are the requests and messages that have not come whole, and the results that wait to be
  /// written. A connection that waits has none. At the limit such a request is told 503, and a
  /// WebSocket with a part of a message is not read until there is room. What has begun by then goes
  /// on, and can pass the limit by what the machine's options allow each connection. Uploads on their
  /// way to the disk or to a reader are not counted, and neither is what the application holds.
  #[must_use]
  pub const fn with_memory_max(mut self, octets: NonZeroU64) -> Self {
    self.memory_max = octets;
    self
  }

  /// Sets how many calls of a program's resolvers that block run at once for one connection (default
  /// 16). The rest wait in line, and are taken in their order.
  ///
  /// Nobody can end such a call, and each has a thread of the runtime's, which are shared by all
  /// connections and by the files that are read and written: tokio has 512 of them unless its builder
  /// says otherwise. So this is what one client can take from the others. A request that asks for many
  /// such fields takes the longer, the lower it is. An [`AsyncHandler`](crate::AsyncHandler) has no such
  /// calls.
  #[must_use]
  pub const fn with_max_blocking_calls(mut self, max: NonZeroU32) -> Self {
    self.max_blocking_calls = max;
    self
  }

  /// Sets how many sources of a program's subscriptions that block may have a thread at once for one
  /// connection (default 32), beside [`with_max_blocking_calls`](Self::with_max_blocking_calls).
  ///
  /// One that waits for its next event has a thread for as long as that takes. A subscription over the
  /// number gets no event until another one has let go of its thread.
  #[must_use]
  pub const fn with_max_blocking_sources(mut self, max: NonZeroU32) -> Self {
    self.max_blocking_sources = max;
    self
  }

  /// Checks the options together.
  ///
  /// # Errors
  ///
  /// [`OptionsError`], for the first thing that cannot be served.
  pub fn resolve(self) -> Result<Resolved, OptionsError> {
    let Self {
      machine,
      max_connections,
      max_connections_per_address,
      max_refusing,
      refusing_timeout,
      spool_total,
      spool_share,
      spool_dir,
      splice_copy_buffer,
      memory_max,
      max_blocking_calls,
      max_blocking_sources,
    } = self;
    if refusing_timeout.is_zero() {
      return Err(OptionsError::NoRefusingTimeout);
    }
    if memory_max.get() < u64::from(machine.input_buffer_max().get()) {
      return Err(OptionsError::MemoryBelowBuffer);
    }
    if spool_share > spool_total {
      return Err(OptionsError::ShareAboveTotal);
    }
    if spool_share.get() < machine.upload_total_max() {
      return Err(OptionsError::ShareBelowRequest);
    }
    // A connection that is refused runs the whole table of timers. It waits for its first octet on
    // the idle timer and lingers behind its 503, and only the window of the minimum rate ends a
    // client that reads one octet every second.
    let refusing = machine
      .clone()
      .with_header_timeout(refusing_timeout)
      .with_idle_timeout(refusing_timeout)
      .with_linger_timeout(refusing_timeout)
      .with_write_stall_timeout(refusing_timeout)
      .with_rate_window(refusing_timeout);
    Ok(Resolved {
      machine: Arc::new(machine),
      refusing: Arc::new(refusing),
      max_connections,
      max_connections_per_address,
      max_refusing,
      spool: SpoolOptions {
        total: spool_total.get(),
        share: spool_share.get(),
        parent: spool_dir,
      },
      splice_copy_buffer,
      memory_max,
      max_blocking_calls,
      max_blocking_sources,
    })
  }
}

/// Options that have been checked together.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Resolved {
  /// What a connection that is served runs under.
  pub(crate) machine: Arc<graphql_http_proto::Options>,
  /// What a connection over a limit runs under, which is answered 503.
  pub(crate) refusing: Arc<graphql_http_proto::Options>,
  pub(crate) max_connections: NonZeroU32,
  pub(crate) max_connections_per_address: NonZeroU32,
  pub(crate) max_refusing: NonZeroU32,
  pub(crate) spool: SpoolOptions,
  pub(crate) splice_copy_buffer: NonZeroU32,
  pub(crate) memory_max: NonZeroU64,
  #[cfg_attr(
    not(feature = "resolver"),
    allow(dead_code, reason = "only a program blocks")
  )]
  pub(crate) max_blocking_calls: NonZeroU32,
  #[cfg_attr(
    not(feature = "resolver"),
    allow(dead_code, reason = "only a program blocks")
  )]
  pub(crate) max_blocking_sources: NonZeroU32,
}

/// Why [`Options`] were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OptionsError {
  /// `refusing_timeout` is zero, which the machine reads as no limit: a refused client would hold
  /// its place for ever.
  NoRefusingTimeout,
  /// `memory_max` is below the machine's `input_buffer_max`: one connection could take more than there is
  /// before its request is read.
  MemoryBelowBuffer,
  /// `spool_share` is above `spool_total`, so one principal could take all of it.
  ShareAboveTotal,
  /// `spool_share` is below the machine's `upload_total_max`: a request that is allowed could never
  /// be stored.
  ShareBelowRequest,
}

impl fmt::Display for OptionsError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::NoRefusingTimeout => "`refusing_timeout` is zero, and a refused client needs a limit",
      Self::MemoryBelowBuffer => "`memory_max` is below the `input_buffer_max` of a connection",
      Self::ShareAboveTotal => "`spool_share` is above `spool_total`",
      Self::ShareBelowRequest => "`spool_share` is below the `upload_total_max` of one request",
    })
  }
}

impl core::error::Error for OptionsError {}

#[cfg(test)]
mod tests;
