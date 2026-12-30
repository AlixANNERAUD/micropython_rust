//! A panic in a function that C calls stops the process. It must not unwind into C.

use std::fmt;
use std::ops::ControlFlow;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

use corosensei::{Coroutine, Yielder};
use micropython::*;

use crate::common::*;

/// This variable selects the case in the child process.
const CASE: &str = "MICROPYTHON_TEST_PANIC";

struct Panics;

impl Host for Panics {
    fn write(&mut self, _: &[u8]) {
        panic!("in the host");
    }
}

impl fmt::Write for Panics {
    fn write_str(&mut self, _: &str) -> fmt::Result {
        panic!("in the formatter");
    }
}

const MODULE: Module = Module {
    name: "host",
    entries: &[(
        "panic",
        Value::Function(Function(&|_, _| panic!("in the function"))),
    )],
};

struct Suspends<'yielder>(&'yielder Yielder<(), ()>);

impl Host for Suspends<'_> {
    fn write(&mut self, _: &[u8]) {}
    fn poll(&mut self) -> ControlFlow<()> {
        self.0.suspend(());
        ControlFlow::Continue(())
    }
}

/// The end of a suspended coroutine unwinds its stack, which has frames of C.
fn drop_a_coroutine() {
    let mut coroutine = Coroutine::new(|yielder, ()| {
        with_host(&mut Suspends(yielder), |python| {
            python.execute("while True: pass").unwrap();
        });
    });
    coroutine.resume(()).as_yield().unwrap();
    drop(coroutine);
}

fn with_host(host: &mut dyn Host, program: impl FnOnce(Python)) {
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.register(&MODULE).unwrap();
    interpreter.run(host, program);
}

fn panic_in(case: &str) {
    let _lock = lock();
    if case == "a function that cannot unwind" {
        return drop_a_coroutine();
    }
    with_host(&mut Panics, |python| match case {
        "the host" => python.execute("print(1)").unwrap(),
        "the function" => python.execute("import host\nhost.panic()").unwrap(),
        _ => python
            .execute("missing")
            .unwrap_err()
            .write_traceback(&mut Panics)
            .unwrap(),
    });
}

#[test]
fn stops_the_process() {
    if let Ok(case) = std::env::var(CASE) {
        // The parent process expects that this does not return and does not unwind.
        let _ = std::panic::catch_unwind(|| panic_in(&case));
        std::process::exit(0);
    }
    for case in [
        "the host",
        "the function",
        "the formatter",
        "a function that cannot unwind",
    ] {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "panics::stops_the_process", "--nocapture"])
            .env(CASE, case)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&output.stderr);
        assert!(text.contains(&format!("in {case}")), "{text}");
        assert_eq!(output.status.signal(), Some(6), "{case}: {text}");
    }
}
