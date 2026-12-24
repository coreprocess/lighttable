//! What Lighttable is about, without any I/O: artifacts, who may do what with them, how long they stay, and how their
//! files are named.

pub mod access;
pub mod artifact;
pub mod directory;
pub mod error;
pub mod id;
pub mod path;
pub mod terms;
pub mod text;
pub mod timestamp;

pub use error::{Error, Result};
pub use timestamp::Timestamp;
