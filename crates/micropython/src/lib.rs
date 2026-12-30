//! Safe Rust API to embed the MicroPython interpreter in a `no_std` program.

#![no_std]

mod convert;
mod error;
mod host;
mod interpreter;
mod module;
mod object;
mod python;

pub use convert::{FromObject, ToObject};
pub use error::{Error, ExceptionKind};
pub use host::{ErrorNumber, Host, PathKind};
pub use interpreter::{Interpreter, Limits, SetupError};
pub use module::{Arguments, Callable, Function, Module, Value};
pub use object::{Items, Object};
pub use python::Python;
