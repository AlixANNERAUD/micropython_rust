//! The functions that the program supplies.

use core::ffi::c_void;

use micropython_sys as sys;

use crate::files::{Files, close, open, read, status};
use crate::files::{change_path, next_entry, open_directory};
use crate::files::{flush, seek, write_file};
use crate::module::{ModuleSource, call, lookup};
use crate::object::slice;
use crate::sockets::{Sockets, socket};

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
    /// `EAGAIN`: the operation would wait. The interpreter calls [`Host::poll`], then it calls the
    /// function again. A script gets this error only from a socket that does not block: see
    /// [`Sockets`].
    pub const NOT_READY: Self = Self(11);
    /// `EROFS`: the files cannot change.
    pub const READ_ONLY: Self = Self(30);
    /// `EOPNOTSUPP`: the program does not have this operation.
    pub const NOT_SUPPORTED: Self = Self(95);

    /// The negative number that the C code expects.
    pub(crate) fn negative(self) -> i32 {
        if self.0 > 0 {
            -self.0
        } else {
            -Self::INPUT_OUTPUT.0
        }
    }
}

/// What the interpreter does after a call of [`Host::poll`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// The script continues.
    Continue,
    /// Raise `KeyboardInterrupt` in the script, as Control+C does. The script can catch it. If nothing
    /// catches it, the operation gives [`Error::Exception`](crate::Error::Exception) with a traceback.
    ///
    /// The exception comes when a loop starts its next turn, at the next start of a function, or in a
    /// sleep, an `input()`, or an operation on a file, a socket or `random` that waits. `os.listdir` and
    /// `os.ilistdir` can also raise it when they do not wait. If the operation of Rust that started the
    /// script ends first, the interrupt has no effect. While the interpreter reads the file of an
    /// `import`, only `Stop` ends the script.
    ///
    /// Each `finally` block that is active, and each `__exit__` and `__aexit__`, then runs. An interrupt
    /// can also come during such a clean-up, and it then skips the rest of it. This occurs if the
    /// clean-up contains one of the places above, for example a loop or a call of a Python function. The
    /// start of a function with the name `__exit__` or `__aexit__` is not such a place. The wrapper of a
    /// decorator, a `lambda` and `__exit__ = release` have another name.
    ///
    /// All interrupts use one exception object. A second interrupt changes the traceback of an earlier
    /// `KeyboardInterrupt` that the program still holds as an [`Error`](crate::Error).
    Interrupt,
    /// Stop the script. It ends with [`Error::Abort`](crate::Error::Abort). It cannot catch this, and
    /// its `finally` blocks do not run.
    Stop,
}

/// The result of [`Host::read_input`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// The next byte.
    Byte(u8),
    /// The end of the input. `input()` gives the line before it, or raises `EOFError`.
    End,
    /// No byte is there yet. The interpreter calls [`Host::poll`], then it calls
    /// [`Host::read_input`] again.
    NotReady,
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
/// suspended. Let the script come to its end: give [`Control::Stop`] in [`poll`](Host::poll).
pub trait Host {
    /// Write the output of the script. The text can end in the middle of a UTF-8 character.
    ///
    /// One `print` makes many calls with small texts: one for each part of a list, for example. If a
    /// call is slow, collect the text. Send it at each newline, when the buffer is full, before
    /// [`read_input`](Host::read_input) and [`sleep`](Host::sleep) wait, and after
    /// [`Interpreter::run`](crate::Interpreter::run).
    fn write(&mut self, text: &[u8]);

    /// Give the next byte of the input, for the function `input()`.
    ///
    /// A line ends with `\n`, `\r` or `\r\n`. The line that the script gets does not contain them.
    ///
    /// If no byte is there, wait for a short time, then give [`Input::NotReady`]. A function that
    /// waits for the byte itself prevents each call of [`poll`](Host::poll), and thus also a stop.
    ///
    /// The default gives [`Input::End`].
    fn read_input(&mut self) -> Input {
        Input::End
    }

    /// Give the files that a script can use. The interpreter calls this function before each use of a
    /// file.
    ///
    /// The default gives `None`. Each operation on a file then raises `OSError`, and `import` finds no
    /// file.
    fn files(&mut self) -> Option<&mut dyn Files> {
        None
    }

    /// Give the network that a script can use (feature `socket`). The interpreter calls this function
    /// before each operation on a socket.
    ///
    /// The default gives `None`. Each operation then raises `OSError`.
    fn sockets(&mut self) -> Option<&mut dyn Sockets> {
        None
    }

    /// Give a module at the `import` of a name that is not loaded (feature `dynamic-modules`).
    /// Without the feature, the interpreter does not call this function. The order of the search is:
    /// the loaded modules, the built-in modules, the modules of `asyncio` with the feature `asyncio`,
    /// this function, then the files. `None`: the interpreter looks for a file, and raises
    /// `ImportError` if there is none. It calls the function again at the next `import` of the name.
    /// With an empty `sys.path`, it also calls it for a name that a file already loaded.
    ///
    /// The module gets the name that the script asks for, so [`Module::name`](crate::Module::name)
    /// has no effect. It stays loaded while the interpreter exists.
    ///
    /// The function gets no name with a dot. For `import a.b`, it gets `a` with the feature `import`
    /// and nothing without it, and the script gets `ImportError`. Exception: with the feature
    /// `import`, a table with the entry `__path__` (the name of a directory) loads its submodules from
    /// the files of that directory.
    ///
    /// A script chooses the name: it can hold `/` or another character, so check it before you make a
    /// path of it. The interpreter does not call this function for a name that is not UTF-8.
    ///
    /// The default gives `None`.
    fn module(&mut self, name: &str) -> Option<ModuleSource> {
        let _ = name;
        None
    }

    /// Give the microseconds of a clock that never goes back, for the module `time` and for the
    /// timeout of a socket. The clock must also run during [`sleep`](Host::sleep). If it moves in
    /// long steps, `time.sleep` can end up to one step early.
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

    /// Wait. The interpreter divides a long sleep into calls of at most
    /// [`Limits::sleep_interval`](crate::Limits::sleep_interval) microseconds (10 milliseconds by
    /// default), and calls [`poll`](Host::poll) after each of them. It measures the time with
    /// [`monotonic`](Host::monotonic), so a call can return late or early. Until this clock moves,
    /// the interpreter counts the requested time.
    ///
    /// A host that selects a long interval must wake for a stop and return early. It then needs a
    /// clock that moves. Without a clock, an early return makes the sleep shorter, because the
    /// requested time counts.
    ///
    /// The default returns immediately.
    fn sleep(&mut self, microseconds: u32) {
        let _ = microseconds;
    }

    /// Fill `buffer` with random bytes, for `os.urandom` and for the seed of the module `random`
    /// (feature `random`). The module asks for 4 bytes at its first use in each interpreter, and at
    /// each `random.seed()` without a number. The generator of the module is not for cryptography.
    ///
    /// [`ErrorNumber::NOT_READY`] has the same effect as for [`Files`]: the interpreter calls
    /// [`poll`](Host::poll), then this function again if no interrupt or stop came. Another error raises
    /// `OSError` in the script.
    ///
    /// The default gives [`ErrorNumber::NOT_SUPPORTED`]. A script can still call `random.seed` with a
    /// number.
    fn random(&mut self, buffer: &mut [u8]) -> Result<(), ErrorNumber> {
        let _ = buffer;
        Err(ErrorNumber::NOT_SUPPORTED)
    }

    /// Give the value of an environment variable, for `os.getenv` (feature `environment`). `None`:
    /// there is no variable with this name, and `os.getenv` gives its default value. The interpreter
    /// copies the value immediately. It does not call this function for a name that is not UTF-8.
    ///
    /// The default gives `None`.
    fn environment_variable(&mut self, name: &str) -> Option<&str> {
        let _ = name;
        None
    }

    /// The interpreter calls this function often. See
    /// [`Limits::poll_interval`](crate::Limits::poll_interval).
    ///
    /// The result can stop the script, or raise `KeyboardInterrupt` in it: see [`Control`].
    ///
    /// The default gives [`Control::Continue`].
    fn poll(&mut self) -> Control {
        Control::Continue
    }
}

/// The functions that the C code calls. A panic cannot leave an `extern "C"` function: it stops the
/// process.
pub(crate) static FUNCTIONS: sys::Functions = sys::Functions {
    write,
    read_input,
    status,
    open,
    read,
    close,
    write_file,
    seek,
    flush,
    open_directory,
    next_entry,
    change_path,
    monotonic,
    wall_clock,
    sleep,
    poll,
    call,
    lookup,
    random,
    environment_variable,
    module,
    socket,
};

/// # Safety
///
/// `pointer` is the pointer that `run` gave to `micropython_enter`. Do not use the result after
/// the call that received the pointer.
pub(crate) unsafe fn host<'call>(pointer: *mut c_void) -> &'call mut (dyn Host + 'call) {
    // SAFETY: The pointer refers to the variable `host` of `run`, which stays until
    // `micropython_leave`. During a host function, the C code refuses each call that could run a
    // script, and `micropython_write_output` (`running` in `state.h`). It therefore calls no other
    // host function, and this is the only reference.
    unsafe { &mut **pointer.cast::<&mut dyn Host>() }
}

extern "C" fn write(pointer: *mut c_void, text: *const u8, length: usize) {
    // SAFETY: The C code gives the pointer of `run`. The text is valid during the call, because the
    // C code refuses each call that could free it.
    let (host, text) = unsafe { (host(pointer), slice(text, length)) };
    host.write(text);
}

extern "C" fn read_input(pointer: *mut c_void) -> i32 {
    // SAFETY: The C code gives the pointer of `run`.
    match unsafe { host(pointer) }.read_input() {
        Input::Byte(byte) => byte.into(),
        Input::End => -1,
        Input::NotReady => ErrorNumber::NOT_READY.negative(),
    }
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

extern "C" fn poll(pointer: *mut c_void) -> i32 {
    // SAFETY: The C code gives the pointer of `run`.
    match unsafe { host(pointer) }.poll() {
        Control::Continue => sys::CONTINUE,
        Control::Interrupt => sys::INTERRUPT,
        Control::Stop => sys::STOP,
    }
}

// Without the feature `random`, `environment` or `dynamic-modules`, only a program that turns it on
// for `micropython-sys` alone can call these functions, or `module` below. They are then empty, to
// save flash.

extern "C" fn random(pointer: *mut c_void, buffer: *mut u8, length: usize) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and an initialized buffer that nothing else
    // uses during the call.
    let (host, buffer) = unsafe {
        (
            host(pointer),
            core::slice::from_raw_parts_mut(buffer, length),
        )
    };
    cfg!(feature = "random")
        .then(|| host.random(buffer))
        .unwrap_or(Err(ErrorNumber::NOT_SUPPORTED))
        .map_or_else(ErrorNumber::negative, |()| 0)
}

extern "C" fn environment_variable(
    pointer: *mut c_void,
    name: *const u8,
    name_length: usize,
    value_length: *mut usize,
) -> *const u8 {
    // SAFETY: The C code gives the pointer of `run`, and a name that is valid during the call.
    let (host, name) = unsafe { (host(pointer), slice(name, name_length)) };
    let value = cfg!(feature = "environment")
        .then_some(name)
        .and_then(|name| core::str::from_utf8(name).ok())
        .and_then(|name| host.environment_variable(name));
    value.map_or(core::ptr::null(), |value| {
        // SAFETY: The C code gives a valid place for the length.
        unsafe { *value_length = value.len() };
        value.as_ptr()
    })
}

extern "C" fn module(
    pointer: *mut c_void,
    name: *const u8,
    name_length: usize,
    data: *mut *const c_void,
    #[cfg_attr(not(feature = "bytecode"), expect(unused_variables))] length: *mut usize,
) -> i32 {
    // SAFETY: The C code gives the pointer of `run`, and a name that is valid during the call.
    let (host, name) = unsafe { (host(pointer), slice(name, name_length)) };
    // MicroPython can give a name with a dot: a complete dotted name without the feature `import`,
    // or a first part that starts with a dot.
    let source = cfg!(feature = "dynamic-modules")
        .then_some(name)
        .and_then(|name| core::str::from_utf8(name).ok())
        .filter(|name| name.bytes().all(|byte| byte != b'.'))
        .and_then(|name| own_module(name).or_else(|| host.module(name)));
    match source {
        Some(ModuleSource::Rust(table)) => {
            // SAFETY: The C code gives a valid place. `lookup` reads the pointer as a `Module`, and
            // the table is `'static`.
            unsafe { *data = core::ptr::from_ref(table).cast() };
            sys::MODULE_RUST
        }
        #[cfg(feature = "bytecode")]
        Some(ModuleSource::Bytecode(bytecode)) => {
            // SAFETY: The C code gives valid places. The data is `'static`, and `Bytecode::new` has the
            // conditions for its content.
            unsafe {
                *data = bytecode.0.as_ptr().cast();
                *length = bytecode.0.len();
            }
            sys::MODULE_BYTECODE
        }
        None => sys::MODULE_NONE,
    }
}

/// The module of this crate with this name. It comes before those of the program.
#[cfg_attr(not(feature = "asyncio"), expect(unused_variables))]
fn own_module(name: &str) -> Option<ModuleSource> {
    #[cfg(feature = "asyncio")]
    {
        let data: &[u8] = match name {
            "asyncio" => include_bytes!("../python/asyncio.mpy"),
            #[cfg(feature = "socket")]
            "_asyncio_streams" => include_bytes!("../python/asyncio_streams.mpy"),
            _ => return None,
        };
        // SAFETY: The data is the output of `mpy-cross` for the `.py` file of the same name.
        // `mise run check-bytecode` compares them.
        Some(ModuleSource::Bytecode(unsafe {
            crate::Bytecode::new(data)
        }))
    }
    #[cfg(not(feature = "asyncio"))]
    None
}
