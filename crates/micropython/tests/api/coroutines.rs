//! The interpreter on a coroutine, and other stacks.

use std::cell::Cell;
use std::fmt::Write;
use std::mem::MaybeUninit;

use corosensei::stack::{DefaultStack, Stack, StackPointer};
use corosensei::{Coroutine, CoroutineResult, ScopedCoroutine, Yielder, on_stack};
use micropython::*;

use crate::common::*;

struct Cooperative<'yielder> {
    yielder: &'yielder Yielder<(), ()>,
    output: Vec<u8>,
}

impl Host for Cooperative<'_> {
    fn write(&mut self, text: &[u8]) {
        self.yielder.suspend(());
        self.output.extend_from_slice(text);
    }
    fn poll(&mut self) -> Control {
        self.yielder.suspend(());
        Control::Continue
    }
}

/// Stops a script after 100 polls, and suspends the coroutine at each output.
struct Stopping<'yielder> {
    yielder: &'yielder Yielder<(), ()>,
    polls: u32,
}

impl Host for Stopping<'_> {
    fn write(&mut self, _: &[u8]) {
        self.yielder.suspend(());
    }
    fn poll(&mut self) -> Control {
        self.polls += 1;
        if self.polls < 100 {
            Control::Continue
        } else {
            Control::Stop
        }
    }
}

/// The complete interpreter runs on a coroutine, and each call of the host suspends it.
#[test]
fn on_a_coroutine() {
    let _lock = lock();
    let mut coroutine = Coroutine::new(|yielder, ()| {
        let mut heap = heap(65536);
        let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
        let mut host = Cooperative {
            yielder,
            output: Vec::new(),
        };
        interpreter.run(&mut host, |python| {
            python
                .execute("a = [str(i) for i in range(50)]\nprint(len(a), a[-1])")
                .unwrap();
        });
        host.output
    });
    let mut other_heap = heap(65536);
    let mut count = 0;
    let output = loop {
        match coroutine.resume(()) {
            CoroutineResult::Yield(()) => count += 1,
            CoroutineResult::Return(output) => break output,
        }
        // The program continues, but it cannot start a second interpreter.
        assert_eq!(
            Interpreter::new(&mut other_heap, LIMITS).unwrap_err(),
            SetupError::AlreadyActive
        );
    };
    assert_eq!(output, b"50 49\n");
    assert!(count > 50);
}

/// The collector cannot scan another stack, so each operation on it gives an error.
#[test]
fn another_stack() {
    with(&mut TestHost::default(), |python| {
        let object = python.object("text").unwrap();
        on_stack(DefaultStack::default(), || {
            assert!(matches!(python.execute("1"), Err(Error::Stack)));
            assert!(matches!(python.object(1), Err(Error::Stack)));
            assert!(matches!(object.call(&[]), Err(Error::Stack)));
            assert_eq!(object.to_string(), "<unprintable object>");
            writeln!({ python }, "text").unwrap_err();
            // These functions do not start the collector.
            assert_eq!(object.as_str(), Some("text"));
            assert_eq!(object.type_name(), "str");
        });
        // Also in a function that Python calls.
        python.execute("1 + 1").unwrap();
        // And an object can end there.
        on_stack(DefaultStack::default(), move || drop(object));
    });
}

/// With the largest limit, the check still refuses a stack above the one of `run`.
#[test]
fn a_stack_above() {
    let _lock = lock();
    let mut stacks = [DefaultStack::default(), DefaultStack::default()];
    stacks.sort_by_key(|stack| stack.base());
    let [low, high] = stacks;
    let mut heap = heap(65536);
    let limits = Limits {
        stack: usize::MAX,
        ..LIMITS
    };
    let mut interpreter = Interpreter::new(&mut heap, limits).unwrap();
    on_stack(low, || {
        interpreter.run(&mut TestHost::default(), |python| {
            on_stack(high, || {
                assert!(matches!(python.object(1), Err(Error::Stack)));
            });
            python.execute("1 + 1").unwrap();
        });
    });
}

/// The same in a function of a module, which is between two C frames.
#[test]
fn another_stack_in_a_function() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "away",
            Value::Function(Function(&|_, arguments| {
                let function = arguments.get(0)?;
                on_stack(DefaultStack::default(), || {
                    assert!(matches!(function.call(&[]), Err(Error::Stack)));
                });
                function.call(&[])
            })),
        )],
    };
    with_module(&mut TestHost::default(), &MODULE, |python| {
        let result = python
            .evaluate("__import__('host').away(lambda: 5)")
            .unwrap();
        assert_eq!(result.extract::<i32>().unwrap(), 5);
    });
}

/// A stack that is an array in the frame of the program.
struct ArrayStack(StackPointer);

// SAFETY: The test has an array of `ArrayStack::SIZE` bytes below the address, and uses it for one
// coroutine at a time.
unsafe impl Stack for ArrayStack {
    fn base(&self) -> StackPointer {
        self.0
    }
    fn limit(&self) -> StackPointer {
        StackPointer::new(self.0.get() - Self::SIZE).unwrap()
    }
}

impl ArrayStack {
    const SIZE: usize = 128 * 1024;
}

thread_local! {
    static ARRAY: Cell<Option<StackPointer>> = const { Cell::new(None) };
}

/// This stack is in the range of `run`, but above the C frames that wait. The collector would not read
/// them.
#[test]
fn a_stack_in_the_range() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "away",
            Value::Function(Function(&|_, arguments| {
                let function = arguments.get(0)?;
                on_stack(ArrayStack(ARRAY.get().unwrap()), || {
                    assert!(matches!(function.call(&[]), Err(Error::Stack)));
                });
                function.call(&[])
            })),
        )],
    };
    // In the frame of `run`, the array could be above the variable that marks the top of the stack.
    #[inline(never)]
    fn program(python: Python) {
        let mut array = [MaybeUninit::<u128>::uninit(); ArrayStack::SIZE / 16];
        ARRAY.set(StackPointer::new(array.as_mut_ptr_range().end.addr()));
        let result = python
            .evaluate("__import__('host').away(lambda: 5)")
            .unwrap();
        assert_eq!(result.extract::<i32>().unwrap(), 5);
        // Without C frames that wait, the collector reads all frames.
        let stack = ArrayStack(ARRAY.get().unwrap());
        on_stack(stack, || python.execute("1 + 1").unwrap());
    }
    with_module(&mut TestHost::default(), &MODULE, program);
}

thread_local! {
    static YIELDER: Cell<*const Yielder<(), ()>> = const { Cell::new(std::ptr::null()) };
}

/// Suspend the coroutine that runs.
fn suspend() {
    let yielder = YIELDER.get();
    // SAFETY: The coroutine that runs set the pointer, at its start or below, so its yielder is alive.
    unsafe { &*yielder }.suspend(());
    YIELDER.set(yielder);
}

struct Suspending;

impl Host for Suspending {
    fn write(&mut self, _: &[u8]) {
        suspend();
    }
}

impl std::fmt::Write for Suspending {
    fn write_str(&mut self, _: &str) -> std::fmt::Result {
        suspend();
        Ok(())
    }
}

/// The calls that two coroutines suspend, the first one first.
pub const TWO_CALLS: [&str; 3] = [
    "script and script",
    "script and output",
    "formatter and output",
];

#[test]
fn two_coroutines() {
    for calls in TWO_CALLS {
        suspend_two(calls, false);
    }
}

/// Two coroutines are suspended in functions of the program. In the wrong order, the first one continues
/// first. Its call would then use the state of the second one.
pub fn suspend_two(calls: &str, wrong_order: bool) {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "suspend",
            Value::Function(Function(&|python, _| {
                // The function does not use the interpreter after the suspension.
                let result = python.none();
                suspend();
                result
            })),
        )],
    };
    // As in `a_stack_in_the_range`, the arrays must not be in the frame of `run`.
    #[inline(never)]
    fn program(python: Python, calls: &str, wrong_order: bool) {
        let script = || {
            let script = "import host\nhost.suspend()\nmissing";
            let error = python.execute(script).unwrap_err();
            assert!(error.to_string().contains("NameError"), "{error}");
        };
        let output = || write!({ python }, "text").unwrap();
        let formatter = || write!(Suspending, "{}", python.object("text").unwrap()).unwrap();
        let bodies: [&dyn Fn(); 2] = match calls {
            "script and script" => [&script, &script],
            "script and output" => [&script, &output],
            _ => [&formatter, &output],
        };
        let mut arrays = [[MaybeUninit::<u128>::uninit(); ArrayStack::SIZE / 16]; 2];
        let [low, high] = &mut arrays;
        let [first, second] = [(high, bodies[0]), (low, bodies[1])].map(|(array, body)| {
            let stack = ArrayStack(StackPointer::new(array.as_mut_ptr_range().end.addr()).unwrap());
            ScopedCoroutine::with_stack(stack, move |yielder: &Yielder<(), ()>, ()| {
                YIELDER.set(yielder);
                body();
            })
        });
        first.scope(|mut first| {
            second.scope(|mut second| {
                first.resume(()).as_yield().unwrap();
                second.resume(()).as_yield().unwrap();
                if wrong_order {
                    eprintln!("in {calls}");
                } else {
                    second.resume(()).as_return().unwrap();
                }
                first.resume(()).as_return().unwrap();
            });
        });
    }
    let _lock = lock();
    let mut heap = heap(65536);
    let limits = Limits {
        stack: 1024 * 1024,
        ..LIMITS
    };
    let mut interpreter = Interpreter::new(&mut heap, limits).unwrap();
    interpreter.register(&MODULE).unwrap();
    interpreter.run(&mut Suspending, |python| {
        program(python, calls, wrong_order)
    });
}

/// The program frees the stack of a coroutine on which a script runs.
#[test]
fn lost_interpreter() {
    let _lock = lock();
    static mut HEAP: [MaybeUninit<u8>; 65536] = [MaybeUninit::uninit(); 65536];
    let mut coroutine = Coroutine::new(|yielder: &Yielder<(), ()>, ()| {
        // SAFETY: Only this coroutine uses the heap.
        let heap = unsafe { (&raw mut HEAP).as_mut() }.unwrap();
        let mut interpreter = Interpreter::new(heap, LIMITS).unwrap();
        let mut host = Cooperative {
            yielder,
            output: Vec::new(),
        };
        interpreter.run(&mut host, |python| {
            python.execute("while True: pass").unwrap();
        });
    });
    for _ in 0..10 {
        assert!(matches!(coroutine.resume(()), CoroutineResult::Yield(())));
    }
    // SAFETY: The frames of the coroutine own a vector without memory, and borrow only the heap.
    unsafe { coroutine.force_reset() };
    let mut heap = heap(65536);
    assert_eq!(
        Interpreter::new(&mut heap, LIMITS).unwrap_err(),
        SetupError::AlreadyActive
    );
    // SAFETY: The coroutine cannot run again.
    unsafe { Interpreter::recover() };
    let mut host = TestHost::default();
    Interpreter::new(&mut heap, LIMITS)
        .unwrap()
        .run(&mut host, |python| python.execute("print('new')").unwrap());
    assert_eq!(host.text(), "new\n");
}

/// The program forgets a coroutine on which `run` is suspended, and it still owns the interpreter.
/// Safe code cannot do this: a coroutine that borrows the interpreter is not `'static`.
fn lost_run(source: &'static str, stop: bool) {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "write_after_stop",
            Value::Function(Function(&|mut python, _| {
                assert!(matches!(
                    python.execute("while True: pass"),
                    Err(Error::Abort)
                ));
                python.write_str("suspended").unwrap();
                python.none()
            })),
        )],
    };
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.register(&MODULE).unwrap();
    let pointer = (&raw mut interpreter).cast::<Interpreter<'static>>();
    let mut coroutine = Coroutine::new(move |yielder: &Yielder<(), ()>, ()| {
        let mut cooperative = Cooperative {
            yielder,
            output: Vec::new(),
        };
        let mut stopping = Stopping { yielder, polls: 0 };
        let host: &mut dyn Host = if stop {
            &mut stopping
        } else {
            &mut cooperative
        };
        // SAFETY: The interpreter is alive while the coroutine runs, and nothing else uses it then.
        unsafe { &mut *pointer }.run(host, |python| {
            python.execute(source).unwrap();
            yielder.suspend(());
        });
    });
    assert!(matches!(coroutine.resume(()), CoroutineResult::Yield(())));
    std::mem::forget(coroutine);

    for _ in 0..2 {
        interpreter.run(&mut TestHost::default(), |python| {
            assert!(matches!(python.execute("1"), Err(Error::Stack)));
            assert!(matches!(python.object(1), Err(Error::Stack)));
            assert!(matches!(python.global("a"), Err(Error::Stack)));
            assert!(write!({ python }, "lost").is_err());
        });
        assert_eq!(
            interpreter.register(&MODULE),
            Err(SetupError::StackTooSmall)
        );
    }
    drop(interpreter);
    let mut heap = self::heap(65536);
    let mut host = TestHost::default();
    Interpreter::new(&mut heap, LIMITS)
        .unwrap()
        .run(&mut host, |python| python.execute("print('new')").unwrap());
    assert_eq!(host.text(), "new\n");
}

#[test]
fn run_lost_in_a_script() {
    lost_run("while True: pass", false);
}

#[test]
fn run_lost_between_two_scripts() {
    lost_run("", false);
}

/// The stop is in progress when the program loses the call.
#[test]
fn run_lost_during_a_stop() {
    lost_run("import host\nhost.write_after_stop()", true);
}
