//! Errors of Python.

use core::fmt;

use micropython_sys as sys;

use crate::Object;

/// A type of exception that Rust can test with [`Error::is`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ExceptionKind {
    /// `BaseException`. Each exception is a subclass of it.
    BaseException = sys::BASE_EXCEPTION,
    /// `AttributeError`.
    AttributeError = sys::ATTRIBUTE_ERROR,
    /// `ImportError`.
    ImportError = sys::IMPORT_ERROR,
    /// `IndexError`.
    IndexError = sys::INDEX_ERROR,
    /// `KeyError`.
    KeyError = sys::KEY_ERROR,
    /// `NameError`.
    NameError = sys::NAME_ERROR,
    /// `NotImplementedError`.
    NotImplementedError = sys::NOT_IMPLEMENTED_ERROR,
    /// `OSError`.
    OsError = sys::OS_ERROR,
    /// `OverflowError`.
    OverflowError = sys::OVERFLOW_ERROR,
    /// `RuntimeError`.
    RuntimeError = sys::RUNTIME_ERROR,
    /// `SyntaxError`.
    SyntaxError = sys::SYNTAX_ERROR,
    /// `TypeError`.
    TypeError = sys::TYPE_ERROR,
    /// `ValueError`.
    ValueError = sys::VALUE_ERROR,
}

/// The reason why an operation in Python did not succeed.
///
/// [`Display`](fmt::Display) gives the type and the message, for example `ValueError: too large`.
#[derive(Debug)]
pub enum Error<'python> {
    /// A Python exception. The text of the object is the message.
    Exception(Object<'python>),
    /// The exception `SystemExit`: the script asks for its end.
    Exit(Object<'python>),
    /// The MicroPython heap is full. The interpreter stays usable.
    ///
    /// The memory of the script does not always become free immediately: an old word on the stack
    /// can look like the address of an object, and keeps this object alive for some time. If the
    /// program needs all the memory, start a new interpreter.
    Memory,
    /// The program reached the stack limit before it entered Python, or it uses the interpreter
    /// on another stack than [`Interpreter::run`](crate::Interpreter::run), or in a formatter that
    /// writes the text of an object.
    ///
    /// A recursion in the script that is too deep is a `RuntimeError`, in [`Error::Exception`].
    Stack,
    /// [`Host::poll`](crate::Host::poll) stopped the script.
    ///
    /// A script cannot catch it.
    Abort,
}

impl<'python> Error<'python> {
    /// Make a result from the status of a C function.
    pub(crate) fn check(
        status: i32,
        object: Option<Object<'python>>,
    ) -> Result<Option<Object<'python>>, Self> {
        Err(match (status, object) {
            (sys::OK, object) => return Ok(object),
            (sys::EXCEPTION, Some(exception)) => Self::Exception(exception),
            (sys::EXIT, Some(exception)) => Self::Exit(exception),
            (sys::STACK, _) => Self::Stack,
            (sys::ABORT, _) => Self::Abort,
            _ => Self::Memory,
        })
    }

    /// Test if this is an exception of the type `kind` or of a subclass.
    pub fn is(&self, kind: ExceptionKind) -> bool {
        match self {
            Self::Exception(exception) | Self::Exit(exception) => {
                // SAFETY: The object owns its cell, and `kind` is one of the constants.
                unsafe { sys::micropython_is_kind(exception.cell(), kind as i32) }
            }
            Self::Memory | Self::Stack | Self::Abort => false,
        }
    }

    /// Write the traceback, the type and the message, as Python does for an exception that no code
    /// catches.
    ///
    /// The formatter cannot use the interpreter during this call, as for [`Object`].
    ///
    /// # Errors
    ///
    /// The error of `output`.
    pub fn write_traceback(&self, output: &mut dyn fmt::Write) -> fmt::Result {
        match self {
            Self::Exception(exception) | Self::Exit(exception) => {
                exception.print(sys::PRINT_TRACEBACK, output)
            }
            _ => writeln!(output, "{self}"),
        }
    }
}

impl fmt::Display for Error<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Exception(exception) | Self::Exit(exception) => {
                return exception.print(sys::PRINT_EXCEPTION, formatter);
            }
            Self::Memory => "MemoryError",
            Self::Stack => "no access to the interpreter from this place",
            Self::Abort => "the program stopped the script",
        })
    }
}

impl core::error::Error for Error<'_> {}
