//! Errors of Python.

use core::fmt;

use micropython_sys as sys;

use crate::Object;

/// A type of exception that Rust can raise with [`Python::error`](crate::Python::error) and test
/// with [`Error::is`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
#[non_exhaustive]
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
/// A function of a module can return each of these. Python then sees an exception, except for
/// [`Error::Abort`].
///
/// [`Display`](fmt::Display) gives the type and the message, for example `ValueError: too large`.
///
/// An error can refer to a Python object, so it cannot leave
/// [`Interpreter::run`](crate::Interpreter::run). Convert it to a type of the program. This needs no
/// allocator:
///
/// ```
/// # use core::mem::MaybeUninit;
/// use micropython::{Error, ExceptionKind};
/// # use micropython::{Host, Interpreter, Limits, Python, SetupError};
/// # struct Silent;
/// # impl Host for Silent {
/// #     fn write(&mut self, _: &[u8]) {}
/// # }
///
/// #[derive(Debug, PartialEq)]
/// enum Failure {
///     Stopped,
///     NoSuchName,
///     Other,
/// }
///
/// impl From<Error<'_>> for Failure {
///     fn from(error: Error<'_>) -> Self {
///         // Write the text of the error to a log here, if the program needs it.
///         match error {
///             Error::Abort => Self::Stopped,
///             error if error.is(ExceptionKind::NameError) => Self::NoSuchName,
///             _ => Self::Other,
///         }
///     }
/// }
///
/// # let mut heap = [MaybeUninit::uninit(); 16 * 1024];
/// # let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
/// # let mut host = Silent;
/// let result: Result<i32, Failure> =
///     interpreter.run(&mut host, |python| Ok(python.evaluate("missing + 1")?.extract()?));
/// assert_eq!(result, Err(Failure::NoSuchName));
/// # Ok::<(), SetupError>(())
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub enum Error<'python> {
    /// A Python exception. The text of the object is the message.
    Exception(Object<'python>),
    /// The exception `SystemExit`: the script asks for its end. See [`Error::exit_code`].
    Exit(Object<'python>),
    /// The MicroPython heap is full. The interpreter stays usable.
    ///
    /// The memory of the script does not always become free immediately. An old word on the stack
    /// can look like the address of an object. It then keeps this object alive for some time. If the
    /// program needs all the memory, start a new interpreter.
    Memory,
    /// The program cannot enter Python here. It reached the stack limit, or it uses the interpreter:
    ///
    /// - on another stack than [`Interpreter::run`](crate::Interpreter::run);
    /// - in a function of [`Host`](crate::Host);
    /// - in a formatter that receives the text of an object.
    ///
    /// After a lost call of `run`, each operation gives this error until a new start.
    ///
    /// A recursion in the script that is too deep is a `RuntimeError`, in [`Error::Exception`].
    Stack,
    /// [`Host::poll`](crate::Host::poll) stopped the script.
    ///
    /// This ends all nested calls between Rust and Python, and a script cannot catch it. In a
    /// function of a module, each operation gives this error until the function returns, and then
    /// the stop continues, whatever the function returns. Only a write to the host with
    /// [`Python`](crate::Python) still succeeds. A function that returns this error stops the script
    /// too.
    ///
    /// A stop while Rust formats an [`Object`] does not give this error. See there.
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

    /// The status for the C code, and the exception.
    pub(crate) fn into_status(self) -> (i32, Option<Object<'python>>) {
        match self {
            Self::Exception(exception) => (sys::EXCEPTION, Some(exception)),
            Self::Exit(exception) => (sys::EXIT, Some(exception)),
            Self::Memory => (sys::MEMORY, None),
            Self::Stack => (sys::STACK, None),
            Self::Abort => (sys::ABORT, None),
        }
    }

    /// Test if this is an exception of the type `kind` or of a subclass.
    ///
    /// To accept each exception but `SystemExit`, match [`Error::Exception`].
    pub fn is(&self, kind: ExceptionKind) -> bool {
        match self {
            Self::Exception(exception) | Self::Exit(exception) => {
                // SAFETY: The object owns its cell, and `kind` is one of the constants.
                unsafe { sys::micropython_is_kind(exception.cell(), kind as i32) }
            }
            Self::Memory | Self::Stack | Self::Abort => false,
        }
    }

    /// The exit code that the script asks for with `SystemExit`. `None` for another error.
    ///
    /// The code is 0 if the script gives no value, `None` or `False`. It is 1 for a value that is
    /// not an integer or that does not fit.
    pub fn exit_code(&self) -> Option<i32> {
        let Self::Exit(exception) = self else {
            return None;
        };
        let code = exception.attribute("value").and_then(|value| {
            // In Python, `bool` is an integer.
            let code = value.extract::<bool>().map(i32::from);
            code.or_else(|_| Ok(value.extract::<Option<i32>>()?.unwrap_or_default()))
        });
        Some(code.unwrap_or(1))
    }

    /// Write the traceback, the type and the message, as Python does for an exception that no code
    /// catches.
    ///
    /// A [`Python`](crate::Python) token writes to the host, where the script prints:
    ///
    /// ```
    /// # use core::mem::MaybeUninit;
    /// # use micropython::{Host, Interpreter, Limits, SetupError};
    /// # struct Console(String);
    /// # impl Host for Console {
    /// #     fn write(&mut self, text: &[u8]) {
    /// #         self.0.push_str(core::str::from_utf8(text).unwrap());
    /// #     }
    /// # }
    /// # let mut heap = [MaybeUninit::uninit(); 16 * 1024];
    /// # let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    /// # let mut console = Console(String::new());
    /// interpreter.run(&mut console, |mut python| {
    ///     if let Err(error) = python.execute("print('before')\nmissing") {
    ///         // This fails only in a function of the host.
    ///         let _ = error.write_traceback(&mut python);
    ///     }
    /// });
    /// # assert!(console.0.starts_with("before\nTraceback"));
    /// # assert!(console.0.ends_with("NameError: name 'missing' isn't defined\n"));
    /// # Ok::<(), SetupError>(())
    /// ```
    ///
    /// Another formatter cannot use the interpreter during this call, as for [`Object`].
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
