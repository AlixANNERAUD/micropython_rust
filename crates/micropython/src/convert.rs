//! Conversions between Rust values and Python objects.

use micropython_sys as sys;

use crate::{Error, ExceptionKind, Object, Python};

/// A Rust value that can become a Python object.
///
/// | Rust | Python |
/// | --- | --- |
/// | `bool` | `bool` |
/// | `i8` to `i64`, `isize`, `u8` to `u64`, `usize` | `int` |
/// | `f32` (feature `float`) | `float` |
/// | `str` | `str` |
/// | `[u8]` | `bytes` |
/// | `Option<T>` | `None`, or the object of the value |
/// | `Object` | the same object |
/// | a reference to one of these | the same as the value |
///
/// An integer of more than 31 bits on a 32-bit target, or of more than 63 bits, needs the feature
/// `big-integers`. An integer above `i64::MAX` raises `OverflowError` with all features.
///
/// For collections, see [`Python::list`], [`Python::tuple`] and [`Python::dictionary`].
pub trait ToObject<'python> {
    /// Make the object.
    ///
    /// # Errors
    ///
    /// The value does not fit, or the heap is full.
    fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>>;
}

/// A Rust value that can come from a Python object, for [`Object::extract`].
///
/// | Python | Rust |
/// | --- | --- |
/// | `bool` | `bool` |
/// | `int` | `i8` to `i64`, `isize`, `u8` to `u64`, `usize` |
/// | `float`, `int` | `f32` (feature `float`) |
/// | `str` | `&str` |
/// | `bytes` | `&[u8]` |
/// | `None`, or an object for `T` | `Option<T>` |
///
/// An integer above `i64::MAX` raises `OverflowError`. The references borrow the [`Object`].
///
/// The type must be the exact one. For example, `extract::<i32>()` raises `TypeError` for `True`.
/// In CPython, `bool` is a subclass of `int`. In MicroPython, it is not.
pub trait FromObject<'object, 'python>: Sized {
    /// Read the object.
    ///
    /// # Errors
    ///
    /// `TypeError` for another type of object, `OverflowError` if the value does not fit, and
    /// `ValueError` for a string that is not valid UTF-8.
    fn from_object(object: &'object Object<'python>) -> Result<Self, Error<'python>>;
}

impl<'python, T: ToObject<'python> + ?Sized> ToObject<'python> for &T {
    fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>> {
        (**self).to_object(python)
    }
}

impl<'python> ToObject<'python> for Object<'python> {
    fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>> {
        // SAFETY: The object owns its cell.
        unsafe { python.object_from(|result| sys::micropython_copy(self.cell(), result)) }
    }
}

impl<'python, T: ToObject<'python>> ToObject<'python> for Option<T> {
    fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>> {
        match self {
            Some(value) => value.to_object(python),
            None => python.none(),
        }
    }
}

impl<'object, 'python, T: FromObject<'object, 'python>> FromObject<'object, 'python> for Option<T> {
    fn from_object(object: &'object Object<'python>) -> Result<Self, Error<'python>> {
        if constant(object) == sys::NONE {
            Ok(None)
        } else {
            T::from_object(object).map(Some)
        }
    }
}

fn mismatch<'python>(object: &Object<'python>, message: &str) -> Error<'python> {
    object.python().error(ExceptionKind::TypeError, message)
}

fn constant(object: &Object<'_>) -> i32 {
    // SAFETY: The object owns its cell.
    unsafe { sys::micropython_constant(object.cell()) }
}

impl<'python> ToObject<'python> for bool {
    fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>> {
        python.constant(if *self { sys::TRUE } else { sys::FALSE })
    }
}

impl<'python> FromObject<'_, 'python> for bool {
    fn from_object(object: &Object<'python>) -> Result<Self, Error<'python>> {
        match constant(object) {
            sys::FALSE => Ok(false),
            sys::TRUE => Ok(true),
            _ => Err(mismatch(object, "expected bool")),
        }
    }
}

fn overflow(python: Python<'_>) -> Error<'_> {
    python.error(ExceptionKind::OverflowError, "integer does not fit")
}

fn to_integer(python: Python<'_>, value: Option<i64>) -> Result<Object<'_>, Error<'_>> {
    let value = value.ok_or_else(|| overflow(python))?;
    // SAFETY: The token shows that `run` is in progress.
    unsafe { python.object_from(|result| sys::micropython_new_integer(value, result)) }
}

fn from_integer<'python>(object: &Object<'python>) -> Result<i64, Error<'python>> {
    let mut value = 0;
    // SAFETY: The object owns its cell, and the place is valid.
    unsafe {
        object
            .python()
            .outcome(|result| sys::micropython_get_integer(object.cell(), &mut value, result))
    }?;
    Ok(value)
}

macro_rules! integers {
    ($($integer:ty)*) => {$(
        impl<'python> ToObject<'python> for $integer {
            fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>> {
                to_integer(python, i64::try_from(*self).ok())
            }
        }

        impl<'python> FromObject<'_, 'python> for $integer {
            fn from_object(object: &Object<'python>) -> Result<Self, Error<'python>> {
                from_integer(object)?
                    .try_into()
                    .map_err(|_| overflow(object.python()))
            }
        }
    )*};
}

integers!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);

#[cfg(feature = "float")]
impl<'python> ToObject<'python> for f32 {
    fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>> {
        // SAFETY: The token shows that `run` is in progress.
        unsafe { python.object_from(|result| sys::micropython_new_float(*self, result)) }
    }
}

#[cfg(feature = "float")]
impl<'python> FromObject<'_, 'python> for f32 {
    fn from_object(object: &Object<'python>) -> Result<Self, Error<'python>> {
        // The C function accepts `True` and `False` as 1 and 0.
        if matches!(constant(object), sys::TRUE | sys::FALSE) {
            return Err(mismatch(object, "expected float"));
        }
        let mut value = 0.0;
        // SAFETY: The object owns its cell, and the place is valid.
        unsafe {
            object
                .python()
                .outcome(|result| sys::micropython_get_float(object.cell(), &mut value, result))
        }?;
        Ok(value)
    }
}

impl<'python> ToObject<'python> for str {
    fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>> {
        // SAFETY: The data is UTF-8 and valid during the call.
        unsafe {
            python.object_from(|result| {
                sys::micropython_new_string(self.as_ptr(), self.len(), result)
            })
        }
    }
}

impl<'object, 'python> FromObject<'object, 'python> for &'object str {
    fn from_object(object: &'object Object<'python>) -> Result<Self, Error<'python>> {
        object
            .as_str()
            .ok_or_else(|| mismatch(object, "expected str of valid UTF-8"))
    }
}

impl<'python> ToObject<'python> for [u8] {
    fn to_object(&self, python: Python<'python>) -> Result<Object<'python>, Error<'python>> {
        // SAFETY: The data is valid during the call.
        unsafe {
            python
                .object_from(|result| sys::micropython_new_bytes(self.as_ptr(), self.len(), result))
        }
    }
}

impl<'object, 'python> FromObject<'object, 'python> for &'object [u8] {
    fn from_object(object: &'object Object<'python>) -> Result<Self, Error<'python>> {
        object
            .as_bytes()
            .ok_or_else(|| mismatch(object, "expected bytes"))
    }
}
