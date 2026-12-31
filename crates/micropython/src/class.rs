//! Objects of the program, with methods.

use core::ffi::c_void;

use micropython_sys as sys;

use crate::module::{find, function_object, give};
use crate::object::slice;
use crate::{Arguments, Error, Function, Object, Python, ToObject};

/// The type of the objects that [`Python::instance`] makes: a table of methods and constants.
///
/// An object of a class is the class and one number. The program gives the number its meaning, for
/// example an index in an array. The interpreter does not tell the program when it removes an
/// object. A script releases a resource with `with` or with a method.
///
/// Declare a class as a `static`, not as a `const`: two classes are the same only if they have the
/// same address, and two equal `const` classes can have the same address. The functions of a class
/// can use only `static` variables of the program.
///
/// A script reads the names of the table as attributes of an object. A function is a method: the
/// object is its first argument, and [`Object::number`] gives the number. A script cannot change an
/// attribute, make an object or make a subclass. These names have a meaning for Python:
///
/// - `__enter__` and `__exit__`, for `with`. `__exit__` receives the object, the type of the
///   exception, the exception and `None`. It does not run after
///   [`Control::Stop`](crate::Control), and it can fail if the heap is full.
/// - `__next__`, for `for`. It returns [`ExceptionKind::StopIteration`](crate::ExceptionKind) at
///   the end.
/// - With `extended-language`, `__aenter__` and `__aexit__` for `async with`, and `__aiter__` and
///   `__anext__` for `async for`.
///
/// `yield from` also calls the methods `close`, `throw` and `send` of an object. `len()`, an index,
/// a call, arithmetic and order comparisons are not possible, and two objects are equal only if
/// they are the same object.
///
/// ```
/// use core::sync::atomic::{AtomicBool, Ordering};
/// use micropython::{Arguments, Class, Error, Member, Object, Python};
///
/// static LEDS: [AtomicBool; 4] = [const { AtomicBool::new(false) }; 4];
///
/// fn on<'python>(
///     python: Python<'python>,
///     arguments: Arguments<'_, 'python>,
/// ) -> Result<Object<'python>, Error<'python>> {
///     let number = arguments.get(0)?.number(&LED)?;
///     LEDS[number].store(true, Ordering::Relaxed);
///     python.none()
/// }
///
/// static LED: Class = Class {
///     name: "Led",
///     entries: &[("on", Member::method(&on))],
/// };
/// ```
#[derive(Debug)]
pub struct Class {
    /// The name in the text of an object, `<name>`. At most 255 bytes.
    pub name: &'static str,
    /// The names and the values. If a name is there twice, the first one counts.
    pub entries: &'static [(&'static str, Member)],
}

/// A [`Callable`](crate::Callable) that each thread can call.
type SyncCallable = dyn for<'python> Fn(
        Python<'python>,
        Arguments<'_, 'python>,
    ) -> Result<Object<'python>, Error<'python>>
    + Sync;

/// A value in a [`Class`]. It is not a [`Value`](crate::Value), because a `Value` can hold a
/// function that is not `Sync`.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Member {
    /// An integer.
    Integer(i32),
    /// A floating-point number.
    #[cfg(feature = "float")]
    Float(f32),
    /// A string.
    Text(&'static str),
    /// A method. See [`Member::method`].
    Method(Method),
}

impl Member {
    /// A function that receives the object as its first argument.
    ///
    /// The function is `Sync`, because a `static` class is visible to each thread. A closure can
    /// thus capture only references to `Sync` values.
    pub const fn method(function: &'static SyncCallable) -> Self {
        Self::Method(Method(Function(function)))
    }
}

/// The function of a method. [`Member::method`] makes it.
#[derive(Clone, Copy, Debug)]
pub struct Method(Function<'static>);

// SAFETY: Only `Member::method` makes this value, from a function that is `Sync`. The type of the
// field lost this property, and no code can read the field but `lookup`, which gives its address to
// the interpreter.
unsafe impl Sync for Method {}

impl<'python> Python<'python> {
    /// Make an object of a class, for example in a function of a module that a script calls as
    /// `Led(2)`. The program gives `number` its meaning.
    ///
    /// # Errors
    ///
    /// The heap is full, or the name of the class has more than 255 bytes.
    pub fn instance(
        self,
        class: &'static Class,
        number: usize,
    ) -> Result<Object<'python>, Error<'python>> {
        let table: *const Class = class;
        // SAFETY: The name is valid during the call. `lookup` reads the pointer as a `Class`, which
        // is `'static`.
        unsafe {
            self.object_from(|result| {
                sys::micropython_new_instance(
                    lookup,
                    table.cast(),
                    class.name.as_ptr(),
                    class.name.len(),
                    number,
                    result,
                )
            })
        }
    }
}

impl<'python> Object<'python> {
    /// The number of an object that [`Python::instance`] made with this class.
    ///
    /// The object can be older than this call of [`Interpreter::run`](crate::Interpreter::run), so
    /// check that the number is still valid.
    ///
    /// # Errors
    ///
    /// `TypeError` for an object of another class or of another type. `Error::Memory` if the heap is
    /// full.
    pub fn number(&self, class: &'static Class) -> Result<usize, Error<'python>> {
        let table: *const Class = class;
        let mut number = 0;
        // SAFETY: The object owns its cell, and the place is valid. The C code only compares the
        // address of the class.
        unsafe {
            self.python().outcome(|result| {
                sys::micropython_instance_number(self.cell(), table.cast(), &mut number, result)
            })
        }?;
        Ok(number)
    }
}

extern "C" fn lookup(
    table: *const c_void,
    name: *const u8,
    length: usize,
    result: *mut *mut sys::Cell,
) -> i32 {
    // SAFETY: `instance` gave this address of a `'static` class. The name is valid during the call.
    let (class, name) = unsafe { (&*table.cast::<Class>(), slice(name, length)) };
    // SAFETY: The C code calls this function only during a call of the interface, so during `run`.
    // The objects do not leave this function, except the cell of the result.
    let python = unsafe { Python::new() };
    let outcome = find(class.entries, name)
        .map(|member| match member {
            Member::Integer(value) => value.to_object(python),
            #[cfg(feature = "float")]
            Member::Float(value) => value.to_object(python),
            Member::Text(value) => value.to_object(python),
            // SAFETY: The function is in a `'static` table.
            Member::Method(method) => unsafe { function_object(python, &method.0) },
        })
        .transpose();
    // SAFETY: The C code gives a valid place, and it releases the cell.
    unsafe { give(outcome, result) }
}
