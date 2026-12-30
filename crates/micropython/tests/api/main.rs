//! Tests of the safe API, one module for each topic.

mod common;
mod conversions;
mod errors;
#[cfg(feature = "import")]
mod files;
mod handles;
mod host;
mod lifecycle;
mod memory;
mod modules;
mod printing;
mod recursion;
