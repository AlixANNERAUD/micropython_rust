//! The safe API of `micropython` on an emulated microcontroller.
//!
//! Each test prints one line that starts with `pass` or `FAIL`. The exit code of the emulator is 0
//! if all tests passed. A panic also gives a `FAIL` line, and the code 2. On Arm and RISC-V, a
//! processor fault gives a `FAIL` line and the code 3.

#![no_std]
#![no_main]

mod platform;
mod text;

use core::mem::MaybeUninit;
use core::ops::ControlFlow;
use core::sync::atomic::{AtomicU32, Ordering};

use micropython::*;

use platform::println;
use text::Text;

/// The line of the check that failed.
type Check = Result<(), u32>;

macro_rules! check {
    ($condition:expr) => {
        if !$condition {
            return Err(line!());
        }
    };
}

/// The value of a result. An error is printed, and it is a failed check.
macro_rules! ok {
    ($result:expr) => {
        match $result {
            Ok(value) => value,
            Err(error) => {
                println!("{error}");
                return Err(line!());
            }
        }
    };
}

/// The output of a script, and the calls of `poll`.
struct Console {
    output: Text,
    /// `poll` stops the script after this number of calls.
    polls_left: u32,
}

impl Console {
    fn new() -> Self {
        Self {
            output: Text::new(),
            polls_left: u32::MAX,
        }
    }
}

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        self.output.push(text);
    }

    fn poll(&mut self) -> ControlFlow<()> {
        match self.polls_left.checked_sub(1) {
            Some(left) => {
                self.polls_left = left;
                ControlFlow::Continue(())
            }
            None => ControlFlow::Break(()),
        }
    }
}

/// The stack is larger than the default, for the tests with deep calls.
const LIMITS: Limits = Limits {
    stack: 32 * 1024,
    poll_interval: 16,
};

type Heap = [MaybeUninit<u8>];

type Test = (&'static str, fn(&mut Heap) -> Check);

/// Start an interpreter with the module `nest`, and run `program` in it.
fn with(
    heap: &mut Heap,
    console: &mut Console,
    program: impl for<'python> FnOnce(Python<'python>) -> Check,
) -> Check {
    let mut interpreter = ok!(Interpreter::new(heap, LIMITS));
    ok!(interpreter.register(&NEST));
    interpreter.run(console, program)
}

// The module `nest`: Rust functions between two levels of Python.

/// The number of Rust functions that received `Error::Abort`.
static ABORTS: AtomicU32 = AtomicU32::new(0);

/// `nest.call(function)`
fn call<'python>(
    _: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let result = arguments.get(0)?.call(&[]);
    if matches!(result, Err(Error::Abort)) {
        ABORTS.fetch_add(1, Ordering::Relaxed);
    }
    result
}

const NEST: Module = Module {
    name: "nest",
    entries: &[("call", Value::Function(Function(&call)))],
};

// The tests.

fn script_prints(heap: &mut Heap) -> Check {
    let mut console = Console::new();
    with(heap, &mut console, |python| {
        ok!(python.execute("for word in ['one', 'three']:\n    print(word, len(word))"));
        Ok(())
    })?;
    check!(console.output.bytes() == b"one 3\nthree 5\n");
    Ok(())
}

fn exception_has_its_type(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        let result = python.execute("def f():\n    raise ValueError('too large')\nf()");
        let Err(error) = result else {
            return Err(line!());
        };
        check!(error.is(ExceptionKind::ValueError));
        check!(!error.is(ExceptionKind::TypeError));
        check!(Text::format(format_args!("{error}")).bytes() == b"ValueError: too large");
        Ok(())
    })
}

fn poll_stops_nested_calls(heap: &mut Heap) -> Check {
    let mut console = Console::new();
    let mut interpreter = ok!(Interpreter::new(heap, LIMITS));
    ok!(interpreter.register(&NEST));
    console.polls_left = 50;
    ABORTS.store(0, Ordering::Relaxed);
    interpreter.run(&mut console, |python| {
        let result = python.execute(
            "import nest
def spin():
    while True:
        pass
def inner():
    nest.call(spin)
def middle():
    try:
        nest.call(inner)
    except BaseException:
        print('caught')
    finally:
        print('finally')
nest.call(middle)",
        );
        check!(matches!(result, Err(Error::Abort)));
        Ok(())
    })?;
    check!(ABORTS.load(Ordering::Relaxed) == 3);
    check!(console.output.bytes().is_empty());
    console.polls_left = u32::MAX;
    interpreter.run(&mut console, |python| {
        let value = ok!(python.evaluate("nest.call(lambda: 6 * 7)"));
        check!(ok!(value.extract::<i32>()) == 42);
        Ok(())
    })
}

/// Much garbage. A heap of this test does not hold it, so the collector runs.
const CHURN: &str = "for i in range(400):
    garbage = [str(i) * 16, [i] * 8, {i: str(i)}]";

/// A new string in the heap, and its text.
fn numbered<'python>(python: Python<'python>, number: u32) -> Result<Object<'python>, u32> {
    let object = python.evaluate(Text::format(format_args!("'object {number} ' * 3")).as_str());
    Ok(ok!(object))
}

fn is_numbered(object: &Object, number: u32) -> Check {
    let expected = Text::format(format_args!(
        "object {number} object {number} object {number} "
    ));
    check!(object.as_str().map(str::as_bytes) == Some(expected.bytes()));
    Ok(())
}

/// Hold objects in the frame of each level, and collect at the deepest one.
#[inline(never)]
fn hold_in_frames<'python>(python: Python<'python>, depth: u32) -> Check {
    let first = numbered(python, 100 + depth)?;
    let second = numbered(python, 200 + depth)?;
    if depth == 0 {
        ok!(python.execute(CHURN));
    } else {
        hold_in_frames(python, depth - 1)?;
    }
    is_numbered(&first, 100 + depth)?;
    is_numbered(&second, 200 + depth)
}

struct Held<'python> {
    name: Object<'python>,
    pair: (Object<'python>, Option<Object<'python>>),
}

/// The handles here are on the stack and in registers, where the collector also finds their objects
/// without the list of the cells. The host tests cover this list, with handles in `Box` and `Vec`
/// (`crates/micropython/tests/api/handles.rs`).
fn objects_stay_alive(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        let local = numbered(python, 1)?;
        let array = [
            numbered(python, 2)?,
            numbered(python, 3)?,
            numbered(python, 4)?,
        ];
        let held = Held {
            name: numbered(python, 5)?,
            pair: (numbered(python, 6)?, Some(numbered(python, 7)?)),
        };
        let list = ok!(python.list([8, 9, 10]));
        ok!(python.execute(CHURN));
        hold_in_frames(python, 6)?;
        is_numbered(&local, 1)?;
        for (number, object) in (2..).zip(&array) {
            is_numbered(object, number)?;
        }
        is_numbered(&held.name, 5)?;
        is_numbered(&held.pair.0, 6)?;
        is_numbered(held.pair.1.as_ref().ok_or(line!())?, 7)?;
        check!(Text::format(format_args!("{list}")).bytes() == b"[8, 9, 10]");
        Ok(())
    })
}

fn recursion_gives_an_error(heap: &mut Heap) -> Check {
    with(heap, &mut Console::new(), |python| {
        for source in [
            "def f():\n    f()\nf()",
            "import nest\ndef g():\n    nest.call(g)\ng()",
        ] {
            let result = python.execute(source);
            check!(matches!(result, Err(ref error) if error.is(ExceptionKind::RuntimeError)));
            let value = ok!(python.evaluate("6 * 7"));
            check!(ok!(value.extract::<i32>()) == 42);
        }
        Ok(())
    })
}

fn start_stop_start(heap: &mut Heap) -> Check {
    let mut second = [MaybeUninit::uninit(); 4096];
    for _ in 0..3 {
        let mut interpreter = ok!(Interpreter::new(heap, LIMITS));
        check!(matches!(
            Interpreter::new(&mut second, LIMITS),
            Err(SetupError::AlreadyActive)
        ));
        interpreter.run(&mut Console::new(), |python| {
            check!(ok!(python.global("marker")).is_none());
            ok!(python.set_global("marker", 1));
            Ok(())
        })?;
    }
    Ok(())
}

fn program() -> i32 {
    let mut heap = [MaybeUninit::uninit(); 48 * 1024];
    let tests: &[Test] = &[
        ("a script prints", script_prints),
        ("an exception has its type", exception_has_its_type),
        (
            "poll stops nested Rust and Python calls",
            poll_stops_nested_calls,
        ),
        ("objects that Rust holds stay alive", objects_stay_alive),
        ("deep recursion gives an error", recursion_gives_an_error),
        ("start, stop, start", start_stop_start),
    ];
    let mut failures = 0;
    for (name, test) in tests {
        match test(&mut heap) {
            Ok(()) => println!("pass: {name}"),
            Err(line) => {
                println!("FAIL: {name}: line {line}");
                failures += 1;
            }
        }
    }
    println!("{failures} failures");
    i32::from(failures != 0)
}
