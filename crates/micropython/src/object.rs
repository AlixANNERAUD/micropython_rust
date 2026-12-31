//! Handles to Python objects.

use core::ffi::c_void;
use core::fmt;
use core::ptr::{NonNull, null};

use micropython_sys as sys;

use crate::{Error, FromObject, Python, ToObject};

/// A Python object.
///
/// The object stays alive for as long as this value, wherever the program stores it. The value
/// uses one small block of the MicroPython heap. [`core::mem::forget`] keeps the block and the
/// object until the end of [`Interpreter::run`](crate::Interpreter::run).
///
/// To get a second handle to the same object, call [`Python::object`] with a reference to this one.
///
/// # Formatting
///
/// [`Display`](fmt::Display) gives `str(object)` and [`Debug`](fmt::Debug) gives `repr(object)`.
/// Width and alignment have no effect. If Python raises an exception, the text ends with
/// `<unprintable object>`. The same text appears if [`Host::poll`](crate::Host::poll) stops the
/// script during `__str__` or `__repr__`: the program then gets no [`Error::Abort`].
///
/// The formatter cannot use the interpreter while it receives the text: each operation then gives
/// [`Error::Stack`]. It can only write to the host with [`Python`]. A panic of the formatter stops
/// the process.
pub struct Object<'python> {
    /// The cell belongs to this value.
    cell: NonNull<sys::Cell>,
    python: Python<'python>,
}

impl<'python> Object<'python> {
    /// Take a cell. The result is `None` for a null pointer.
    ///
    /// # Safety
    ///
    /// Nothing else releases the cell.
    pub(crate) unsafe fn from_cell(python: Python<'python>, cell: *mut sys::Cell) -> Option<Self> {
        NonNull::new(cell).map(|cell| Self { cell, python })
    }

    /// The cell, which stays valid for as long as this value.
    pub(crate) fn cell(&self) -> *const sys::Cell {
        self.cell.as_ptr()
    }

    /// Give the cell to the caller, who must release it.
    pub(crate) fn into_cell(self) -> *mut sys::Cell {
        core::mem::ManuallyDrop::new(self).cell.as_ptr()
    }

    pub(crate) fn python(&self) -> Python<'python> {
        self.python
    }

    /// Call the object.
    ///
    /// # Errors
    ///
    /// The conversion of an argument fails, or the call raises an exception.
    pub fn call(
        &self,
        arguments: &[&dyn ToObject<'python>],
    ) -> Result<Object<'python>, Error<'python>> {
        let list = if arguments.is_empty() {
            None
        } else {
            Some(self.python.list(arguments)?)
        };
        let list = list.as_ref().map_or(null(), Object::cell);
        // SAFETY: The object owns its cell. `list` is null or the cell of a list that lives until
        // the end of this function.
        unsafe {
            self.python
                .object_from(|result| sys::micropython_call(self.cell(), list, result))
        }
    }

    /// Read an attribute.
    ///
    /// # Errors
    ///
    /// `AttributeError` if it does not exist. `RuntimeError` if the name has more than 255 bytes or
    /// the interpreter has too many names.
    pub fn attribute(&self, name: &str) -> Result<Object<'python>, Error<'python>> {
        // SAFETY: The object owns its cell, and the name is valid during the call.
        unsafe {
            self.python.object_from(|result| {
                sys::micropython_get_attribute(self.cell(), name.as_ptr(), name.len(), result)
            })
        }
    }

    /// Give `object[key]`.
    ///
    /// # Errors
    ///
    /// `KeyError`, `IndexError` or `TypeError`, for example.
    pub fn item(&self, key: impl ToObject<'python>) -> Result<Object<'python>, Error<'python>> {
        let key = key.to_object(self.python)?;
        // SAFETY: The objects own their cells.
        unsafe {
            self.python
                .object_from(|result| sys::micropython_get_item(self.cell(), key.cell(), result))
        }
    }

    /// Do `object[key] = value`.
    ///
    /// # Errors
    ///
    /// `IndexError` or `TypeError`, for example.
    pub fn set_item(
        &self,
        key: impl ToObject<'python>,
        value: impl ToObject<'python>,
    ) -> Result<(), Error<'python>> {
        let key = key.to_object(self.python)?;
        let value = value.to_object(self.python)?;
        // SAFETY: The objects own their cells.
        unsafe {
            self.python.outcome(|result| {
                sys::micropython_set_item(self.cell(), key.cell(), value.cell(), result)
            })
        }
        .map(drop)
    }

    /// Give `len(object)`.
    ///
    /// # Errors
    ///
    /// `TypeError` if the object has no length.
    pub fn length(&self) -> Result<usize, Error<'python>> {
        let mut length = 0;
        // SAFETY: The object owns its cell, and the place is valid.
        unsafe {
            self.python
                .outcome(|result| sys::micropython_length(self.cell(), &mut length, result))
        }?;
        Ok(length)
    }

    /// Give the items of a list, a tuple, a dictionary (its keys) or another iterable object.
    ///
    /// # Errors
    ///
    /// `TypeError` if the object is not iterable.
    pub fn iterate(&self) -> Result<Items<'python>, Error<'python>> {
        // SAFETY: The object owns its cell.
        let iterator = unsafe {
            self.python
                .object_from(|result| sys::micropython_iterate(self.cell(), result))
        }?;
        Ok(Items {
            iterator: Some(iterator),
        })
    }

    /// Convert the object to a Rust value. See [`FromObject`] for the types.
    ///
    /// # Errors
    ///
    /// `TypeError` for another type of object, and `OverflowError` if the value does not fit.
    pub fn extract<'object, T: FromObject<'object, 'python>>(
        &'object self,
    ) -> Result<T, Error<'python>> {
        T::from_object(self)
    }

    /// The text of a `str` object. `None` for another type, or if the text is not valid UTF-8: a
    /// script can make such a string (`"\ud800"`).
    pub fn as_str(&self) -> Option<&str> {
        core::str::from_utf8(self.data(false)?).ok()
    }

    /// The data of a `bytes` object. `None` for another type.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        self.data(true)
    }

    fn data(&self, bytes: bool) -> Option<&[u8]> {
        let mut length = 0;
        // SAFETY: The object owns its cell.
        let data = unsafe { sys::micropython_string(self.cell(), bytes, &mut length) };
        // SAFETY: The data of a `str` or `bytes` object does not change. It stays valid while the
        // object is alive, and the borrow of this value keeps the object alive.
        (!data.is_null()).then(|| unsafe { slice(data, length) })
    }

    /// The name of the type, for example `int`. The result is `?` if the script gave the type a
    /// name that is not valid UTF-8.
    pub fn type_name(&self) -> &str {
        let mut length = 0;
        // SAFETY: The object owns its cell. The name stays valid until the interpreter stops.
        let name = unsafe { slice(sys::micropython_type_name(self.cell(), &mut length), length) };
        core::str::from_utf8(name).unwrap_or("?")
    }

    /// Write the text of the object. `kind` is one of the `PRINT_*` constants.
    pub(crate) fn print(&self, kind: i32, output: &mut dyn fmt::Write) -> fmt::Result {
        let mut text = Text {
            output,
            character: [0; 4],
            length: 0,
            result: Ok(()),
        };
        // SAFETY: The object owns its cell. `write_text` receives a pointer to `text`, which
        // nothing else uses during the call.
        let outcome = unsafe {
            self.python.outcome(|result| {
                sys::micropython_print(
                    self.cell(),
                    kind,
                    write_text,
                    (&raw mut text).cast(),
                    result,
                )
            })
        };
        text.finish()?;
        if outcome.is_err() {
            output.write_str("<unprintable object>")?;
        }
        Ok(())
    }
}

impl Drop for Object<'_> {
    fn drop(&mut self) {
        // SAFETY: The cell belongs to this value. `micropython_leave` has not run, because
        // `'python` ends before it.
        unsafe { sys::micropython_release(self.cell.as_ptr()) };
    }
}

impl fmt::Display for Object<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.print(sys::PRINT_STRING, formatter)
    }
}

impl fmt::Debug for Object<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.print(sys::PRINT_REPRESENTATION, formatter)
    }
}

/// Iterator over the items of an object. See [`Object::iterate`].
///
/// It ends after the first error.
#[derive(Debug)]
pub struct Items<'python> {
    /// `None` after the end.
    iterator: Option<Object<'python>>,
}

impl<'python> Iterator for Items<'python> {
    type Item = Result<Object<'python>, Error<'python>>;

    fn next(&mut self) -> Option<Self::Item> {
        let iterator = self.iterator.as_ref()?;
        // SAFETY: The object owns its cell.
        let next = unsafe {
            iterator
                .python
                .outcome(|result| sys::micropython_next(iterator.cell(), result))
        }
        .transpose();
        if !matches!(next, Some(Ok(_))) {
            self.iterator = None;
        }
        next
    }
}

/// The bytes at `data`. The C code can give any pointer for an empty text.
///
/// # Safety
///
/// `data` refers to `length` bytes that stay valid and do not change during `'data`.
pub(crate) unsafe fn slice<'data>(data: *const u8, length: usize) -> &'data [u8] {
    if length == 0 {
        &[]
    } else {
        // SAFETY: By the condition above.
        unsafe { core::slice::from_raw_parts(data, length) }
    }
}

/// Makes `str` values from parts of a text that can end in the middle of a character. It writes
/// U+FFFD in the place of bytes that are not valid UTF-8.
struct Text<'output> {
    output: &'output mut dyn fmt::Write,
    /// The first bytes of a character, from the previous part.
    character: [u8; 4],
    length: usize,
    result: fmt::Result,
}

impl Text<'_> {
    fn write(&mut self, mut text: &[u8]) -> fmt::Result {
        while self.length > 0 {
            let Some((&byte, rest)) = text.split_first() else {
                return Ok(());
            };
            self.character[self.length] = byte;
            match core::str::from_utf8(&self.character[..=self.length]) {
                Ok(character) => {
                    self.output.write_str(character)?;
                    self.length = 0;
                    text = rest;
                }
                Err(error) if error.error_len().is_none() => {
                    self.length += 1;
                    text = rest;
                }
                // The byte does not continue the character.
                Err(_) => {
                    self.output.write_char(char::REPLACEMENT_CHARACTER)?;
                    self.length = 0;
                }
            }
        }
        loop {
            let error = match core::str::from_utf8(text) {
                Ok(text) => return self.output.write_str(text),
                Err(error) => error,
            };
            let (valid, rest) = text.split_at(error.valid_up_to());
            self.output
                .write_str(core::str::from_utf8(valid).unwrap_or_default())?;
            let Some(length) = error.error_len() else {
                // The next part can complete this character.
                self.character[..rest.len()].copy_from_slice(rest);
                self.length = rest.len();
                return Ok(());
            };
            self.output.write_char(char::REPLACEMENT_CHARACTER)?;
            text = &rest[length..];
        }
    }

    fn finish(self) -> fmt::Result {
        self.result?;
        if self.length > 0 {
            self.output.write_char(char::REPLACEMENT_CHARACTER)?;
        }
        Ok(())
    }
}

extern "C" fn write_text(context: *mut c_void, data: *const u8, length: usize) -> bool {
    // SAFETY: `print` gives a pointer to a `Text` that nothing else uses during the call. The C
    // code refuses nested calls, so this function does not run again before its end, and nothing
    // frees or changes the text.
    let (text, data) = unsafe { (&mut *context.cast::<Text<'_>>(), slice(data, length)) };
    text.result = text.write(data);
    text.result.is_ok()
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::string::String;

    use super::*;

    /// The parts of a text give the same result as the complete text.
    #[test]
    fn split_characters() {
        let texts: [&[u8]; 6] = [
            "aé€𝄞z".as_bytes(),
            b"\xc3\xc3\xa9",
            b"\xf0\x9d\x84a\xe2\x82",
            b"\xed\xa0\x80\xff",
            b"\xe2\x28\xa1",
            b"",
        ];
        for text in texts {
            for first in 0..=text.len() {
                for second in first..=text.len() {
                    let mut output = String::new();
                    let mut parts = Text {
                        output: &mut output,
                        character: [0; 4],
                        length: 0,
                        result: Ok(()),
                    };
                    for part in [&text[..first], &text[first..second], &text[second..]] {
                        parts.write(part).unwrap();
                    }
                    parts.finish().unwrap();
                    assert_eq!(output, String::from_utf8_lossy(text), "{first} {second}");
                }
            }
        }
    }
}
