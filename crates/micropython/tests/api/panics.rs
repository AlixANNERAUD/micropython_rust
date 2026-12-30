//! A panic in a function that C calls stops the process. It must not unwind into C.

use std::fmt;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;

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

fn panic_in(case: &str) {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.register(&MODULE).unwrap();
    interpreter.run(&mut Panics, |python| match case {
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
    for case in ["the host", "the function", "the formatter"] {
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
