//! The MicroPython interpreter and a narrow C interface to it.
//!
//! This crate has no safe function. Use the crate `micropython`. The interpreter has one global state,
//! so a program must not use this crate and `micropython` at the same time. `interface/interface.h` is the reference for each function and its conditions.
//!
//! Each function with a `result` parameter returns a status, and always writes `*result`:
//!
//! - [`OK`]: the object, or null if the function gives no object.
//! - [`EXCEPTION`] and [`EXIT`]: the exception.
//! - [`MEMORY`]: the place of the error, or null. The cell holds no object: only
//!   [`micropython_place_name`], [`micropython_place_line`] and [`micropython_release`] accept it.
//! - [`STACK`] and [`ABORT`]: null.

#![no_std]

use core::ffi::c_void;
use core::marker::{PhantomData, PhantomPinned};

/// A reference to a Python object that the garbage collector can find.
#[repr(C)]
pub struct Cell {
    data: [u8; 0],
    marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// Status: no error.
pub const OK: i32 = 0;
/// Status: a Python exception.
pub const EXCEPTION: i32 = 1;
/// Status: the exception `SystemExit`.
pub const EXIT: i32 = 2;
/// Status: the MicroPython heap is full.
pub const MEMORY: i32 = 3;
/// Status: the stack limit, or a call on another stack.
pub const STACK: i32 = 4;
/// Status: `poll` stopped the script.
pub const ABORT: i32 = 5;

/// Constant: `None`.
pub const NONE: i32 = 0;
/// Constant: `False`.
pub const FALSE: i32 = 1;
/// Constant: `True`.
pub const TRUE: i32 = 2;

/// Collection: an empty list.
pub const LIST: i32 = 0;
/// Collection: an empty dictionary.
pub const DICTIONARY: i32 = 1;

/// Module of the host: there is none.
pub const MODULE_NONE: i32 = 0;
/// Module of the host: a table for [`Functions::lookup`].
pub const MODULE_RUST: i32 = 1;
/// Module of the host: bytecode (feature `bytecode`).
pub const MODULE_BYTECODE: i32 = 2;

/// Output of `str(object)`.
pub const PRINT_STRING: i32 = 0;
/// Output of `repr(object)`.
pub const PRINT_REPRESENTATION: i32 = 1;
/// Output of the type and the message of an exception.
pub const PRINT_EXCEPTION: i32 = 2;
/// Output of the traceback, the type and the message of an exception.
pub const PRINT_TRACEBACK: i32 = 3;

/// Path: a directory.
pub const PATH_DIRECTORY: i32 = 0;
/// Path: a file.
pub const PATH_FILE: i32 = 1;

/// Mode of `open`: read the file.
pub const OPEN_READ: u32 = 1;
/// Mode of `open`: write to the file.
pub const OPEN_WRITE: u32 = 2;
/// Mode of `open`: each write goes to the end of the file.
pub const OPEN_APPEND: u32 = 4;
/// Mode of `open`: make the file if it does not exist.
pub const OPEN_CREATE: u32 = 8;
/// Mode of `open`: the file must not exist.
pub const OPEN_CREATE_NEW: u32 = 16;
/// Mode of `open`: remove the content of the file.
pub const OPEN_TRUNCATE: u32 = 32;

/// Result of `poll`: the script continues.
pub const CONTINUE: i32 = 0;
/// Result of `poll`: raise `KeyboardInterrupt` in the script.
pub const INTERRUPT: i32 = 1;
/// Result of `poll`: stop the script.
pub const STOP: i32 = 2;

/// Exception type: `BaseException`.
pub const BASE_EXCEPTION: i32 = 0;
/// Exception type: `AttributeError`.
pub const ATTRIBUTE_ERROR: i32 = 1;
/// Exception type: `ImportError`.
pub const IMPORT_ERROR: i32 = 2;
/// Exception type: `IndexError`.
pub const INDEX_ERROR: i32 = 3;
/// Exception type: `KeyError`.
pub const KEY_ERROR: i32 = 4;
/// Exception type: `NameError`.
pub const NAME_ERROR: i32 = 5;
/// Exception type: `NotImplementedError`.
pub const NOT_IMPLEMENTED_ERROR: i32 = 6;
/// Exception type: `OSError`.
pub const OS_ERROR: i32 = 7;
/// Exception type: `OverflowError`.
pub const OVERFLOW_ERROR: i32 = 8;
/// Exception type: `RuntimeError`.
pub const RUNTIME_ERROR: i32 = 9;
/// Exception type: `SyntaxError`.
pub const SYNTAX_ERROR: i32 = 10;
/// Exception type: `TypeError`.
pub const TYPE_ERROR: i32 = 11;
/// Exception type: `ValueError`.
pub const VALUE_ERROR: i32 = 12;
/// Exception type: `StopIteration`.
pub const STOP_ITERATION: i32 = 13;

/// Operation of `change_path`: make a directory.
pub const CHANGE_CREATE_DIRECTORY: i32 = 0;
/// Operation of `change_path`: remove a file.
pub const CHANGE_REMOVE_FILE: i32 = 1;
/// Operation of `change_path`: remove an empty directory.
pub const CHANGE_REMOVE_DIRECTORY: i32 = 2;
/// Operation of `change_path`: give a file or a directory a new path, the second one.
pub const CHANGE_RENAME: i32 = 3;

/// Operation of `socket`: open a socket, and write its number.
pub const SOCKET_OPEN: i32 = 0;
/// Operation of `socket`: connect to a host.
pub const SOCKET_CONNECT: i32 = 1;
/// Operation of `socket`: send data.
pub const SOCKET_SEND: i32 = 2;
/// Operation of `socket`: receive data.
pub const SOCKET_RECEIVE: i32 = 3;
/// Operation of `socket`: close a socket.
pub const SOCKET_CLOSE: i32 = 4;
/// Operation of `socket`: give a socket a port of the machine.
pub const SOCKET_BIND: i32 = 5;
/// Operation of `socket`: wait for connections.
pub const SOCKET_LISTEN: i32 = 6;
/// Operation of `socket`: accept a connection, write the number of its socket and the address.
pub const SOCKET_ACCEPT: i32 = 7;
/// Operation of `socket`: send a datagram to a host.
pub const SOCKET_SEND_TO: i32 = 8;
/// Operation of `socket`: receive a datagram, and write the address of its sender.
pub const SOCKET_RECEIVE_FROM: i32 = 9;
/// Kind of socket: a stream, as of TCP.
pub const SOCKET_STREAM: u32 = 1;
/// Kind of socket: datagrams, as of UDP.
pub const SOCKET_DATAGRAM: u32 = 2;

/// One operation on a socket. Each operation uses only its members.
#[repr(C)]
pub struct SocketRequest {
    /// One of the `SOCKET_*` operations.
    pub operation: i32,
    /// The number of the socket. [`SOCKET_OPEN`] and [`SOCKET_ACCEPT`] write the number of the new
    /// one.
    pub socket: u32,
    /// The kind of [`SOCKET_OPEN`], the backlog of [`SOCKET_LISTEN`], or the port of
    /// [`SOCKET_CONNECT`], [`SOCKET_BIND`] and [`SOCKET_SEND_TO`].
    pub value: u32,
    /// The host of [`SOCKET_CONNECT`], [`SOCKET_BIND`] and [`SOCKET_SEND_TO`]. It can be other bytes
    /// than UTF-8.
    pub host: *const u8,
    /// The number of bytes of the host.
    pub host_length: usize,
    /// [`SOCKET_SEND`] and [`SOCKET_SEND_TO`] read these bytes, and [`SOCKET_RECEIVE`] and
    /// [`SOCKET_RECEIVE_FROM`] write them.
    pub data: *mut u8,
    /// The number of bytes of the data.
    pub length: usize,
    /// [`SOCKET_ACCEPT`] and [`SOCKET_RECEIVE_FROM`] write the address of the other side here: its 4
    /// or 16 bytes.
    pub peer: [u8; 16],
    /// The number of bytes of the address.
    pub peer_length: u8,
    /// The port of the other side.
    pub peer_port: u16,
}

/// What `status` writes.
#[repr(C)]
pub struct Status {
    /// The number of bytes of a file.
    pub size: u64,
    /// The time of the last change in seconds since 1970, or a negative number if it is not known.
    pub modified: i64,
}

/// The functions that the Rust program supplies. Only `call` and `lookup` can call this crate.
#[repr(C)]
pub struct Functions {
    /// Write output.
    pub write: extern "C" fn(host: *mut c_void, text: *const u8, length: usize),
    /// Give the next byte of the input, `-1` at the end, or `-11` (`EAGAIN`) if the interpreter must
    /// call `poll` and then call this function again.
    pub read_input: extern "C" fn(host: *mut c_void) -> i32,
    /// Give one of the `PATH_*` constants, or a negative error number, and write `status` if it is not
    /// null. The functions for files give `-11` (`EAGAIN`) if the interpreter must call `poll` and then
    /// call them again. After an interrupt or a stop, it does not repeat the call, and the next call can
    /// have other arguments. It repeats `close` and the calls of an `import` after an interrupt.
    pub status: extern "C" fn(
        host: *mut c_void,
        path: *const u8,
        length: usize,
        status: *mut Status,
    ) -> i32,
    /// Open a file, and write its number. A negative result is a negative error number.
    pub open: extern "C" fn(
        host: *mut c_void,
        path: *const u8,
        length: usize,
        mode: u32,
        file: *mut u32,
    ) -> i32,
    /// Read from an open file. The result is the number of bytes, 0 at the end of the file, or
    /// a negative error number.
    pub read: extern "C" fn(host: *mut c_void, file: u32, buffer: *mut u8, length: usize) -> i32,
    /// Close a file. A negative result is a negative error number.
    pub close: extern "C" fn(host: *mut c_void, file: u32) -> i32,
    /// Write to an open file. The result is the number of bytes or a negative error number.
    pub write_file:
        extern "C" fn(host: *mut c_void, file: u32, data: *const u8, length: usize) -> i32,
    /// Move the position in an open file, and write the new position. The origin is 0 for the start
    /// of the file, 1 for the present position and 2 for the end.
    pub seek: extern "C" fn(
        host: *mut c_void,
        file: u32,
        offset: i64,
        origin: i32,
        position: *mut u64,
    ) -> i32,
    /// Send the written data to its destination.
    pub flush: extern "C" fn(host: *mut c_void, file: u32) -> i32,
    /// Open a directory, and write its number. `close` closes it.
    pub open_directory: extern "C" fn(
        host: *mut c_void,
        path: *const u8,
        length: usize,
        directory: *mut u32,
    ) -> i32,
    /// Write the next name and its kind. The result is the length of the name, or 0 at the end.
    pub next_entry: extern "C" fn(
        host: *mut c_void,
        directory: u32,
        name: *mut u8,
        length: usize,
        kind: *mut i32,
    ) -> i32,
    /// Do one of the `CHANGE_*` operations. The second path is only for [`CHANGE_RENAME`].
    pub change_path: extern "C" fn(
        host: *mut c_void,
        operation: i32,
        path: *const u8,
        length: usize,
        other_path: *const u8,
        other_length: usize,
    ) -> i32,
    /// Give the microseconds of a clock that never goes back.
    pub monotonic: extern "C" fn(host: *mut c_void) -> u64,
    /// Give the seconds since 1970, or a negative number if there is no wall clock.
    pub wall_clock: extern "C" fn(host: *mut c_void) -> i64,
    /// Wait.
    pub sleep: extern "C" fn(host: *mut c_void, microseconds: u32),
    /// Give [`CONTINUE`], [`INTERRUPT`] or [`STOP`].
    pub poll: extern "C" fn(host: *mut c_void) -> i32,
    /// Call a Rust function. It gives a status and writes the result.
    pub call: extern "C" fn(
        function: *const c_void,
        arguments: *const c_void,
        count: usize,
        result: *mut *mut Cell,
    ) -> i32,
    /// Find a name in the table of a module. [`OK`] without a result: the name does not exist.
    pub lookup: extern "C" fn(
        table: *const c_void,
        name: *const u8,
        length: usize,
        result: *mut *mut Cell,
    ) -> i32,
    /// Fill the buffer with random bytes. The result is 0 or a negative error number. `-11`
    /// (`EAGAIN`) has the same effect as for the functions for files.
    pub random: extern "C" fn(host: *mut c_void, buffer: *mut u8, length: usize) -> i32,
    /// Give the value of a variable and write its length, or give null if there is no variable.
    /// The value must be UTF-8, and it must stay valid until the next call of a function of this
    /// structure.
    pub environment_variable: extern "C" fn(
        host: *mut c_void,
        name: *const u8,
        name_length: usize,
        value_length: *mut usize,
    ) -> *const u8,
    /// Give a module for a name that is not loaded: [`MODULE_NONE`], [`MODULE_RUST`] with the
    /// table in `*data`, or [`MODULE_BYTECODE`] with the bytes in `*data` and `*length`. The table
    /// or the bytes must stay valid until `micropython_stop`. `*length` has no meaning for
    /// [`MODULE_RUST`]. The bytes must be the unchanged output of `mpy-cross` of the same release:
    /// other data can corrupt memory. Only the feature `dynamic-modules` calls this function.
    pub module: extern "C" fn(
        host: *mut c_void,
        name: *const u8,
        name_length: usize,
        data: *mut *const c_void,
        length: *mut usize,
    ) -> i32,
    /// Do one operation on a socket. The operations that send or receive give the number of bytes,
    /// the others give 0. A negative result is a negative error number. `-11` (`EAGAIN`) has the
    /// same effect as for the functions for files, but the interpreter also gives up after a timeout
    /// and on a socket that does not block. Only the feature `socket` calls this function.
    pub socket: extern "C" fn(host: *mut c_void, request: *mut SocketRequest) -> i32,
}

unsafe extern "C" {
    /// Start the interpreter. The result is [`OK`], [`MEMORY`] or [`STACK`].
    pub fn micropython_start(
        heap: *mut c_void,
        length: usize,
        stack_top: *mut c_void,
        stack_limit: usize,
    ) -> i32;
    /// Stop the interpreter. It uses the heap no more.
    pub fn micropython_stop();
    /// Set the functions and the stack for the calls until [`micropython_leave`].
    pub fn micropython_enter(
        functions: *const Functions,
        host: *mut c_void,
        stack_top: *mut c_void,
        stack_limit: usize,
        poll_interval: u32,
        sleep_interval: u32,
    );
    /// Remove all cells.
    pub fn micropython_leave();

    /// Run source text, or evaluate one expression.
    pub fn micropython_run_source(
        source: *const u8,
        length: usize,
        evaluate: bool,
        result: *mut *mut Cell,
    ) -> i32;
    /// A result: the text is the start of a statement that needs more lines.
    #[cfg(feature = "interactive")]
    pub fn micropython_needs_more_lines(
        source: *const u8,
        length: usize,
        result: *mut *mut Cell,
    ) -> i32;
    /// Run one statement, and write the value of each expression that is not `None`.
    #[cfg(feature = "interactive")]
    pub fn micropython_run_statement(
        source: *const u8,
        length: usize,
        result: *mut *mut Cell,
    ) -> i32;
    /// Run a file with a list or a tuple of arguments, or null.
    #[cfg(feature = "import")]
    pub fn micropython_run_file(
        path: *const u8,
        length: usize,
        arguments: *const Cell,
        result: *mut *mut Cell,
    ) -> i32;
    /// Read a name of `__main__`. [`OK`] without a result: the name does not exist.
    pub fn micropython_get_global(name: *const u8, length: usize, result: *mut *mut Cell) -> i32;
    /// Write a name of `__main__`.
    pub fn micropython_set_global(
        name: *const u8,
        length: usize,
        value: *const Cell,
        result: *mut *mut Cell,
    ) -> i32;
    /// Make a module from a table.
    pub fn micropython_new_module(
        name: *const u8,
        length: usize,
        table: *const c_void,
        result: *mut *mut Cell,
    ) -> i32;

    /// Make an object of a class. `lookup` finds its attributes in `table`, and a function that it
    /// gives is a method. Both must stay valid until [`micropython_stop`], and all calls must give
    /// the same `lookup`. The name is UTF-8 text of at most 255 bytes.
    pub fn micropython_new_instance(
        lookup: extern "C" fn(
            table: *const c_void,
            name: *const u8,
            length: usize,
            result: *mut *mut Cell,
        ) -> i32,
        table: *const c_void,
        name: *const u8,
        length: usize,
        number: usize,
        result: *mut *mut Cell,
    ) -> i32;
    /// Write the number of an object of the class `table`. [`EXCEPTION`] with a `TypeError` for
    /// another object.
    pub fn micropython_instance_number(
        object: *const Cell,
        table: *const c_void,
        number: *mut usize,
        result: *mut *mut Cell,
    ) -> i32;

    /// Give `None`, `False` or `True`.
    pub fn micropython_new_constant(constant: i32, result: *mut *mut Cell) -> i32;
    /// Make an integer.
    pub fn micropython_new_integer(value: i64, result: *mut *mut Cell) -> i32;
    /// Make a floating-point number.
    #[cfg(feature = "float")]
    pub fn micropython_new_float(value: f32, result: *mut *mut Cell) -> i32;
    /// Make a string from UTF-8 text.
    pub fn micropython_new_string(data: *const u8, length: usize, result: *mut *mut Cell) -> i32;
    /// Make a `bytes` object.
    pub fn micropython_new_bytes(data: *const u8, length: usize, result: *mut *mut Cell) -> i32;
    /// Make an empty list or dictionary.
    pub fn micropython_new_collection(kind: i32, result: *mut *mut Cell) -> i32;
    /// Make a tuple of the items of a list or a tuple.
    pub fn micropython_new_tuple(items: *const Cell, result: *mut *mut Cell) -> i32;
    /// Make a function object for a Rust function.
    pub fn micropython_new_function(function: *const c_void, result: *mut *mut Cell) -> i32;
    /// Make an exception. `kind` is one of the exception type constants.
    pub fn micropython_new_exception(
        kind: i32,
        message: *const u8,
        length: usize,
        result: *mut *mut Cell,
    ) -> i32;
    /// Make a second cell for the same object.
    pub fn micropython_copy(cell: *const Cell, result: *mut *mut Cell) -> i32;
    /// Read one of the arguments that `call` received.
    pub fn micropython_argument(
        arguments: *const c_void,
        index: usize,
        result: *mut *mut Cell,
    ) -> i32;
    /// Remove a cell.
    pub fn micropython_release(cell: *mut Cell);

    /// Give [`NONE`], [`FALSE`], [`TRUE`], or -1 for another object.
    pub fn micropython_constant(cell: *const Cell) -> i32;
    /// Test if the type of the object is an exception type or a subclass of it.
    pub fn micropython_is_kind(cell: *const Cell, kind: i32) -> bool;
    /// Give the data of a string or of a `bytes` object, or null for another type. The data of a
    /// string can be invalid UTF-8.
    pub fn micropython_string(cell: *const Cell, bytes: bool, length: *mut usize) -> *const u8;
    /// Give the name of the type. It can be invalid UTF-8.
    pub fn micropython_type_name(cell: *const Cell, length: *mut usize) -> *const u8;
    /// Give the name of the file or of the function of a [`MEMORY`] status, or null if it is not
    /// known. It can be invalid UTF-8.
    pub fn micropython_place_name(
        place: *const Cell,
        function: bool,
        length: *mut usize,
    ) -> *const u8;
    /// Give the line of a [`MEMORY`] status, or 0 if it is not known.
    pub fn micropython_place_line(place: *const Cell) -> usize;
    /// Read an integer.
    pub fn micropython_get_integer(
        cell: *const Cell,
        value: *mut i64,
        result: *mut *mut Cell,
    ) -> i32;
    /// Read a number as a floating-point number.
    #[cfg(feature = "float")]
    pub fn micropython_get_float(cell: *const Cell, value: *mut f32, result: *mut *mut Cell)
    -> i32;
    /// Give the result of `len(object)`.
    pub fn micropython_length(cell: *const Cell, length: *mut usize, result: *mut *mut Cell)
    -> i32;

    /// Call an object with a list or a tuple of arguments, or null.
    pub fn micropython_call(
        function: *const Cell,
        arguments: *const Cell,
        result: *mut *mut Cell,
    ) -> i32;
    /// Append an object to a list. The first cell must hold a list.
    pub fn micropython_append(list: *const Cell, value: *const Cell, result: *mut *mut Cell)
    -> i32;
    /// Read an attribute.
    pub fn micropython_get_attribute(
        cell: *const Cell,
        name: *const u8,
        length: usize,
        result: *mut *mut Cell,
    ) -> i32;
    /// Give the result of `object[key]`.
    pub fn micropython_get_item(cell: *const Cell, key: *const Cell, result: *mut *mut Cell)
    -> i32;
    /// Do `object[key] = value`.
    pub fn micropython_set_item(
        cell: *const Cell,
        key: *const Cell,
        value: *const Cell,
        result: *mut *mut Cell,
    ) -> i32;
    /// Give the result of `iter(object)`.
    pub fn micropython_iterate(cell: *const Cell, result: *mut *mut Cell) -> i32;
    /// Give the next object of an iterator. [`OK`] without a result: the iterator is at the end.
    pub fn micropython_next(iterator: *const Cell, result: *mut *mut Cell) -> i32;
    /// Print an object. `write` gives false to stop the output, and this raises `OSError`.
    /// During `write`, each function with a `result` gives [`STACK`]: a script could free the text.
    pub fn micropython_print(
        cell: *const Cell,
        kind: i32,
        write: extern "C" fn(context: *mut c_void, text: *const u8, length: usize) -> bool,
        context: *mut c_void,
        result: *mut *mut Cell,
    ) -> i32;
    /// Give a text to `write` of the host, without the heap. It is false if a function of the host
    /// runs, on another stack, or after a lost call.
    pub fn micropython_write_output(text: *const u8, length: usize) -> bool;
}
