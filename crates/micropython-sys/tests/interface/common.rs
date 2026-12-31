//! A host for the tests, and handles that release their cells.

use std::collections::HashMap;
use std::ffi::c_void;
use std::hint::black_box;
use std::mem::MaybeUninit;
use std::ops::Range;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, MutexGuard, PoisonError};

use micropython_sys::*;

/// The interpreter is one global state, so the tests run one after the other.
static LOCK: Mutex<()> = Mutex::new(());

pub fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The stack of a test thread is larger than this limit.
pub const STACK_LIMIT: usize = 1024 * 1024;

#[derive(Default)]
pub struct Host {
    pub output: String,
    pub files: HashMap<&'static str, Vec<u8>>,
    /// The open file and the position in it.
    pub open: Option<(Vec<u8>, usize)>,
    /// The bytecode that `module` gives for a name.
    pub bytecode: Option<(&'static str, &'static [u8])>,
    pub opened: usize,
    /// `read` fails after this number of calls.
    pub reads_before_error: Option<usize>,
    /// The result of `open` and `read` when they fail.
    pub error: Option<i32>,
    /// `read` does not give an error, but a number that is larger than the buffer.
    pub too_many_bytes: bool,
    pub polls: usize,
    /// The default is 1.
    pub poll_interval: Option<u32>,
    /// `poll` stops the script after this number of calls.
    pub polls_before_stop: Option<usize>,
    /// `poll` gives `INTERRUPT` after these numbers of calls.
    pub interrupts: Range<usize>,
    pub input: Vec<u8>,
    pub slept: Vec<u32>,
    pub wall_clock: Option<i64>,
    /// `write` and `poll` run a script. This is the status of each one.
    pub entries: Option<Vec<i32>>,
}

fn host<'a>(pointer: *mut c_void) -> &'a mut Host {
    // SAFETY: `enter` receives a pointer to a `Host`, and a host function does not call another.
    unsafe { &mut *pointer.cast() }
}

/// Try to run a script that allocates in the place of the objects that the collector frees.
fn enter(pointer: *mut c_void) {
    // The script also calls `poll`. It finds no list then.
    if let Some(mut entries) = host(pointer).entries.take() {
        let result = execute("[[i] for i in range(200)]");
        entries.push(result.map_or_else(|failure| failure.status, |_| OK));
        host(pointer).entries = Some(entries);
    }
}

fn text<'a>(data: *const u8, length: usize) -> &'a str {
    // SAFETY: The interface gives valid data. The tests use only names that are UTF-8.
    unsafe { std::str::from_utf8(std::slice::from_raw_parts(data, length)).unwrap() }
}

extern "C" fn write(pointer: *mut c_void, data: *const u8, length: usize) {
    host(pointer).output.push_str(text(data, length));
    enter(pointer);
}
extern "C" fn read_input(pointer: *mut c_void) -> i32 {
    let input = &mut host(pointer).input;
    if input.is_empty() {
        -1
    } else {
        input.remove(0).into()
    }
}
extern "C" fn status(pointer: *mut c_void, data: *const u8, length: usize, _: *mut Status) -> i32 {
    let path = text(data, length);
    let files = &host(pointer).files;
    if files.contains_key(path) {
        PATH_FILE
    } else if files
        .keys()
        .any(|name| name.starts_with(&format!("{path}/")))
    {
        PATH_DIRECTORY
    } else {
        -2
    }
}
extern "C" fn open(
    pointer: *mut c_void,
    data: *const u8,
    length: usize,
    mode: u32,
    file: *mut u32,
) -> i32 {
    assert_eq!(mode, OPEN_READ);
    let host = host(pointer);
    assert!(host.open.is_none(), "a second file is open");
    let Some(content) = host.files.get(text(data, length)) else {
        return host.error.unwrap_or(-2);
    };
    host.open = Some((content.clone(), 0));
    host.opened += 1;
    // SAFETY: The interface gives a valid place for the number.
    unsafe { *file = host.opened as u32 };
    0
}
extern "C" fn read(pointer: *mut c_void, file: u32, buffer: *mut u8, length: usize) -> i32 {
    let host = host(pointer);
    assert_eq!(file, host.opened as u32);
    if let Some(count) = &mut host.reads_before_error {
        if *count == 0 {
            if host.too_many_bytes {
                return length as i32 + 1;
            }
            return host.error.unwrap_or(-5);
        }
        *count -= 1;
    }
    let (content, position) = host.open.as_mut().expect("no file is open");
    let count = length.min(content.len() - *position);
    // SAFETY: `buffer` has `length` bytes, and `count` is not more than that.
    unsafe {
        content[*position..]
            .as_ptr()
            .copy_to_nonoverlapping(buffer, count);
    }
    *position += count;
    count as i32
}
extern "C" fn close(pointer: *mut c_void, file: u32) -> i32 {
    let host = host(pointer);
    assert_eq!(file, host.opened as u32);
    host.open.take().expect("no file is open");
    0
}
// The tests of the crate `micropython` cover the files of a script.
extern "C" fn write_file(_: *mut c_void, _: u32, _: *const u8, _: usize) -> i32 {
    unreachable!("no test writes a file")
}
extern "C" fn seek(_: *mut c_void, _: u32, _: i64, _: i32, _: *mut u64) -> i32 {
    unreachable!("no test moves in a file")
}
extern "C" fn flush(_: *mut c_void, _: u32) -> i32 {
    unreachable!("no test flushes a file")
}
extern "C" fn open_directory(_: *mut c_void, _: *const u8, _: usize, _: *mut u32) -> i32 {
    unreachable!("no test lists a directory")
}
extern "C" fn next_entry(_: *mut c_void, _: u32, _: *mut u8, _: usize, _: *mut i32) -> i32 {
    unreachable!("no test lists a directory")
}
extern "C" fn change_path(
    _: *mut c_void,
    _: i32,
    _: *const u8,
    _: usize,
    _: *const u8,
    _: usize,
) -> i32 {
    unreachable!("no test changes a path")
}
extern "C" fn monotonic(pointer: *mut c_void) -> u64 {
    host(pointer)
        .slept
        .iter()
        .map(|&time| u64::from(time))
        .sum()
}
extern "C" fn wall_clock(pointer: *mut c_void) -> i64 {
    host(pointer).wall_clock.unwrap_or(-1)
}
extern "C" fn sleep(pointer: *mut c_void, microseconds: u32) {
    host(pointer).slept.push(microseconds);
}
extern "C" fn poll(pointer: *mut c_void) -> i32 {
    enter(pointer);
    let host = host(pointer);
    host.polls += 1;
    match host.polls_before_stop {
        Some(count) if host.polls > count => STOP,
        _ if host.interrupts.contains(&(host.polls - 1)) => INTERRUPT,
        _ => CONTINUE,
    }
}

/// A failure, with the exception if there is one.
#[derive(Debug)]
pub struct Failure {
    pub status: i32,
    pub exception: Option<Handle>,
    /// The file, the line and the function of the status `MEMORY`.
    pub place: Option<(String, usize, String)>,
}

/// The result of an operation. `None`: the operation gives no object.
pub type Outcome = Result<Option<Handle>, Failure>;

/// A function that Python calls. It receives the arguments.
pub struct Function(pub fn(Vec<Handle>) -> Outcome);

/// The names of a module, with a function that makes each value.
pub type Table = &'static [(&'static str, fn() -> Outcome)];
pub struct Module(pub Table);

fn give(outcome: Outcome, result: *mut *mut Cell) -> i32 {
    let (status, handle) = match outcome {
        Ok(handle) => (OK, handle),
        Err(failure) => (failure.status, failure.exception),
    };
    if let Some(handle) = handle {
        // SAFETY: The interface gives a valid place for the result.
        unsafe { *result = handle.0 };
        std::mem::forget(handle);
    }
    status
}

/// Remove old words below the frame of the caller. They can keep an object alive.
#[inline(never)]
fn clear_stack() {
    black_box([0u8; 4096]);
}

extern "C" fn call(
    function: *const c_void,
    arguments: *const c_void,
    count: usize,
    result: *mut *mut Cell,
) -> i32 {
    // SAFETY: `Handle::function` gave the address of a static function.
    let function: &Function = unsafe { &*function.cast() };
    // The collector does not know this address. The C code must keep the arguments alive, and not
    // a copy of the pointer in this frame or an old copy below it.
    let hidden = black_box(arguments.wrapping_byte_add(1));
    clear_stack();
    let arguments: Result<Vec<_>, _> = (0..count)
        .map(|index| {
            let arguments = hidden.wrapping_byte_sub(1);
            // SAFETY: The index is less than the number of arguments.
            object(|result| unsafe { micropython_argument(arguments, index, result) })
        })
        .collect();
    give(arguments.and_then(function.0), result)
}

extern "C" fn lookup(
    table: *const c_void,
    name: *const u8,
    length: usize,
    result: *mut *mut Cell,
) -> i32 {
    // SAFETY: `new_module` received the address of a static table.
    let table: &Module = unsafe { &*table.cast() };
    let name = text(name, length);
    let entry = table.0.iter().find(|(entry, _)| *entry == name);
    give(entry.map_or(Ok(None), |(_, value)| value()), result)
}

pub static FUNCTIONS: Functions = Functions {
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

/// The tests of `micropython` cover the sockets.
extern "C" fn socket(_: *mut c_void, _: *mut SocketRequest) -> i32 {
    -95
}

/// Only `webassembly/` gives bytecode.
extern "C" fn module(
    host: *mut c_void,
    name: *const u8,
    name_length: usize,
    data: *mut *const c_void,
    length: *mut usize,
) -> i32 {
    match self::host(host).bytecode {
        Some((module, bytes)) if module == text(name, name_length) => {
            // SAFETY: The C code gives valid places.
            unsafe {
                *data = bytes.as_ptr().cast();
                *length = bytes.len();
            }
            MODULE_BYTECODE
        }
        _ => MODULE_NONE,
    }
}

// No test of this crate reads the values: the tests of `micropython` do.
extern "C" fn random(_: *mut c_void, _: *mut u8, _: usize) -> i32 {
    0
}
extern "C" fn environment_variable(
    _: *mut c_void,
    _: *const u8,
    _: usize,
    _: *mut usize,
) -> *const u8 {
    null()
}

/// Call the interface, and make handles of the result.
pub fn outcome(operation: impl FnOnce(*mut *mut Cell) -> i32) -> Outcome {
    // The interface must write the result: this value is not valid.
    let mut result = std::ptr::dangling_mut::<Cell>();
    let status = operation(&mut result);
    let handle = (!result.is_null()).then(|| Handle(result));
    match status {
        OK => Ok(handle),
        // The cell has a place and no object.
        MEMORY => Err(Failure {
            status,
            exception: None,
            place: handle.map(|cell| cell.place()),
        }),
        _ => {
            assert_eq!(handle.is_some(), matches!(status, EXCEPTION | EXIT));
            Err(Failure {
                status,
                exception: handle,
                place: None,
            })
        }
    }
}

/// Call an operation that always gives an object.
pub fn object(operation: impl FnOnce(*mut *mut Cell) -> i32) -> Result<Handle, Failure> {
    outcome(operation).map(|handle| handle.expect("no object"))
}

extern "C" fn append(context: *mut c_void, data: *const u8, length: usize) -> bool {
    // SAFETY: `Handle::print` gives a pointer to a vector, and the interface gives valid data.
    unsafe {
        let output: &mut Vec<u8> = &mut *context.cast();
        output.extend_from_slice(std::slice::from_raw_parts(data, length));
    }
    true
}

/// A cell that is released at the end.
#[derive(Debug)]
pub struct Handle(pub *mut Cell);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: The handle owns the cell, and the tests keep no handle after `leave`.
        unsafe { micropython_release(self.0) };
    }
}

// SAFETY (for this block): each cell is valid, because the handles own them. The data and the
// lengths come from slices. The tests run between `enter` and `leave`.
#[allow(clippy::undocumented_unsafe_blocks)]
impl Handle {
    fn place(&self) -> (String, usize, String) {
        let name = |function| {
            let mut length = 0;
            let name = unsafe { micropython_place_name(self.0, function, &mut length) };
            assert!(!name.is_null());
            text(name, length).to_owned()
        };
        let line = unsafe { micropython_place_line(self.0) };
        (name(false), line, name(true))
    }
    pub fn integer(value: i64) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_new_integer(value, result) })
    }
    pub fn string(value: &str) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_new_string(value.as_ptr(), value.len(), result) })
    }
    pub fn bytes(value: &[u8]) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_new_bytes(value.as_ptr(), value.len(), result) })
    }
    pub fn constant(constant: i32) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_new_constant(constant, result) })
    }
    pub fn collection(kind: i32) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_new_collection(kind, result) })
    }
    pub fn function(function: &'static Function) -> Result<Self, Failure> {
        let function: *const Function = function;
        object(|result| unsafe { micropython_new_function(function.cast(), result) })
    }
    pub fn exception(kind: i32, message: &str) -> Result<Self, Failure> {
        object(|result| unsafe {
            micropython_new_exception(kind, message.as_ptr(), message.len(), result)
        })
    }
    pub fn copy(&self) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_copy(self.0, result) })
    }
    pub fn append(&self, value: &Self) -> Outcome {
        outcome(|result| unsafe { micropython_append(self.0, value.0, result) })
    }
    pub fn tuple(&self) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_new_tuple(self.0, result) })
    }
    pub fn call(&self, arguments: Option<&Self>) -> Result<Self, Failure> {
        let arguments = arguments.map_or(null(), |arguments| arguments.0.cast_const());
        object(|result| unsafe { micropython_call(self.0, arguments, result) })
    }
    pub fn attribute(&self, name: &str) -> Result<Self, Failure> {
        object(|result| unsafe {
            micropython_get_attribute(self.0, name.as_ptr(), name.len(), result)
        })
    }
    pub fn item(&self, key: &Self) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_get_item(self.0, key.0, result) })
    }
    pub fn set_item(&self, key: &Self, value: &Self) -> Outcome {
        outcome(|result| unsafe { micropython_set_item(self.0, key.0, value.0, result) })
    }
    pub fn iterate(&self) -> Result<Self, Failure> {
        object(|result| unsafe { micropython_iterate(self.0, result) })
    }
    pub fn next(&self) -> Outcome {
        outcome(|result| unsafe { micropython_next(self.0, result) })
    }
    pub fn length(&self) -> Result<usize, Failure> {
        let mut length = 0;
        outcome(|result| unsafe { micropython_length(self.0, &mut length, result) })?;
        Ok(length)
    }
    pub fn as_integer(&self) -> Result<i64, Failure> {
        let mut value = 0;
        outcome(|result| unsafe { micropython_get_integer(self.0, &mut value, result) })?;
        Ok(value)
    }
    pub fn as_constant(&self) -> i32 {
        unsafe { micropython_constant(self.0) }
    }
    /// The data of a string or of a `bytes` object.
    pub fn data(&self, bytes: bool) -> Option<&[u8]> {
        let mut length = 0;
        let data = unsafe { micropython_string(self.0, bytes, &mut length) };
        (!data.is_null()).then(|| unsafe { std::slice::from_raw_parts(data, length) })
    }
    pub fn type_name(&self) -> &str {
        let mut length = 0;
        let data = unsafe { micropython_type_name(self.0, &mut length) };
        text(data, length)
    }
    pub fn is_kind(&self, kind: i32) -> bool {
        unsafe { micropython_is_kind(self.0, kind) }
    }
    pub fn print(&self, kind: i32) -> String {
        let mut output = Vec::new();
        let context = (&raw mut output).cast();
        outcome(|result| unsafe { micropython_print(self.0, kind, append, context, result) })
            .unwrap();
        String::from_utf8(output).unwrap()
    }
}

/// Run Python source text.
#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the data comes from a slice"
)]
pub fn execute(source: &str) -> Outcome {
    outcome(|result| unsafe {
        micropython_run_source(source.as_ptr(), source.len(), false, result)
    })
}

/// Evaluate a Python expression.
#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the data comes from a slice"
)]
pub fn evaluate(source: &str) -> Result<Handle, Failure> {
    object(|result| unsafe { micropython_run_source(source.as_ptr(), source.len(), true, result) })
}

#[cfg(feature = "import")]
#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the data comes from a slice"
)]
pub fn run_file(path: &str, arguments: Option<&Handle>) -> Outcome {
    let arguments = arguments.map_or(null(), |arguments| arguments.0.cast_const());
    outcome(|result| unsafe { micropython_run_file(path.as_ptr(), path.len(), arguments, result) })
}

#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the data comes from a slice"
)]
pub fn global(name: &str) -> Option<Handle> {
    outcome(|result| unsafe { micropython_get_global(name.as_ptr(), name.len(), result) }).unwrap()
}

#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the data comes from a slice"
)]
pub fn set_global(name: &str, value: &Handle) -> Outcome {
    outcome(|result| unsafe { micropython_set_global(name.as_ptr(), name.len(), value.0, result) })
}

#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the data comes from a slice"
)]
pub fn new_module(name: &str, module: &'static Module) -> Outcome {
    let module: *const Module = module;
    outcome(|result| unsafe {
        micropython_new_module(name.as_ptr(), name.len(), module.cast(), result)
    })
}

/// Start the interpreter.
#[inline(never)]
pub fn start(heap: &mut [MaybeUninit<u8>]) -> i32 {
    let mut top = 0usize;
    let top = black_box(&raw mut top).cast();
    // SAFETY: The heap is valid until `stop`, and this address is above the C frames.
    unsafe { micropython_start(heap.as_mut_ptr().cast(), heap.len(), top, STACK_LIMIT) }
}

/// Run a program between `enter` and `leave`.
#[inline(never)]
pub fn run<R>(host: &mut Host, stack_limit: usize, program: impl FnOnce() -> R) -> R {
    let mut top = 0usize;
    let top = black_box(&raw mut top).cast();
    let interval = host.poll_interval.unwrap_or(1);
    let host: *mut Host = host;
    // SAFETY: The table is static, the host is valid until `leave`, and this address is above the
    // C frames, because the closure runs in a function that is not inlined.
    unsafe { micropython_enter(&FUNCTIONS, host.cast(), top, stack_limit, interval, 10_000) };
    let result = isolate(program);
    // SAFETY: The program returned, and its handles are gone.
    unsafe { micropython_leave() };
    result
}

#[inline(never)]
fn isolate<R>(program: impl FnOnce() -> R) -> R {
    let result = program();
    black_box(null_mut::<u8>());
    result
}

pub fn stop() {
    // SAFETY: No handle exists.
    unsafe { micropython_stop() };
}

/// Run a program with a new interpreter and a heap of 256 KB.
pub fn with(host: &mut Host, program: impl FnOnce()) {
    let _lock = lock();
    let mut heap = vec![MaybeUninit::uninit(); 256 * 1024];
    assert_eq!(start(&mut heap), OK);
    run(host, STACK_LIMIT, program);
    stop();
}
