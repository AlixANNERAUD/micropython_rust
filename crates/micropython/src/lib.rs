//! Safe Rust API to embed the MicroPython interpreter in a `no_std` program.

#![no_std]

mod error;
mod host;
mod interpreter;
mod object;
mod python;

pub use error::{Error, ExceptionKind};
pub use host::{ErrorNumber, Host, PathKind};
pub use interpreter::{Interpreter, Limits, SetupError};
pub use object::Object;
pub use python::Python;
