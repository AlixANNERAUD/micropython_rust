//! The interpreter: start, stop and run.

use core::fmt;
use core::marker::PhantomData;
use core::mem::MaybeUninit;
use core::sync::atomic::{AtomicBool, Ordering};

use micropython_sys as sys;

use crate::host::{FUNCTIONS, Host};
use crate::{Error, Module, Python};

/// True while an [`Interpreter`] exists. The state of MicroPython is one global variable.
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Set the mark. The result is false if the mark was there before.
#[cfg(target_has_atomic = "8")]
fn acquire() -> bool {
    !ACTIVE.swap(true, Ordering::Acquire)
}

/// Set the mark, on a target that can only load and store. The result is false if the mark
/// was there before. If several callers run at the same time, at most one gets true.
///
/// Each caller that runs now has its own address. A caller gets the mark only if no other caller
/// wrote its address between the first line and the last line. A caller that comes later finds the
/// mark. If a caller loses at the last line, nobody can know if the mark has an owner: it stays.
#[cfg(not(target_has_atomic = "8"))]
fn acquire() -> bool {
    use core::sync::atomic::AtomicUsize;
    static CANDIDATE: AtomicUsize = AtomicUsize::new(0);

    let marker = 0u8;
    let candidate = (&raw const marker).addr();
    CANDIDATE.store(candidate, Ordering::SeqCst);
    if ACTIVE.load(Ordering::SeqCst) {
        return false;
    }
    ACTIVE.store(true, Ordering::SeqCst);
    CANDIDATE.load(Ordering::SeqCst) == candidate
}

/// The limits of a script. The heap is the other limit.
///
/// Use `..Limits::default()` for the other fields: a later version can add a limit.
///
/// No limit covers one long operation in C, for example a sort of a large list: it does not call
/// [`Host::poll`].
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The maximum number of bytes of the stack that the interpreter uses, from the call of
    /// [`Interpreter::run`]. A deeper recursion raises `RuntimeError` in Python.
    ///
    /// The stack must have this space free when the program calls `run`. It must also have the space
    /// that the functions of [`Host`] and the functions of the modules use. The crate cannot check
    /// this. A limit that is too large permits a stack overflow, as a recursion in Rust does. On a
    /// stack without a guard, this overwrites other memory. The interpreter can use a smaller limit
    /// on some targets.
    ///
    /// The default is 8 KB on a 32-bit target. It is 128 KB on a 64-bit target, where stacks are
    /// larger.
    pub stack: usize,
    /// The interpreter calls [`Host::poll`] once in this number of events. These are the
    /// events:
    ///
    /// - a jump in the script;
    /// - the start of a function;
    /// - an exception that a function catches;
    /// - an output, a byte of input, a block of a file, an entry of a directory or an
    ///   operation on a socket.
    ///
    /// The interpreter also calls it after each [`ErrorNumber::NOT_READY`](crate::ErrorNumber::NOT_READY)
    /// and during a sleep, without a count.
    ///
    /// 0 is the same as 1.
    ///
    /// The default is 256.
    pub poll_interval: u32,
    /// The longest time that one call of [`Host::sleep`] asks for, in microseconds. The interpreter
    /// divides a longer sleep into more calls, and calls [`Host::poll`] after each call.
    ///
    /// A host that selects a long interval must wake for a stop and return early from
    /// [`Host::sleep`]. It then needs a clock that moves: [`Host::monotonic`]. Until this clock
    /// moves, the interpreter counts the time that it asked for. Without a clock, an early return
    /// thus makes the sleep shorter.
    ///
    /// 0 is the same as 1.
    ///
    /// The default is 10,000.
    pub sleep_interval: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            stack: if usize::BITS < 64 { 8 } else { 128 } * 1024,
            poll_interval: 256,
            sleep_interval: 10_000,
        }
    }
}

/// The interpreter does not start, or it does not accept a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SetupError {
    /// Another [`Interpreter`] exists. See also [`Interpreter::recover`].
    AlreadyActive,
    /// The heap is too small.
    OutOfMemory,
    /// [`Limits::stack`] is too small.
    StackTooSmall,
    /// A module with this name exists, the name has more than 255 bytes, or the interpreter has too
    /// many names.
    ModuleName,
}

impl fmt::Display for SetupError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::AlreadyActive => "an interpreter is already active",
            Self::OutOfMemory => "the MicroPython heap is too small",
            Self::StackTooSmall => "the stack limit is too small",
            Self::ModuleName => "the interpreter cannot add the name of the module",
        })
    }
}

impl core::error::Error for SetupError {}

/// The MicroPython interpreter.
///
/// Its state is global, so only one can exist at a time in a program. Drop it to stop it. Then a
/// new one can start. It stays on its thread.
///
/// `'environment` is the lifetime of the heap and of the modules.
#[derive(Debug)]
pub struct Interpreter<'environment> {
    limits: Limits,
    // The pointer makes the type neither `Send` nor `Sync`: a module can have functions that must
    // stay on their thread.
    environment: PhantomData<(&'environment mut [MaybeUninit<u8>], *mut ())>,
}

impl<'environment> Interpreter<'environment> {
    /// Start the interpreter. All Python objects are in `heap`.
    ///
    /// # Errors
    ///
    /// [`SetupError::AlreadyActive`], [`SetupError::OutOfMemory`] or
    /// [`SetupError::StackTooSmall`].
    ///
    /// On a target without atomic exchange (for example `thumbv6m-none-eabi`), call this function
    /// from one thread. A call can overlap another call or the drop of an interpreter. This is safe,
    /// but each later call can then fail with `AlreadyActive`.
    pub fn new(
        heap: &'environment mut [MaybeUninit<u8>],
        limits: Limits,
    ) -> Result<Self, SetupError> {
        if !acquire() {
            return Err(SetupError::AlreadyActive);
        }
        // From here, the drop of this value clears the mark.
        let interpreter = Self {
            limits: Limits {
                // The C code measures the use of the stack as an unsigned number. It is larger than
                // this for a stack above the one of `run`, and each operation there must fail.
                stack: limits.stack.min(isize::MAX as usize),
                ..limits
            },
            environment: PhantomData,
        };
        let mut stack_top = 0usize;
        // SAFETY: The mark is set, so this is the only use of the interpreter. The heap is
        // borrowed for as long as this value can be used, and `drop` stops the interpreter. If the
        // program forgets this value, the mark stays, and nothing uses the heap. The frames of the
        // C functions are below this variable. That the stack has `limits.stack` bytes below it is
        // an assumption on the program: see `Limits::stack`.
        let status = unsafe {
            sys::micropython_start(
                heap.as_mut_ptr().cast(),
                heap.len(),
                (&raw mut stack_top).cast(),
                interpreter.limits.stack,
            )
        };
        match status {
            sys::OK => Ok(interpreter),
            sys::STACK => Err(SetupError::StackTooSmall),
            _ => Err(SetupError::OutOfMemory),
        }
    }

    /// Make a module available to `import`.
    ///
    /// The table stays in its place, for example in flash. The heap gets only the module object
    /// and its name. Declare a module that is not a constant before the interpreter, because the
    /// interpreter must end first.
    ///
    /// # Errors
    ///
    /// [`SetupError::ModuleName`], [`SetupError::OutOfMemory`] or [`SetupError::StackTooSmall`].
    /// After a lost call of [`Interpreter::run`], the error is always `StackTooSmall`.
    pub fn register(
        &mut self,
        module: &'environment Module<'environment>,
    ) -> Result<(), SetupError> {
        struct Silent;
        impl Host for Silent {
            fn write(&mut self, _: &[u8]) {}
        }

        self.run(&mut Silent, |python| {
            let table: *const Module<'_> = module;
            // SAFETY: The name is valid during the call. The module is borrowed for as long as the
            // interpreter can be used. `lookup` reads the pointer as a `Module`.
            let outcome = unsafe {
                python.outcome(|result| {
                    sys::micropython_new_module(
                        module.name.as_ptr(),
                        module.name.len(),
                        table.cast(),
                        result,
                    )
                })
            };
            match outcome {
                Ok(_) => Ok(()),
                Err(Error::Exception(_) | Error::Exit(_)) => Err(SetupError::ModuleName),
                Err(Error::Stack) => Err(SetupError::StackTooSmall),
                Err(Error::Memory(_) | Error::Abort) => Err(SetupError::OutOfMemory),
            }
        })
    }

    /// Give the interpreter to `program`, which can run scripts and use Python objects.
    ///
    /// The objects exist only in `program`: the lifetime `'python` is new for each call. Global
    /// names, modules and the objects that they refer to stay until the interpreter stops.
    ///
    /// A panic of `program` unwinds normally, and the interpreter stays usable. A panic of `host`
    /// or of a function of a module stops the process, because it must not unwind into C.
    ///
    /// If the program loses a call of `run` before its end, the interpreter is not usable. An example
    /// is a program that forgets the coroutine on which `run` is suspended, and has the interpreter in
    /// another place. In each later call, all operations return [`Error::Stack`]. Drop the interpreter
    /// and start a new one. If the interpreter is lost too, see [`Interpreter::recover`].
    pub fn run<R>(
        &mut self,
        mut host: &mut dyn Host,
        program: impl for<'python> FnOnce(Python<'python>) -> R,
    ) -> R {
        /// Leaves the interpreter, also if `program` panics.
        struct Leave;
        impl Drop for Leave {
            fn drop(&mut self) {
                // SAFETY: `run` entered the interpreter. `program` has ended, so no object exists.
                unsafe { sys::micropython_leave() };
            }
        }

        // The address of this variable is above the frames of all C functions that `program` calls.
        let host = &raw mut host;
        // SAFETY: The exclusive borrow of the interpreter shows that it is active, that no other
        // `run` is in progress, and that this is its thread. If the program lost a call of `run`,
        // that call never continues, and the C code refuses each operation. The pointer refers to a
        // variable that stays until `Leave` drops, and that nothing else uses. The size of the stack
        // is an assumption on the program, as in `new`.
        unsafe {
            sys::micropython_enter(
                &FUNCTIONS,
                host.cast(),
                host.cast(),
                self.limits.stack,
                self.limits.poll_interval,
                self.limits.sleep_interval,
            );
        }
        let _leave = Leave;
        // SAFETY: `Leave` drops after the call. `program` accepts each lifetime, so it cannot keep
        // a value with this one.
        program(unsafe { Python::new() })
    }

    /// Clear the mark of a lost interpreter: its [`Drop`] did not run and cannot run.
    ///
    /// This occurs if the program frees the stack of a coroutine while [`Interpreter::run`] is
    /// suspended on it, or if it forgets the interpreter with [`core::mem::forget`]. After this
    /// call, [`Interpreter::new`] can start a new interpreter. If the program still owns the
    /// interpreter, drop it: this function is then not necessary.
    ///
    /// # Safety
    ///
    /// This function is unsafe because Rust cannot check these conditions:
    ///
    /// - No [`Interpreter`] is in use: each one that exists is lost.
    /// - The program does not use or drop the lost [`Interpreter`] again.
    /// - No code that was in a call of its `run` continues. This applies to the closure, to the
    ///   functions of [`Host`] and to the functions of the modules. Do not resume the coroutine again.
    /// - No other thread calls a function of this type at the same time.
    pub unsafe fn recover() {
        // SAFETY: By the conditions above, no code uses the state of an interpreter now or later.
        unsafe { sys::micropython_stop() };
        ACTIVE.store(false, Ordering::Release);
    }
}

impl Drop for Interpreter<'_> {
    fn drop(&mut self) {
        // SAFETY: This value owns the mark, and `run` is not in progress because it borrows this
        // value. A lost call of `run` never continues. No object is in use after `run`.
        unsafe { sys::micropython_stop() };
        ACTIVE.store(false, Ordering::Release);
    }
}
