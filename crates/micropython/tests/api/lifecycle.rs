//! Start, stop and start again.

use std::ops::ControlFlow;
#[cfg(panic = "unwind")]
use std::panic::{AssertUnwindSafe, catch_unwind};

use micropython::*;

use crate::common::*;

#[test]
fn one_interpreter_at_a_time() {
    let _lock = lock();
    let (mut first, mut second) = (heap(65536), heap(65536));
    let interpreter = Interpreter::new(&mut first, LIMITS).unwrap();
    assert_eq!(
        Interpreter::new(&mut second, LIMITS).unwrap_err(),
        SetupError::AlreadyActive
    );
    // Also on another thread.
    #[cfg(not(target_family = "wasm"))]
    {
        let error = std::thread::scope(|scope| {
            scope
                .spawn(|| Interpreter::new(&mut second, LIMITS).unwrap_err())
                .join()
                .unwrap()
        });
        assert_eq!(error, SetupError::AlreadyActive);
    }
    drop(interpreter);
    Interpreter::new(&mut second, LIMITS).unwrap();
}

fn assert_active() {
    let error = Interpreter::new(&mut heap(65536), LIMITS).unwrap_err();
    assert_eq!(error, SetupError::AlreadyActive);
}

/// A function that C calls cannot start a second interpreter.
#[test]
fn no_second_interpreter_during_a_script() {
    struct Starts(usize);
    impl Host for Starts {
        fn write(&mut self, _: &[u8]) {
            assert_active();
            self.0 += 1;
        }
        fn poll(&mut self) -> ControlFlow<()> {
            assert_active();
            ControlFlow::Continue(())
        }
    }
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "start",
            Value::Function(Function(&|python, _| {
                assert_active();
                python.object(5)
            })),
        )],
    };
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.register(&MODULE).unwrap();
    let mut host = Starts(0);
    interpreter.run(&mut host, |python| {
        python
            .execute("import host\nassert host.start() == 5\nprint('text')")
            .unwrap();
    });
    assert!(host.0 > 0);
}

/// A new interpreter knows nothing of the previous one, and it can use the same heap.
#[test]
fn one_after_the_other() {
    let _lock = lock();
    let mut heap = heap(65536);
    for _ in 0..3 {
        let mut host = TestHost::default();
        let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
        interpreter.run(&mut host, |python| {
            assert!(python.global("name").unwrap().is_none());
            python.execute("name = 'text'\nprint(name)").unwrap();
        });
        assert_eq!(host.text(), "text\n");
    }
}

/// Global names stay from one `run` to the next.
#[test]
fn run_again() {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let host = &mut TestHost::default();
    interpreter.run(host, |python| python.execute("name = 40").unwrap());
    let sum = interpreter.run(host, |python| {
        python.evaluate("name + 2").unwrap().to_string()
    });
    assert_eq!(sum, "42");
}

#[test]
fn setup_errors() {
    let _lock = lock();
    for size in 0..6 * 16 {
        assert_eq!(
            Interpreter::new(&mut heap(size), LIMITS).unwrap_err(),
            SetupError::OutOfMemory
        );
    }
    let limits = Limits { stack: 0, ..LIMITS };
    assert_eq!(
        Interpreter::new(&mut heap(65536), limits).unwrap_err(),
        SetupError::StackTooSmall
    );
    // After an error, the next interpreter can start.
    Interpreter::new(&mut heap(65536), LIMITS).unwrap();
}

#[test]
fn default_limits() {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, Limits::default()).unwrap();
    let mut host = TestHost::default();
    interpreter.run(&mut host, |python| {
        python
            .execute("print(sorted([3, 1, 2], key=lambda item: -item))")
            .unwrap();
    });
    assert_eq!(host.text(), "[3, 2, 1]\n");
}

/// A panic in the program of `run` unwinds, and the interpreter stays usable.
#[cfg(panic = "unwind")]
#[test]
fn panic_in_run() {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = TestHost::default();
    for _ in 0..3 {
        let result = catch_unwind(AssertUnwindSafe(|| {
            interpreter.run(&mut host, |python| {
                python.execute("list = [1, 2, 3]").unwrap();
                std::mem::forget(python.global("list").unwrap());
                panic!("expected");
            })
        }));
        assert_eq!(*result.unwrap_err().downcast::<&str>().unwrap(), "expected");
    }
    interpreter.run(&mut host, |python| {
        python.execute("print(list)").unwrap();
    });
    assert_eq!(host.text(), "[1, 2, 3]\n");
}

/// The mark of a forgotten interpreter stays, until the program calls `recover`.
#[test]
fn forgotten_interpreter() {
    let _lock = lock();
    let mut heap = heap(65536);
    std::mem::forget(Interpreter::new(&mut heap, LIMITS).unwrap());
    heap.fill(std::mem::MaybeUninit::new(0xff));
    assert_eq!(
        Interpreter::new(&mut heap, LIMITS).unwrap_err(),
        SetupError::AlreadyActive
    );
    // SAFETY: The program forgot the interpreter, and `run` is not in progress.
    unsafe { Interpreter::recover() };
    Interpreter::new(&mut heap, LIMITS).unwrap();
}
