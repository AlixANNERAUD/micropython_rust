//! Errors of Python.

use core::fmt;

use micropython_sys as sys;

use crate::Object;
use crate::object::slice;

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
    /// `StopIteration`. The `__next__` of a [`Class`](crate::Class) returns it at the end.
    StopIteration = sys::STOP_ITERATION,
    /// `SyntaxError`.
    SyntaxError = sys::SYNTAX_ERROR,
    /// `TypeError`.
    TypeError = sys::TYPE_ERROR,
    /// `ValueError`.
    ValueError = sys::VALUE_ERROR,
}

/// The place in the script where the MicroPython heap was full, in [`Error::Memory`].
///
/// This is the innermost line of the script at which the exception was raised. If the script catches an
/// exception and raises the same object again, the place is that of the first raise. When the program
/// gets the error, the object loses its place. A later `raise` with this object then gives a new one.
///
/// Each part is `None` if it is not known:
///
/// - Rust made the error, with `MemoryPlace::default()`, or no script was running;
/// - the parser or the compiler needed the memory: `file` and `line` are then those of the `import`
///   or `exec` in the script, if there is one;
/// - the heap had no space for a traceback, and the interpreter kept the place of a later `MemoryError`
///   instead.
///
/// If a function of a module returns [`Error::Memory`], Python raises a new `MemoryError`. The place is
/// then the line of the script that called this function, and the first place is lost.
///
/// The value uses one small block of the MicroPython heap, as an [`Object`] does.
#[derive(Default)]
pub struct MemoryPlace<'python> {
    /// The cell has a place and no Python object. Use only `cell` of this value.
    place: Option<Object<'python>>,
}

impl MemoryPlace<'_> {
    /// The name of the file. It is `<string>` for a text that the program runs.
    pub fn file(&self) -> Option<&str> {
        self.name(false)
    }

    /// The number of the line. The first line is 1.
    pub fn line(&self) -> Option<usize> {
        let place = self.place.as_ref()?.cell();
        // SAFETY: The value owns the cell, and `check` made it from the status `MEMORY`.
        Some(unsafe { sys::micropython_place_line(place) }).filter(|&line| line != 0)
    }

    /// The name of the function. It is `<module>` for a line outside each function.
    pub fn function(&self) -> Option<&str> {
        self.name(true)
    }

    /// Write the traceback, as MicroPython writes it for an exception. This needs no memory of the heap.
    fn write_traceback(&self, output: &mut dyn fmt::Write) -> fmt::Result {
        let (Some(file), Some(line)) = (self.file(), self.line()) else {
            return output.write_str("MemoryError\n");
        };
        let (separator, function) = self.function().map_or(("", ""), |name| (", in ", name));
        writeln!(
            output,
            "Traceback (most recent call last):\n  \
             File \"{file}\", line {line}{separator}{function}\nMemoryError"
        )
    }

    fn name(&self, function: bool) -> Option<&str> {
        let place = self.place.as_ref()?.cell();
        let mut length = 0;
        // SAFETY: As in `line`.
        let name = unsafe { sys::micropython_place_name(place, function, &mut length) };
        // SAFETY: A name does not change. It stays valid until the interpreter stops, and the
        // lifetime `'python` of this value ends before that.
        let name = (!name.is_null()).then(|| unsafe { slice(name, length) })?;
        core::str::from_utf8(name).ok()
    }
}

impl fmt::Debug for MemoryPlace<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryPlace")
            .field("file", &self.file())
            .field("line", &self.line())
            .field("function", &self.function())
            .finish()
    }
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
    ///
    /// To raise this error in a function of a module, return `Error::Memory(MemoryPlace::default())`.
    Memory(MemoryPlace<'python>),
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
            // The status is `MEMORY`: the cell has no object.
            (_, place) => Self::Memory(MemoryPlace { place }),
        })
    }

    /// The status for the C code, and the exception.
    pub(crate) fn into_status(self) -> (i32, Option<Object<'python>>) {
        match self {
            Self::Exception(exception) => (sys::EXCEPTION, Some(exception)),
            Self::Exit(exception) => (sys::EXIT, Some(exception)),
            Self::Memory(_) => (sys::MEMORY, None),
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
            Self::Memory(_) | Self::Stack | Self::Abort => false,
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
            Self::Memory(place) => place.write_traceback(output),
            Self::Stack | Self::Abort => writeln!(output, "{self}"),
        }
    }
}

impl fmt::Display for Error<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Exception(exception) | Self::Exit(exception) => {
                return exception.print(sys::PRINT_EXCEPTION, formatter);
            }
            Self::Memory(_) => "MemoryError",
            Self::Stack => "no access to the interpreter from this place",
            Self::Abort => "the program stopped the script",
        })
    }
}

impl core::error::Error for Error<'_> {}
