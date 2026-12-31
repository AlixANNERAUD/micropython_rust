//! An interpreter that stays between two calls from the page. An error of the engine can interrupt a
//! call at any place, and the page can then call again.

use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::common::*;
use crate::log;
use micropython_sys::*;

/// A call is between `micropython_enter` and `micropython_leave`.
static INSIDE: AtomicBool = AtomicBool::new(false);

unsafe extern "C" {
    static mp_state_ctx: u8;
}

/// The state of MicroPython, for the access check.
#[unsafe(no_mangle)]
extern "C" fn state_address() -> *const u8 {
    &raw const mp_state_ctx
}

const DEFINITIONS: &str = "
import json
def f(n):
    return [n, str(n)] if n == 0 else [n, sorted([f(n - 1), f(n - 1)], key=str)]
def check():
    t = f(5)
    assert json.loads(json.dumps(t)) == t
";

/// Start the interpreter again. The heap stays until the end of the instance.
#[unsafe(no_mangle)]
extern "C" fn start_session() {
    let heap = Box::leak(vec![MaybeUninit::uninit(); 64 * 1024].into_boxed_slice());
    assert_eq!(start(heap), OK);
    run(&mut Host::default(), STACK_LIMIT, || {
        execute(DEFINITIONS).unwrap();
    });
}

/// The page throws an error for this text.
static THROW: Function = Function(|_| {
    log("throw");
    Ok(None)
});

/// Run a script. The result is its status.
#[unsafe(no_mangle)]
extern "C" fn call_session() -> i32 {
    call(|| execute("check()"))
}

/// Call `THROW` while `sorted` holds its list.
#[unsafe(no_mangle)]
extern "C" fn throw_in_session() -> i32 {
    call(|| {
        set_global("throw", &Handle::function(&THROW)?)?;
        execute("sorted([2, 1], key=throw)")
    })
}

fn call(script: fn() -> Outcome) -> i32 {
    let mut host = Host::default();
    let mut top = 0usize;
    // SAFETY: The table is static, and the host is valid until `leave`. The C frames of `script` are
    // below this frame, because the function is not inlined.
    unsafe {
        micropython_enter(
            &FUNCTIONS,
            (&raw mut host).cast(),
            (&raw mut top).cast(),
            STACK_LIMIT,
            1,
            10_000,
        );
    }
    INSIDE.store(true, Ordering::Relaxed);
    let status = status(script);
    // SAFETY: A text of 0 bytes is valid. The function must give the same answer as the script.
    let can_write = unsafe { micropython_write_output("".as_ptr(), 0) };
    assert_eq!(can_write, status == OK);
    INSIDE.store(false, Ordering::Relaxed);
    // SAFETY: No handle exists.
    unsafe { micropython_leave() };
    status
}

#[inline(never)]
fn status(script: fn() -> Outcome) -> i32 {
    script().map_or_else(|failure| failure.status, |_| OK)
}

/// Leave after an interrupted call, as code does that runs during an unwind.
#[unsafe(no_mangle)]
extern "C" fn leave_session() {
    // SAFETY: No handle is in use.
    unsafe { micropython_leave() };
}

#[unsafe(no_mangle)]
extern "C" fn is_inside() -> bool {
    INSIDE.load(Ordering::Relaxed)
}
