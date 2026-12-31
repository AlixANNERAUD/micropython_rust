//! Run a Python script beside other tasks, on one thread.
//!
//! The interpreter runs on a coroutine. It goes back to the scheduler in `poll` and in `sleep`, so
//! an endless loop or a sleep in the script does not block the other task. The other task first interrupts
//! the script, as Control+C does, and then stops it.
//!
//! ```sh
//! cargo run --example cooperative --features time
//! ```

use std::cell::Cell;
use std::mem::MaybeUninit;
use std::time::{Duration, Instant};

use corosensei::{Coroutine, CoroutineResult, Yielder};
use micropython::{Control, Error, Host, Interpreter, Limits};

const SCRIPT: &str = "
import time
print('the script starts')
time.sleep_ms(20)
print('the script waits for the interrupt')
while True:
    try:
        while True:
            pass
    except KeyboardInterrupt:
        print('the script caught the interrupt, and continues')
    except BaseException:
        print('a script cannot catch the stop')
";

struct Task<'program> {
    yielder: &'program Yielder<(), ()>,
    start: Instant,
    /// The scheduler writes the next result of `poll` here.
    control: &'program Cell<Control>,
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

    fn poll(&mut self) -> Control {
        self.yielder.suspend(());
        self.control.replace(Control::Continue)
    }
}

fn main() {
    let control = std::rc::Rc::new(Cell::new(Control::Continue));
    let task_control = control.clone();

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
            control: &task_control,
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
    let mut interrupted = false;
    while let CoroutineResult::Yield(()) = script.resume(()) {
        turns += 1;
        let time = start.elapsed();
        if time > Duration::from_millis(100) {
            control.set(Control::Stop);
        } else if time > Duration::from_millis(50) && !interrupted {
            println!("the other task had {turns} turns, and it interrupts the script");
            interrupted = true;
            control.set(Control::Interrupt);
        }
    }
}
