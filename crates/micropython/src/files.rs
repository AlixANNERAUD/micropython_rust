//! The files that the program gives to its scripts.

use core::ffi::c_void;

use micropython_sys as sys;

use crate::host::{ErrorNumber, host};
use crate::object::slice;

/// The files of a [`Host`](crate::Host), which gives them in [`Host::files`](crate::Host::files).
///
/// The interpreter uses them for `import`, for [`Python::run_file`](crate::Python::run_file), and, with
/// the feature `files`, for the function `open` and the module `os` of a script. `import` opens one file at
/// a time, and only to read it. A script can open many files.
///
/// Four functions are required. The defaults of the others are correct for files that cannot change.
///
/// **Waiting.** A function that would wait gives [`ErrorNumber::NOT_READY`]. The interpreter then
/// calls [`Host::poll`](crate::Host::poll), and calls the function again with the same arguments. To
/// save power, a function can first wait for a short time.
///
/// **Errors.** An error raises `OSError` with its number. Only [`status`](Files::status) and
/// [`close`](Files::close) have an exception to this rule, for `import`.
///
/// **Paths.** The interpreter does not check a path and does not simplify it. A script can cause an
/// absolute path or a path with `..`. If you do not trust the script, check the path.
///
/// **Closing.** An open file belongs to one call of [`Interpreter::run`](crate::Interpreter::run).
/// When this function returns, close all files and directories that are still open: a script can
/// forget to close a file, and a stop closes no file of a script. A file object of a script does not
/// work in the next call of `run`, and does not call this trait. If a stop ends an `import`,
/// `os.listdir` or `os.ilistdir`, or an error ends an `import`, the interpreter calls
/// [`close`](Files::close) one time only, also if the result is [`ErrorNumber::NOT_READY`].
///
/// **Modes.** The interpreter calls [`read`](Files::read) only if [`OpenMode::read`] is true, and
/// [`write`](Files::write) only if [`OpenMode::write`] is true.
///
/// The rules of [`Host`](crate::Host) for a call of the interpreter and for a panic are also the
/// rules of this trait.
pub trait Files {
    /// Tell what `path` refers to. If there is nothing, give [`ErrorNumber::NOT_FOUND`].
    ///
    /// `import` uses only [`Status::kind`]. It continues its search after each error. `os.stat` of a
    /// script gives all of it.
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber>;

    /// Open a file, and give a number for it. The next functions receive this number.
    ///
    /// The position starts at 0, or at the end of the file if [`OpenMode::append`] is true.
    ///
    /// If your files cannot change, give [`ErrorNumber::READ_ONLY`] when [`OpenMode::write`] is true.
    fn open(&mut self, path: &str, mode: OpenMode) -> Result<FileNumber, ErrorNumber>;

    /// Read the next bytes of the file. The result is their number, and 0 at the end of the file. A
    /// number that is larger than the length of `buffer` raises `OSError`.
    ///
    /// `readline` and a `for` loop of a script ask for one byte in each call. If a call is slow, keep a
    /// block of the file in memory.
    fn read(&mut self, file: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber>;

    /// Close the file. After this call, [`open`](Files::open) can give its number again. `import`
    /// ignores an error.
    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber>;

    /// Write `data` at the position in the file, or at its end if [`OpenMode::append`] is true. The
    /// result is the number of bytes that you wrote. If it is less than the length of `data`, the
    /// interpreter calls this function again for the other bytes. 0 raises `OSError`.
    ///
    /// The default gives [`ErrorNumber::READ_ONLY`].
    fn write(&mut self, file: FileNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        let _ = (file, data);
        Err(ErrorNumber::READ_ONLY)
    }

    /// Move the position in the file, and give the new position from the start of the file. A script
    /// also uses this function to read the position, with `SeekFrom::Current(0)`.
    ///
    /// The default gives [`ErrorNumber::NOT_SUPPORTED`].
    fn seek(&mut self, file: FileNumber, position: SeekFrom) -> Result<u64, ErrorNumber> {
        let _ = (file, position);
        Err(ErrorNumber::NOT_SUPPORTED)
    }

    /// Send the data that you did not write yet to its destination.
    ///
    /// The default does nothing.
    fn flush(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        let _ = file;
        Ok(())
    }

    /// Open a directory to read its entries, for `os.listdir` and `os.ilistdir`. Give a number for it,
    /// which [`next_entry`](Files::next_entry) and then [`close`](Files::close) receive. The interpreter
    /// reads all entries and closes the directory before the function of the script returns.
    ///
    /// A script can have open files at this time, and `close` receives both kinds of numbers. Give a
    /// number that no open file has.
    ///
    /// The default gives [`ErrorNumber::NOT_SUPPORTED`].
    fn open_directory(&mut self, path: &str) -> Result<FileNumber, ErrorNumber> {
        let _ = path;
        Err(ErrorNumber::NOT_SUPPORTED)
    }

    /// Write the name of the next entry of the directory to `name`, and give the length of the name and
    /// the kind of the entry. `None` is the end. Do not give `.` and `..`.
    ///
    /// A name must be UTF-8 and not empty. `name` has 256 bytes. For a longer name, give an error, such as
    /// 36 (`ENAMETOOLONG`): a length that is larger than `name` raises `OSError`.
    ///
    /// The default gives [`ErrorNumber::NOT_SUPPORTED`].
    fn next_entry(
        &mut self,
        directory: FileNumber,
        name: &mut [u8],
    ) -> Result<Option<(usize, PathKind)>, ErrorNumber> {
        let _ = (directory, name);
        Err(ErrorNumber::NOT_SUPPORTED)
    }

    /// Make a directory, for `os.mkdir`.
    ///
    /// The default gives [`ErrorNumber::READ_ONLY`].
    fn create_directory(&mut self, path: &str) -> Result<(), ErrorNumber> {
        let _ = path;
        Err(ErrorNumber::READ_ONLY)
    }

    /// Remove a file, for `os.remove`. For a directory, give an error.
    ///
    /// The default gives [`ErrorNumber::READ_ONLY`].
    fn remove_file(&mut self, path: &str) -> Result<(), ErrorNumber> {
        let _ = path;
        Err(ErrorNumber::READ_ONLY)
    }

    /// Remove an empty directory, for `os.rmdir`.
    ///
    /// The default gives [`ErrorNumber::READ_ONLY`].
    fn remove_directory(&mut self, path: &str) -> Result<(), ErrorNumber> {
        let _ = path;
        Err(ErrorNumber::READ_ONLY)
    }

    /// Give a file or a directory a new path, for `os.rename`. Your program selects what occurs if `to`
    /// exists.
    ///
    /// The default gives [`ErrorNumber::READ_ONLY`].
    fn rename(&mut self, from: &str, to: &str) -> Result<(), ErrorNumber> {
        let _ = (from, to);
        Err(ErrorNumber::READ_ONLY)
    }
}

/// The number of an open file or directory. The program selects it.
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

/// A new position in a file, for [`Files::seek`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekFrom {
    /// The number of bytes from the start of the file.
    Start(u64),
    /// The number of bytes from the end of the file.
    End(i64),
    /// The number of bytes from the present position.
    Current(i64),
}

/// How [`Files::open`] opens a file. The functions have the names and the meanings of
/// `std::fs::OpenOptions`.
///
/// | Mode of `open` in a script | Functions that give true |
/// | --- | --- |
/// | `r` | `read` |
/// | `w` | `write`, `create`, `truncate` |
/// | `a` | `write`, `create`, `append` |
/// | `x` | `write`, `create`, `create_new` |
/// | One of them with `+` | Also `read` and `write` |
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpenMode(u32);

impl OpenMode {
    /// Read a file that exists, from its start.
    pub const READ: Self = Self(sys::OPEN_READ);

    fn has(self, bit: u32) -> bool {
        self.0 & bit != 0
    }

    /// The script can read the file.
    pub fn read(self) -> bool {
        self.has(sys::OPEN_READ)
    }

    /// The script can write to the file.
    pub fn write(self) -> bool {
        self.has(sys::OPEN_WRITE)
    }

    /// Each write goes to the end of the file.
    pub fn append(self) -> bool {
        self.has(sys::OPEN_APPEND)
    }

    /// Make the file if it does not exist.
    pub fn create(self) -> bool {
        self.has(sys::OPEN_CREATE)
    }

    /// The file must not exist. If it exists, give the error 17 (`EEXIST`).
    pub fn create_new(self) -> bool {
        self.has(sys::OPEN_CREATE_NEW)
    }

    /// Remove the content of the file.
    pub fn truncate(self) -> bool {
        self.has(sys::OPEN_TRUNCATE)
    }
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

fn kind_number(kind: PathKind) -> i32 {
    match kind {
        PathKind::Directory => sys::PATH_DIRECTORY,
        PathKind::File => sys::PATH_FILE,
    }
}

pub(crate) extern "C" fn status(
    pointer: *mut c_void,
    path: *const u8,
    length: usize,
    status: *mut sys::Status,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and a path that is valid during the call.
    let (files, path) = unsafe { (files(pointer), path_text(path, length)) };
    number(files.and_then(|files| {
        let found = files.status(path?)?;
        // SAFETY: The C code gives a valid and initialized place for the status.
        let status = unsafe { &mut *status };
        status.kind = kind_number(found.kind);
        // `import` reads only the kind. Without `files`, the rest would cost flash.
        cfg!(feature = "files").then(|| {
            status.size = found.size;
            let modified = found.modified.and_then(|time| i64::try_from(time).ok());
            status.modified = modified.unwrap_or(-1);
        });
        Ok(0)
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

/// As `files`. Without the feature `files`, only a program that turns it on for `micropython-sys` alone
/// can call the functions below. They are then empty, to save flash.
///
/// # Safety
///
/// As for `files`.
unsafe fn script_files<'call>(
    pointer: *mut c_void,
) -> Result<&'call mut (dyn Files + 'call), ErrorNumber> {
    let pointer = cfg!(feature = "files").then_some(pointer);
    // SAFETY: The caller fulfils the condition.
    unsafe { files(pointer.ok_or(ErrorNumber::NOT_SUPPORTED)?) }
}

pub(crate) extern "C" fn write_file(
    pointer: *mut c_void,
    file: u32,
    data: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and data that is valid during the call.
    let (files, data) = unsafe { (script_files(pointer), slice(data, length)) };
    number(files.and_then(|files| {
        // The C code refuses a number that is larger than the length.
        let count = files.write(FileNumber(file), data)?;
        i32::try_from(count).map_err(|_| ErrorNumber::INPUT_OUTPUT)
    }))
}

pub(crate) extern "C" fn seek(
    pointer: *mut c_void,
    file: u32,
    offset: i64,
    origin: i32,
    position: *mut u64,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`.
    let files = unsafe { script_files(pointer) };
    number(files.and_then(|files| {
        let target = match origin {
            // The C code refuses a negative number here.
            0 => SeekFrom::Start(offset as u64),
            1 => SeekFrom::Current(offset),
            _ => SeekFrom::End(offset),
        };
        let reached = files.seek(FileNumber(file), target)?;
        // SAFETY: The C code gives a valid place for the position.
        unsafe { *position = reached };
        Ok(0)
    }))
}

pub(crate) extern "C" fn flush(pointer: *mut c_void, file: u32) -> i32 {
    // SAFETY: The C code gives the pointer of `run`.
    let files = unsafe { script_files(pointer) };
    number(files.and_then(|files| files.flush(FileNumber(file)).map(|()| 0)))
}

pub(crate) extern "C" fn open_directory(
    pointer: *mut c_void,
    path: *const u8,
    length: usize,
    directory: *mut u32,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`.
    let files = unsafe { script_files(pointer) };
    number(files.and_then(|files| {
        // Read the path here: without the feature, the UTF-8 check would cost flash.
        // SAFETY: The C code gives a path that is valid during the call.
        let opened = files.open_directory(unsafe { path_text(path, length) }?)?;
        // SAFETY: The C code gives a valid place for the number.
        unsafe { *directory = opened.0 };
        Ok(0)
    }))
}

pub(crate) extern "C" fn next_entry(
    pointer: *mut c_void,
    directory: u32,
    name: *mut u8,
    length: usize,
    kind: *mut i32,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and an initialized buffer that nothing else
    // uses during the call.
    let (files, name) = unsafe {
        (
            script_files(pointer),
            core::slice::from_raw_parts_mut(name, length),
        )
    };
    number(files.and_then(|files| {
        let Some((count, found)) = files.next_entry(FileNumber(directory), name)? else {
            return Ok(0);
        };
        // 0 is the end for the C code, which refuses a number that is larger than the buffer.
        let count = i32::try_from(count).ok().filter(|&count| count > 0);
        let count = count.ok_or(ErrorNumber::INPUT_OUTPUT)?;
        // SAFETY: The C code gives a valid place for the kind.
        unsafe { *kind = kind_number(found) };
        Ok(count)
    }))
}

/// Call a function that changes what one path refers to.
///
/// # Safety
///
/// The conditions are those of `script_files` and `path_text`.
unsafe fn change(
    pointer: *mut c_void,
    path: *const u8,
    length: usize,
    function: impl FnOnce(&mut dyn Files, &str) -> Result<(), ErrorNumber>,
) -> i32 {
    // SAFETY: The caller fulfils the conditions.
    let files = unsafe { script_files(pointer) };
    number(files.and_then(|files| {
        // SAFETY: The caller fulfils the conditions. `open_directory` has the reason for the place.
        function(files, unsafe { path_text(path, length) }?).map(|()| 0)
    }))
}

pub(crate) extern "C" fn create_directory(
    pointer: *mut c_void,
    path: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and a path that is valid during the call.
    unsafe {
        change(pointer, path, length, |files, path| {
            files.create_directory(path)
        })
    }
}

pub(crate) extern "C" fn remove_file(pointer: *mut c_void, path: *const u8, length: usize) -> i32 {
    // SAFETY: As in `create_directory`.
    unsafe { change(pointer, path, length, |files, path| files.remove_file(path)) }
}

pub(crate) extern "C" fn remove_directory(
    pointer: *mut c_void,
    path: *const u8,
    length: usize,
) -> i32 {
    // SAFETY: As in `create_directory`.
    unsafe {
        change(pointer, path, length, |files, path| {
            files.remove_directory(path)
        })
    }
}

pub(crate) extern "C" fn rename(
    pointer: *mut c_void,
    from: *const u8,
    from_length: usize,
    to: *const u8,
    to_length: usize,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`.
    let files = unsafe { script_files(pointer) };
    number(files.and_then(|files| {
        // SAFETY: The C code gives paths that are valid during the call.
        let (from, to) = unsafe { (path_text(from, from_length), path_text(to, to_length)) };
        files.rename(from?, to?).map(|()| 0)
    }))
}
