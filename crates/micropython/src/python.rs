//! The token that gives access to the interpreter.

use core::marker::PhantomData;
use core::ptr::null_mut;

use micropython_sys as sys;

use crate::{Error, Object};

/// Access to the interpreter, inside [`Interpreter::run`](crate::Interpreter::run).
///
/// `'python` is a different lifetime for each `run`. The compiler refuses a program that lets a
/// token or an object leave its scope, or that gives it to another thread.
///
/// Use the interpreter only on the stack on which `run` was called. On another stack, for example
/// in a coroutine that `program` starts, each operation gives [`Error::Stack`].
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
}

/// The object of a function that always gives one.
fn required(object: Option<Object<'_>>) -> Object<'_> {
    object.expect("the C interface gives an object")
}
