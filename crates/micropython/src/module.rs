//! Python modules in Rust.

use core::ffi::c_void;
use core::fmt;
use core::marker::PhantomData;

use micropython_sys as sys;

use crate::object::slice;
use crate::{Error, ExceptionKind, Object, Python, ToObject};

/// A Python module: a table of names and values.
///
/// The table can be a constant, which stays in flash. Python gets the value of a name when the
/// script reads it. Therefore `from module import *` does not import the names of the table.
///
/// ```
/// use micropython::{Arguments, Error, Function, Module, Object, Python, Value};
///
/// fn double<'python>(
///     python: Python<'python>,
///     arguments: Arguments<'_, 'python>,
/// ) -> Result<Object<'python>, Error<'python>> {
///     python.object(arguments.get(0)?.extract::<i32>()? * 2)
/// }
///
/// const BOARD: Module = Module {
///     name: "board",
///     entries: &[
///         ("LIMIT", Value::Integer(30)),
///         ("double", Value::Function(Function(&double))),
///     ],
/// };
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Module<'environment> {
    /// The name for `import`. At most 255 bytes.
    pub name: &'environment str,
    /// The names and the values. If a name is there twice, the first one counts.
    pub entries: &'environment [(&'environment str, Value<'environment>)],
}

/// A value in a [`Module`].
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Value<'environment> {
    /// An integer.
    Integer(i32),
    /// A floating-point number.
    #[cfg(feature = "float")]
    Float(f32),
    /// A string.
    Text(&'environment str),
    /// A function.
    Function(Function<'environment>),
}

/// What [`Host::module`](crate::Host::module) gives for a name (feature `dynamic-modules`).
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum ModuleSource {
    /// A table in Rust, as for [`Interpreter::register`](crate::Interpreter::register). It is
    /// `'static`, because the module stays loaded after `run`.
    Rust(&'static Module<'static>),
    /// A module that `mpy-cross` compiled.
    #[cfg(feature = "bytecode")]
    Bytecode(crate::Bytecode),
}

/// The type of a function or a closure that Python can call.
///
/// A closure needs this type at its `let`. Without it, the compiler does not find the lifetimes.
/// See [`Function`].
pub type Callable<'environment> = dyn for<'python> Fn(
        Python<'python>,
        Arguments<'_, 'python>,
    ) -> Result<Object<'python>, Error<'python>>
    + 'environment;

/// A Rust function that Python can call.
///
/// It refers to a function, as in the example of [`Module`], or to a closure that borrows state of
/// the program. Python can call it again while it runs, so it is `Fn`: use [`core::cell::Cell`] for
/// state that changes.
///
/// Bind a closure with `let` and the type `&Callable`:
///
/// ```
/// # use core::mem::MaybeUninit;
/// use core::cell::Cell;
/// use micropython::{Callable, Function, Module, Value};
/// # use micropython::{Host, Interpreter, Limits, SetupError};
/// # struct Silent;
/// # impl Host for Silent {
/// #     fn write(&mut self, _: &[u8]) {}
/// # }
///
/// let total = Cell::new(0);
/// let add: &Callable = &|python, arguments| {
///     total.set(total.get() + arguments.get(0)?.extract::<i32>()?);
///     python.object(total.get())
/// };
/// let counter = Module {
///     name: "counter",
///     entries: &[("add", Value::Function(Function(add)))],
/// };
/// # let mut heap = [MaybeUninit::uninit(); 16 * 1024];
/// # let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
/// # interpreter.register(&counter)?;
/// # interpreter.run(&mut Silent, |python| {
/// #     python.execute("import counter\ncounter.add(2)\nassert counter.add(3) == 5").unwrap();
/// # });
/// # assert_eq!(total.get(), 5);
/// # Ok::<(), SetupError>(())
/// ```
///
/// Declare the state, the closures and the module before the interpreter. Rust drops local
/// variables in the reverse order, and the interpreter must end first.
///
/// A panic in the function stops the process.
#[derive(Clone, Copy)]
pub struct Function<'environment>(pub &'environment Callable<'environment>);

impl fmt::Debug for Function<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Function")
    }
}

/// The arguments of a call from Python. Keyword arguments are not possible: they raise `TypeError`.
pub struct Arguments<'call, 'python> {
    pointer: *const c_void,
    count: usize,
    python: Python<'python>,
    call: PhantomData<&'call ()>,
}

impl<'python> Arguments<'_, 'python> {
    /// The number of arguments.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Get an argument.
    ///
    /// # Errors
    ///
    /// `TypeError` if the script gave fewer arguments.
    pub fn get(&self, index: usize) -> Result<Object<'python>, Error<'python>> {
        if index >= self.count {
            return Err(self
                .python
                .error(ExceptionKind::TypeError, "missing argument"));
        }
        // SAFETY: The C code keeps the arguments until the function returns, and `'call` ends
        // before that. The index is less than the count.
        unsafe {
            self.python
                .object_from(|result| sys::micropython_argument(self.pointer, index, result))
        }
    }
}

impl fmt::Debug for Arguments<'_, '_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = formatter.debug_list();
        for index in 0..self.count {
            list.entry(&self.get(index));
        }
        list.finish()
    }
}

/// Give an outcome to the C code.
///
/// # Safety
///
/// `result` is a valid place. The caller releases the cell.
pub(crate) unsafe fn give<'python>(
    outcome: Result<Option<Object<'python>>, Error<'python>>,
    result: *mut *mut sys::Cell,
) -> i32 {
    let (status, object) = match outcome {
        Ok(object) => (sys::OK, object),
        Err(error) => error.into_status(),
    };
    if let Some(object) = object {
        // SAFETY: By the condition above.
        unsafe { *result = object.into_cell() };
    }
    status
}

pub(crate) extern "C" fn call(
    function: *const c_void,
    arguments: *const c_void,
    count: usize,
    result: *mut *mut sys::Cell,
) -> i32 {
    // SAFETY: `lookup` gave this address in a module or a class. `register` borrows a module for as
    // long as the interpreter can be used. A module of `Host::module` and a class are `'static`.
    let function = unsafe { &*function.cast::<Function<'_>>() };
    // SAFETY: The C code calls this function only during a call of the interface, so during `run`.
    // The function accepts each lifetime, so it cannot keep a value with this one.
    let python = unsafe { Python::new() };
    let arguments = Arguments {
        pointer: arguments,
        count,
        python,
        call: PhantomData,
    };
    let outcome = (function.0)(python, arguments).map(Some);
    // SAFETY: The C code gives a valid place, and it releases the cell.
    unsafe { give(outcome, result) }
}

/// The value of the first entry with this name.
pub(crate) fn find<'table, T>(entries: &'table [(&str, T)], name: &[u8]) -> Option<&'table T> {
    let entry = entries.iter().find(|(entry, _)| entry.as_bytes() == name);
    entry.map(|(_, value)| value)
}

/// Make a function object.
///
/// # Safety
///
/// `function` stays valid and does not move for as long as the interpreter can be used.
pub(crate) unsafe fn function_object<'python>(
    python: Python<'python>,
    function: &Function<'_>,
) -> Result<Object<'python>, Error<'python>> {
    let function: *const Function<'_> = function;
    // SAFETY: `call` reads the pointer as a `Function`, which stays valid by the condition above.
    unsafe { python.object_from(|result| sys::micropython_new_function(function.cast(), result)) }
}

pub(crate) extern "C" fn lookup(
    table: *const c_void,
    name: *const u8,
    length: usize,
    result: *mut *mut sys::Cell,
) -> i32 {
    // SAFETY: `register` or `Host::module` gave this address of a module, which stays valid as for
    // `call`. The name is valid during the call.
    let (module, name) = unsafe { (&*table.cast::<Module<'_>>(), slice(name, length)) };
    // SAFETY: The C code calls this function only during a call of the interface, so during `run`.
    // The objects do not leave this function, except the cell of the result.
    let python = unsafe { Python::new() };
    let outcome = find(module.entries, name)
        .map(|value| match value {
            Value::Integer(value) => value.to_object(python),
            #[cfg(feature = "float")]
            Value::Float(value) => value.to_object(python),
            Value::Text(value) => value.to_object(python),
            // SAFETY: The function stays valid as the module.
            Value::Function(function) => unsafe { function_object(python, function) },
        })
        .transpose();
    // SAFETY: The C code gives a valid place, and it releases the cell.
    unsafe { give(outcome, result) }
}
