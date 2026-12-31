//! Tests of the C interface. The crate `micropython` has the complete tests.

mod calls;
mod common;
#[cfg(feature = "import")]
mod files;
mod lifecycle;
#[cfg(feature = "collect-always")]
mod names;
mod ports;
mod real;
mod recursion;
mod status;
mod values;
