//! The functions that the program supplies.

use core::ffi::c_void;
use core::ops::ControlFlow;

use micropython_sys as sys;

use crate::module::{call, lookup};
use crate::object::slice;

/// What a path refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathKind {
    /// Nothing.
    Missing,
    /// A directory.
    Directory,
    /// A file.
    File,
}

/// The number of an operating system error, as in the attribute `errno` of `OSError`.
///
/// MicroPython uses the numbers of Linux. A number that is not positive becomes
/// [`ErrorNumber::INPUT_OUTPUT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ErrorNumber(pub i32);

impl ErrorNumber {
    /// `ENOENT`: no such file or directory.
    pub const NOT_FOUND: Self = Self(2);
    /// `EIO`: input or output error.
    pub const INPUT_OUTPUT: Self = Self(5);

    /// The negative number that the C code expects.
    fn negative(self) -> i32 {
        if self.0 > 0 {
            -self.0
        } else {
            -Self::INPUT_OUTPUT.0
        }
    }
}

/// The connection of the interpreter to its environment.
///
/// Only [`write`](Host::write) is required. Each other function has a default.
///
/// Each function can suspend the program, for example to run other tasks: the interpreter holds no
/// lock during a call. A function of this trait cannot use the interpreter: it gets no
/// [`Python`](crate::Python) token, and [`Interpreter::run`](crate::Interpreter::run) borrows the
/// interpreter. If it finds a token in another place, each operation gives
/// [`Error::Stack`](crate::Error::Stack).
///
/// A panic in a function of this trait stops the process. The same is true for each other unwinding
/// of the stack, for example when the program drops a coroutine on which the interpreter is
/// suspended. Let the script come to its end: give [`ControlFlow::Break`] in [`poll`](Host::poll).
pub trait Host {
    /// Write the output of the script. The text can end in the middle of a UTF-8 character.
    ///
    /// One `print` makes many calls with small texts: one for each part of a list, for example. If a
    /// call is slow, collect the text. Send it at each newline, when the buffer is full, before
    /// [`read_input`](Host::read_input) and [`sleep`](Host::sleep) wait, and after
    /// [`Interpreter::run`](crate::Interpreter::run).
    fn write(&mut self, text: &[u8]);

    /// Give the next byte of the input, for the function `input()`. `None` is the end of the input.
    ///
    /// A line ends with `\n`, `\r` or `\r\n`. The line that the script gets does not contain them.
    ///
    /// The default gives `None`.
    fn read_input(&mut self) -> Option<u8> {
        None
    }

    /// Tell what `path` refers to, for `import`.
    ///
    /// The default gives [`PathKind::Missing`].
    fn path_kind(&mut self, path: &str) -> PathKind {
        let _ = path;
        PathKind::Missing
    }

    /// Open a file, to read it from its start. At most one file is open.
    ///
    /// The host owns the open file. If the program loses the interpreter while a file is open, the
    /// host can still close it.
    ///
    /// The default gives [`ErrorNumber::NOT_FOUND`].
    fn open(&mut self, path: &str) -> Result<(), ErrorNumber> {
        let _ = path;
        Err(ErrorNumber::NOT_FOUND)
    }

    /// Read the next bytes of the open file. The result is their number, and 0 at the end of the
    /// file.
    ///
    /// The default gives [`ErrorNumber::INPUT_OUTPUT`].
    fn read(&mut self, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let _ = buffer;
        Err(ErrorNumber::INPUT_OUTPUT)
    }

    /// Close the open file.
    ///
    /// The default does nothing.
    fn close(&mut self) {}

    /// Give the microseconds of a clock that never goes back, for the module `time`. The clock must
    /// also run during [`sleep`](Host::sleep). If it moves in long steps, `time.sleep` can end up to
    /// one step early.
    ///
    /// The default gives 0.
    fn monotonic(&mut self) -> u64 {
        0
    }

    /// Give the number of seconds since 1 January 1970, for `time.time()`. `None` raises `OSError`.
    ///
    /// The default gives `None`.
    fn wall_clock(&mut self) -> Option<u64> {
        None
    }

    /// Wait. The interpreter divides a long sleep into calls of at most 10 milliseconds, and calls
    /// [`poll`](Host::poll) after each of them. It measures the time with
    /// [`monotonic`](Host::monotonic), so a call can return late or early. Until this clock moves,
    /// the interpreter counts the requested time.
    ///
    /// The default returns immediately.
    fn sleep(&mut self, microseconds: u32) {
        let _ = microseconds;
    }

    /// The interpreter calls this function often. See
    /// [`Limits::poll_interval`](crate::Limits::poll_interval).
    ///
    /// [`ControlFlow::Break`] stops the script: it ends with
    /// [`Error::Abort`](crate::Error::Abort), and it cannot catch this.
    ///
    /// The default continues.
    fn poll(&mut self) -> ControlFlow<()> {
        ControlFlow::Continue(())
    }
}

/// The functions that the C code calls. A panic cannot leave an `extern "C"` function: it stops the
/// process.
pub(crate) static FUNCTIONS: sys::Functions = sys::Functions {
    write,
    read_input,
    path_kind,
    open,
    read,
    close,
    monotonic,
    wall_clock,
    sleep,
    poll,
    call,
    lookup,
};

/// # Safety
///
/// `pointer` is the pointer that `run` gave to `micropython_enter`. Do not use the result after
/// the call that received the pointer.
unsafe fn host<'call>(pointer: *mut c_void) -> &'call mut (dyn Host + 'call) {
    // SAFETY: The pointer refers to the variable `host` of `run`, which stays until
    // `micropython_leave`. During a host function, the C code refuses each call that could run a
    // script, and `micropython_write_output` (`running` in `state.h`). It therefore calls no other
    // host function, and this is the only reference.
    unsafe { &mut **pointer.cast::<&mut dyn Host>() }
}

/// The path, if it is UTF-8. A script can ask for a name that is not.
///
/// # Safety
///
/// `data` refers to `length` bytes that stay valid during `'call`.
unsafe fn path_text<'call>(data: *const u8, length: usize) -> Option<&'call str> {
    // SAFETY: By the condition above.
    core::str::from_utf8(unsafe { slice(data, length) }).ok()
}

extern "C" fn write(pointer: *mut c_void, text: *const u8, length: usize) {
    // SAFETY: The C code gives the pointer of `run`. The text is valid during the call, because the
    // C code refuses each call that could free it.
    let (host, text) = unsafe { (host(pointer), slice(text, length)) };
    host.write(text);
}

extern "C" fn read_input(pointer: *mut c_void) -> i32 {
    // SAFETY: The C code gives the pointer of `run`.
    unsafe { host(pointer) }.read_input().map_or(-1, i32::from)
}

extern "C" fn path_kind(pointer: *mut c_void, path: *const u8, length: usize) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and a path that is valid during the call.
    let (host, path) = unsafe { (host(pointer), path_text(path, length)) };
    match path.map_or(PathKind::Missing, |path| host.path_kind(path)) {
        PathKind::Missing => sys::PATH_MISSING,
        PathKind::Directory => sys::PATH_DIRECTORY,
        PathKind::File => sys::PATH_FILE,
    }
}

extern "C" fn open(pointer: *mut c_void, path: *const u8, length: usize) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and a path that is valid during the call.
    let (host, path) = unsafe { (host(pointer), path_text(path, length)) };
    match path.map_or(Err(ErrorNumber::NOT_FOUND), |path| host.open(path)) {
        Ok(()) => 0,
        Err(number) => number.negative(),
    }
}

extern "C" fn read(pointer: *mut c_void, buffer: *mut u8, length: usize) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and an initialized buffer that nothing else
    // uses during the call.
    let (host, buffer) = unsafe {
        (
            host(pointer),
            core::slice::from_raw_parts_mut(buffer, length),
        )
    };
    // The C code refuses a number that is larger than the buffer.
    host.read(buffer)
        .map_or_else(ErrorNumber::negative, |count| {
            i32::try_from(count).unwrap_or(ErrorNumber::INPUT_OUTPUT.negative())
        })
}

extern "C" fn close(pointer: *mut c_void) {
    // SAFETY: The C code gives the pointer of `run`.
    unsafe { host(pointer) }.close();
}

extern "C" fn monotonic(pointer: *mut c_void) -> u64 {
    // SAFETY: The C code gives the pointer of `run`.
    unsafe { host(pointer) }.monotonic()
}

extern "C" fn wall_clock(pointer: *mut c_void) -> i64 {
    // SAFETY: The C code gives the pointer of `run`.
    let seconds = unsafe { host(pointer) }.wall_clock();
    seconds.map_or(-1, |seconds| i64::try_from(seconds).unwrap_or(-1))
}

extern "C" fn sleep(pointer: *mut c_void, microseconds: u32) {
    // SAFETY: The C code gives the pointer of `run`.
    unsafe { host(pointer) }.sleep(microseconds);
}

extern "C" fn poll(pointer: *mut c_void) -> bool {
    // SAFETY: The C code gives the pointer of `run`.
    unsafe { host(pointer) }.poll().is_break()
}
