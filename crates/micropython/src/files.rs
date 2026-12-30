//! The files that the program gives to its scripts.

use core::ffi::c_void;

use micropython_sys as sys;

use crate::host::{ErrorNumber, host};
use crate::object::slice;

/// The files of a [`Host`](crate::Host), which gives them in [`Host::files`](crate::Host::files).
///
/// The interpreter uses them for `import` and for
/// [`Python::run_file`](crate::Python::run_file).
///
/// **Waiting.** A function that would wait gives [`ErrorNumber::NOT_READY`]. The interpreter then
/// calls [`Host::poll`](crate::Host::poll), and calls the function again with the same arguments. To
/// save power, a function can first wait for a short time.
///
/// **Errors.** An error of [`open`](Files::open) or [`read`](Files::read) raises `OSError` with its
/// number.
///
/// **Paths.** The interpreter does not check a path and does not simplify it. A script can cause an
/// absolute path or a path with `..`. If you do not trust the script, check the path.
///
/// **Closing.** An open file belongs to one call of [`Interpreter::run`](crate::Interpreter::run).
/// When this function returns, close all files that are still open. After a stop or an error, the
/// interpreter calls [`close`](Files::close) one time only, also if the result is
/// [`ErrorNumber::NOT_READY`].
///
/// The rules of [`Host`](crate::Host) for a call of the interpreter and for a panic are also the
/// rules of this trait.
pub trait Files {
    /// Tell what `path` refers to. If there is nothing, give [`ErrorNumber::NOT_FOUND`].
    ///
    /// `import` uses only [`Status::kind`]. It continues its search after each error.
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber>;

    /// Open a file, and give a number for it. The next functions receive this number.
    fn open(&mut self, path: &str, mode: OpenMode) -> Result<FileNumber, ErrorNumber>;

    /// Read the next bytes of the file. The result is their number, and 0 at the end of the file. A
    /// number that is larger than the length of `buffer` raises `OSError`.
    fn read(&mut self, file: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber>;

    /// Close the file. After this call, [`open`](Files::open) can give its number again. `import`
    /// ignores an error.
    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber>;
}

/// The number of an open file. The program selects it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileNumber(pub u32);

/// What a path refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    /// A directory.
    Directory,
    /// A file.
    File,
}

/// The properties of a file or a directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// A file or a directory.
    pub kind: PathKind,
    /// The number of bytes of a file.
    pub size: u64,
    /// The time of the last change, in seconds since 1 January 1970. `None`: the time is not known.
    pub modified: Option<u64>,
}

/// How [`Files::open`] opens a file. At this time, the interpreter only reads files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenMode(u32);

impl OpenMode {
    /// Read a file that exists, from its start.
    pub const READ: Self = Self(sys::OPEN_READ);
}

/// The path, if it is UTF-8. A script can ask for a name that is not.
///
/// # Safety
///
/// `data` refers to `length` bytes that stay valid during `'call`.
unsafe fn path_text<'call>(data: *const u8, length: usize) -> Result<&'call str, ErrorNumber> {
    // SAFETY: By the condition above.
    core::str::from_utf8(unsafe { slice(data, length) }).map_err(|_| ErrorNumber::NOT_FOUND)
}

/// # Safety
///
/// The conditions are those of [`host`].
unsafe fn files<'call>(
    pointer: *mut c_void,
) -> Result<&'call mut (dyn Files + 'call), ErrorNumber> {
    // SAFETY: By the condition above.
    unsafe { host(pointer) }
        .files()
        .ok_or(ErrorNumber::NOT_SUPPORTED)
}

fn number(result: Result<i32, ErrorNumber>) -> i32 {
    result.unwrap_or_else(ErrorNumber::negative)
}

pub(crate) extern "C" fn path_kind(pointer: *mut c_void, path: *const u8, length: usize) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and a path that is valid during the call.
    let (files, path) = unsafe { (files(pointer), path_text(path, length)) };
    number(files.and_then(|files| {
        Ok(match files.status(path?)?.kind {
            PathKind::Directory => sys::PATH_DIRECTORY,
            PathKind::File => sys::PATH_FILE,
        })
    }))
}

pub(crate) extern "C" fn open(
    pointer: *mut c_void,
    path: *const u8,
    length: usize,
    mode: u32,
    file: *mut u32,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and a path that is valid during the call.
    let (files, path) = unsafe { (files(pointer), path_text(path, length)) };
    number(files.and_then(|files| {
        let opened = files.open(path?, OpenMode(mode))?;
        // SAFETY: The C code gives a valid place for the number.
        unsafe { *file = opened.0 };
        Ok(0)
    }))
}

pub(crate) extern "C" fn read(
    pointer: *mut c_void,
    file: u32,
    buffer: *mut u8,
    length: usize,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and an initialized buffer that nothing else
    // uses during the call.
    let (files, buffer) = unsafe {
        (
            files(pointer),
            core::slice::from_raw_parts_mut(buffer, length),
        )
    };
    number(files.and_then(|files| {
        // The C code refuses a number that is larger than the buffer.
        let count = files.read(FileNumber(file), buffer)?;
        i32::try_from(count).map_err(|_| ErrorNumber::INPUT_OUTPUT)
    }))
}

pub(crate) extern "C" fn close(pointer: *mut c_void, file: u32) -> i32 {
    // SAFETY: The C code gives the pointer of `run`.
    let files = unsafe { files(pointer) };
    number(files.and_then(|files| files.close(FileNumber(file)).map(|()| 0)))
}
