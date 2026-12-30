//! The interpreter on a coroutine, and other stacks.

use std::fmt::Write;
use std::mem::MaybeUninit;
use std::ops::ControlFlow;

use corosensei::stack::{DefaultStack, Stack};
use corosensei::{Coroutine, CoroutineResult, Yielder, on_stack};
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
    fn poll(&mut self) -> ControlFlow<()> {
        self.yielder.suspend(());
        ControlFlow::Continue(())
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
