//! The token that gives access to the interpreter.

use core::fmt;
use core::marker::PhantomData;
use core::ptr::null_mut;

use micropython_sys as sys;

use crate::{Error, ExceptionKind, Object, ToObject};

/// Access to the interpreter, inside [`Interpreter::run`](crate::Interpreter::run) or inside a
/// function of a module.
///
/// `'python` is a different lifetime for each `run` and for each call of a function. The compiler
/// refuses a program that lets a token or an object leave its scope, or that gives it to another
/// thread.
///
/// Use the interpreter only on the stack that called `run`. On another stack, for example
/// in a coroutine that `program` starts, each operation gives [`Error::Stack`].
///
/// The stack of a coroutine can also be an array inside this stack. If your program suspends such
/// coroutines, end the suspended calls of the interpreter in the reverse order of their start. If not,
/// the process stops.
#[derive(Clone, Copy, Debug)]
pub struct Python<'python> {
    // The mutable pointer makes the lifetime invariant, and the type neither `Send` nor `Sync`.
    scope: PhantomData<*mut &'python ()>,
}

impl<'python> Python<'python> {
    /// # Safety
    ///
    /// The C code is between `micropython_enter` and `micropython_leave` for as long as `'python`.
    pub(crate) unsafe fn new() -> Self {
        Self { scope: PhantomData }
    }

    /// Run source text in the module `__main__`.
    ///
    /// # Errors
    ///
    /// An error in the text or during the run.
    pub fn execute(self, source: &str) -> Result<(), Error<'python>> {
        self.run_source(source, false).map(drop)
    }

    /// Give the value of one expression.
    ///
    /// # Errors
    ///
    /// An error in the text or during the run.
    pub fn evaluate(self, source: &str) -> Result<Object<'python>, Error<'python>> {
        self.run_source(source, true).map(required)
    }

    /// Whether `source` is the start of a statement that needs more lines: a block such as `if`, an
    /// open bracket, a text with three quotes, or a `\` at the end. A Python prompt then asks for the
    /// next line.
    ///
    /// Join the lines with `\n`, and add no `\n` at the end. A block ends with an empty line, so the
    /// text then ends with `\n`. The check does not parse the text, and it does not know comments.
    ///
    /// # Errors
    ///
    /// [`Error::Memory`], [`Error::Stack`] or [`Error::Abort`].
    #[cfg(feature = "interactive")]
    pub fn needs_more_lines(self, source: &str) -> Result<bool, Error<'python>> {
        // SAFETY: The text is valid during the call.
        unsafe {
            self.outcome(|result| {
                sys::micropython_needs_more_lines(source.as_ptr(), source.len(), result)
            })
        }
        .map(|more| more.is_some())
    }

    /// Run one statement in the module `__main__`, as a Python prompt does: the value of an
    /// expression goes to [`Host::write`](crate::Host::write) as `repr` and a new line, if it is not
    /// `None`. A text with no statement does nothing.
    ///
    /// The script can replace the function that writes the value: the name is `__repl_print__`.
    ///
    /// # Errors
    ///
    /// As [`Python::execute`]. A text with two statements on two lines gives `SyntaxError`, and
    /// none of them runs.
    #[cfg(feature = "interactive")]
    pub fn execute_interactive(self, source: &str) -> Result<(), Error<'python>> {
        // SAFETY: The text is valid during the call.
        unsafe {
            self.outcome(|result| {
                sys::micropython_run_statement(source.as_ptr(), source.len(), result)
            })
        }
        .map(drop)
    }

    fn run_source(
        self,
        source: &str,
        evaluate: bool,
    ) -> Result<Option<Object<'python>>, Error<'python>> {
        // SAFETY: The text is valid during the call.
        unsafe {
            self.outcome(|result| {
                sys::micropython_run_source(source.as_ptr(), source.len(), evaluate, result)
            })
        }
    }

    /// Run a file in the module `__main__`. [`Host`](crate::Host) supplies the file.
    ///
    /// With the feature `sys`, `sys.argv` becomes the path and `arguments`, and `sys.path[0]` the
    /// directory of the file, so that `import` finds the files beside it.
    ///
    /// # Errors
    ///
    /// `OSError` if the host cannot open or read the file, or an error in the file.
    #[cfg(feature = "import")]
    pub fn run_file(self, path: &str, arguments: &[&str]) -> Result<(), Error<'python>> {
        let arguments = self.list(arguments)?;
        // SAFETY: The path is valid during the call, and the object is a list.
        unsafe {
            self.outcome(|result| {
                sys::micropython_run_file(path.as_ptr(), path.len(), arguments.cell(), result)
            })
        }
        .map(drop)
    }

    /// Read a global name of the module `__main__`. `None`: the name does not exist.
    ///
    /// # Errors
    ///
    /// [`Error::Memory`], [`Error::Stack`] or [`Error::Abort`].
    pub fn global(self, name: &str) -> Result<Option<Object<'python>>, Error<'python>> {
        // SAFETY: The name is valid during the call.
        unsafe {
            self.outcome(|result| sys::micropython_get_global(name.as_ptr(), name.len(), result))
        }
    }

    /// Write a global name of the module `__main__`.
    ///
    /// # Errors
    ///
    /// The conversion of the value fails, or the heap is full. `RuntimeError` if the name has more
    /// than 255 bytes or the interpreter has too many names.
    pub fn set_global(
        self,
        name: &str,
        value: impl ToObject<'python>,
    ) -> Result<(), Error<'python>> {
        let value = value.to_object(self)?;
        // SAFETY: The name is valid during the call, and the object owns its cell.
        unsafe {
            self.outcome(|result| {
                sys::micropython_set_global(name.as_ptr(), name.len(), value.cell(), result)
            })
        }
        .map(drop)
    }

    /// Make the Python object `None`.
    ///
    /// # Errors
    ///
    /// [`Error::Memory`], [`Error::Stack`] or [`Error::Abort`].
    pub fn none(self) -> Result<Object<'python>, Error<'python>> {
        self.constant(sys::NONE)
    }

    pub(crate) fn constant(self, constant: i32) -> Result<Object<'python>, Error<'python>> {
        // SAFETY: The token shows that `run` is in progress.
        unsafe { self.object_from(|result| sys::micropython_new_constant(constant, result)) }
    }

    /// Make a Python object from a Rust value. See [`ToObject`] for the types.
    ///
    /// # Errors
    ///
    /// The value does not fit, or the heap is full.
    pub fn object(self, value: impl ToObject<'python>) -> Result<Object<'python>, Error<'python>> {
        value.to_object(self)
    }

    /// Make a list.
    ///
    /// # Errors
    ///
    /// The conversion of an item fails, or the heap is full.
    pub fn list(
        self,
        items: impl IntoIterator<Item = impl ToObject<'python>>,
    ) -> Result<Object<'python>, Error<'python>> {
        let list = self.collection(sys::LIST)?;
        for item in items {
            self.append(&list, item.to_object(self)?)?;
        }
        Ok(list)
    }

    /// Make a tuple.
    ///
    /// # Errors
    ///
    /// The conversion of an item fails, or the heap is full.
    pub fn tuple(
        self,
        items: impl IntoIterator<Item = impl ToObject<'python>>,
    ) -> Result<Object<'python>, Error<'python>> {
        let list = self.list(items)?;
        // SAFETY: The object is a list.
        unsafe { self.object_from(|result| sys::micropython_new_tuple(list.cell(), result)) }
    }

    /// Make a dictionary from keys and values.
    ///
    /// # Errors
    ///
    /// The conversion of an item fails, a key has no hash, or the heap is full.
    pub fn dictionary(
        self,
        items: impl IntoIterator<Item = (impl ToObject<'python>, impl ToObject<'python>)>,
    ) -> Result<Object<'python>, Error<'python>> {
        let dictionary = self.collection(sys::DICTIONARY)?;
        for (key, value) in items {
            dictionary.set_item(key, value)?;
        }
        Ok(dictionary)
    }

    fn collection(self, kind: i32) -> Result<Object<'python>, Error<'python>> {
        // SAFETY: The token shows that `run` is in progress.
        unsafe { self.object_from(|result| sys::micropython_new_collection(kind, result)) }
    }

    /// `list` must be a list.
    fn append(self, list: &Object<'python>, item: Object<'python>) -> Result<(), Error<'python>> {
        // SAFETY: The objects own their cells. The C code raises an exception for another type.
        unsafe { self.outcome(|result| sys::micropython_append(list.cell(), item.cell(), result)) }
            .map(drop)
    }

    /// Make an exception, to return it from a function of a module.
    ///
    /// If the crate cannot make the exception, the result is another error, for example
    /// [`Error::Memory`].
    pub fn error(self, kind: ExceptionKind, message: &str) -> Error<'python> {
        // SAFETY: The message is valid during the call, and `kind` is one of the constants.
        let exception = unsafe {
            self.object_from(|result| {
                sys::micropython_new_exception(kind as i32, message.as_ptr(), message.len(), result)
            })
        };
        match exception {
            Ok(exception) => Error::Exception(exception),
            Err(error) => error,
        }
    }

    /// Call a function of the C interface that has a `result`.
    ///
    /// # Safety
    ///
    /// `operation` calls exactly one such function, gives it the pointer that it receives, obeys
    /// its conditions and returns its status.
    pub(crate) unsafe fn outcome(
        self,
        operation: impl FnOnce(*mut *mut sys::Cell) -> i32,
    ) -> Result<Option<Object<'python>>, Error<'python>> {
        let mut cell = null_mut();
        let status = operation(&mut cell);
        // SAFETY: The function always writes the result. The cell belongs to this call.
        let object = unsafe { Object::from_cell(self, cell) };
        Error::check(status, object)
    }

    /// Call a function of the C interface that gives an object if it succeeds.
    ///
    /// # Safety
    ///
    /// As [`Python::outcome`].
    pub(crate) unsafe fn object_from(
        self,
        operation: impl FnOnce(*mut *mut sys::Cell) -> i32,
    ) -> Result<Object<'python>, Error<'python>> {
        // SAFETY: By the condition of this function.
        unsafe { self.outcome(operation) }.map(required)
    }
}

/// Writes to [`Host::write`](crate::Host::write), where `print` of a script writes. It needs no
/// memory of the heap.
///
/// [`Error::write_traceback`] shows an example. A function of [`Host`](crate::Host) cannot use this:
/// it gives an error there, and also on another stack.
impl fmt::Write for Python<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        // SAFETY: The token shows that `run` is in progress. The text is valid during the call. The
        // C code refuses the call during a function of the host, so there is one reference to it.
        let written = unsafe { sys::micropython_write_output(text.as_ptr(), text.len()) };
        if written { Ok(()) } else { Err(fmt::Error) }
    }
}

/// The object of a function that always gives one.
fn required(object: Option<Object<'_>>) -> Object<'_> {
    object.expect("the C interface gives an object")
}
