//! Run a Python script beside other tasks, on one thread.
//!
//! The interpreter runs on a coroutine. It goes back to the scheduler in `poll` and in `sleep`, so
//! an endless loop or a sleep in the script does not block the other task.
//!
//! ```sh
//! cargo run --example cooperative --features time
//! ```

use std::cell::Cell;
use std::mem::MaybeUninit;
use std::ops::ControlFlow;
use std::time::{Duration, Instant};

use corosensei::{Coroutine, CoroutineResult, Yielder};
use micropython::{Error, Host, Interpreter, Limits};

const SCRIPT: &str = "
import time
print('the script starts')
time.sleep_ms(20)
print('the script waits for the stop')
while True:
    try:
        pass
    except BaseException:
        print('a script cannot catch the stop')
";

struct Task<'program> {
    yielder: &'program Yielder<(), ()>,
    start: Instant,
    stop: &'program Cell<bool>,
}

impl Host for Task<'_> {
    fn write(&mut self, text: &[u8]) {
        print!("{}", String::from_utf8_lossy(text));
    }

    fn monotonic(&mut self) -> u64 {
        self.start.elapsed().as_micros() as u64
    }

    fn sleep(&mut self, microseconds: u32) {
        let end = Instant::now() + Duration::from_micros(microseconds.into());
        while Instant::now() < end {
            self.yielder.suspend(());
        }
    }

    fn poll(&mut self) -> ControlFlow<()> {
        self.yielder.suspend(());
        if self.stop.get() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}

fn main() {
    let stop = std::rc::Rc::new(Cell::new(false));
    let task_stop = stop.clone();

    // The stack of the coroutine has 1 MB. All that belongs to the interpreter is on it.
    let mut script = Coroutine::new(move |yielder: &Yielder<(), ()>, ()| {
        let mut heap = [MaybeUninit::uninit(); 64 * 1024];
        let limits = Limits {
            stack: 256 * 1024,
            poll_interval: 100,
            ..Limits::default()
        };
        let mut interpreter =
            Interpreter::new(&mut heap, limits).expect("no other interpreter is active");
        let mut host = Task {
            yielder,
            start: Instant::now(),
            stop: &task_stop,
        };
        interpreter.run(&mut host, |python| match python.execute(SCRIPT) {
            Err(Error::Abort) => println!("the program stopped the script"),
            result => println!("the script ended: {result:?}"),
        });
    });

    // The scheduler. Let the coroutine come to its end: `Drop` of a suspended coroutine unwinds its
    // stack, and an unwind through the C code stops the process.
    let start = Instant::now();
    let mut turns = 0u32;
    while let CoroutineResult::Yield(()) = script.resume(()) {
        turns += 1;
        if start.elapsed() > Duration::from_millis(50) && !stop.replace(true) {
            println!("the other task had {turns} turns, and it stops the script");
        }
    }
}
