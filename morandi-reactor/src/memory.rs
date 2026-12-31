//! The memory of a server: a buffer for each thread to read into, and one limit for what the
//! connections keep.
//!
//! # What is counted, and what is refused
//!
//! | | Counted | Refused at the limit |
//! |---|---|---|
//! | the buffer that a pass of the loop reads into | no, there is one for each thread | no |
//! | what is left of a request or a message at the end of a pass, where nothing was before | yes | **yes** |
//! | more of one that has begun | yes | no |
//! | results that wait to be written, the buffer that a file goes out by | yes | no |
//!
//! So what has begun is finished, and gives back what it has. A request that is refused is told 503,
//! and holds nothing. A WebSocket that is refused waits, and so does a connection whose request
//! runs while the next comes. It holds what it has read by then, and that is not counted before it is
//! let in: no more than one buffer of a thread's, or than the buffer of its own by which it had read
//! the one before (`input_buffer_max`). A WebSocket is closed
//! after a while. The other waits for as long as its request runs, to which nothing here sets an end.
//!
//! The count can pass the limit by what had begun by then: for each such connection at most what
//! the options allow it, as the README of this crate lists.

mod lent;
mod pool;
mod steps;

pub(crate) use lent::Lent;
pub use pool::MemoryUse;
pub(crate) use pool::{Charge, Pool, Share};

#[cfg(test)]
mod orders;
#[cfg(test)]
mod tests;
