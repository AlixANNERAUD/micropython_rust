//! The functions of `Host`.

use std::cell::Cell;
use std::fmt::Write;

use micropython::*;

use crate::common::*;

/// The smallest host: all other functions have a default.
struct Silent;

impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn silent<R>(program: impl for<'python> FnOnce(Python<'python>) -> R) -> R {
    let _lock = lock();
    let mut heap = heap(65536);
    Interpreter::new(&mut heap, LIMITS)
        .unwrap()
        .run(&mut Silent, program)
}

#[test]
fn defaults() {
    silent(|python| {
        python.execute("print('text')").unwrap();
        let error = python.execute("import missing").unwrap_err();
        assert!(error.is(ExceptionKind::ImportError));

        #[cfg(feature = "import")]
        {
            let error = python.run_file("missing.py", &[]).unwrap_err();
            assert_eq!(
                error.to_string(),
                "OSError: (95, \"can't open missing.py\")"
            );
        }
        #[cfg(feature = "input")]
        {
            let error = python.execute("input()").unwrap_err();
            assert!(error.to_string().starts_with("EOFError"));
        }
        #[cfg(feature = "time")]
        python
            .execute("import time\ntime.sleep(1)\nassert time.ticks_us() == 0")
            .unwrap();
        #[cfg(all(feature = "time", feature = "big-integers"))]
        {
            let error = python.execute("time.time()").unwrap_err();
            assert!(error.is(ExceptionKind::OsError));
        }
    });
}

#[cfg(feature = "input")]
#[test]
fn input() {
    let mut host = TestHost {
        input: b"first\nsecond\n".to_vec(),
        ..TestHost::default()
    };
    with(&mut host, |python| {
        python
            .execute("print([input('? '), input()])\ninput()")
            .unwrap_err()
            .to_string()
    });
    assert_eq!(host.text(), "? ['first', 'second']\n");
}

/// The interpreter calls `poll` after each `NotReady`, so a program can stop a script that waits.
#[cfg(feature = "input")]
#[test]
fn input_that_is_not_ready() {
    let mut host = TestHost {
        input: b"one\n".to_vec(),
        not_ready: (vec!["read_input"], 3),
        ..TestHost::default()
    };
    with(&mut host, |python| {
        python.execute("print(input())").unwrap();
    });
    assert_eq!(host.text(), "one\n");
    assert!(host.polls > 4 * 3);

    let mut host = TestHost {
        not_ready: (vec!["read_input"], usize::MAX),
        polls_before_stop: Some(5),
        ..TestHost::default()
    };
    with(&mut host, |python| {
        let error = python.execute("input()").unwrap_err();
        assert!(matches!(error, Error::Abort), "{error}");
    });
    assert_eq!(host.polls, 6);
}

/// A terminal can send each of the three line ends.
#[cfg(feature = "input")]
#[test]
fn line_ends_of_the_input() {
    let mut host = TestHost {
        input: b"one\r\ntwo\rthree\n\r\n\r\r\n\nend\r".to_vec(),
        ..TestHost::default()
    };
    with(&mut host, |python| {
        python
            .execute("print([input() for _ in range(8)])")
            .unwrap();
    });
    assert_eq!(
        host.text(),
        "['one', 'two', 'three', '', '', '', '', 'end']\n"
    );
}

/// The `\n` after a `\r` can come in the next call of `run`.
#[cfg(feature = "input")]
#[test]
fn line_end_between_two_runs() {
    let mut host = TestHost {
        input: b"one\r\ntwo\r\n".to_vec(),
        ..TestHost::default()
    };
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    for _ in 0..2 {
        interpreter.run(&mut host, |python| {
            python.execute("print(input())").unwrap()
        });
    }
    assert_eq!(host.text(), "one\ntwo\n");
}

#[cfg(feature = "time")]
#[test]
fn time() {
    let mut host = TestHost {
        wall_clock: Some(1_798_600_000),
        ..TestHost::default()
    };
    with(&mut host, |python| {
        python
            .execute(
                "import time\nstart = time.ticks_us()\ntime.sleep_ms(25)\n\
                 print(time.ticks_diff(time.ticks_us(), start))",
            )
            .unwrap();
        #[cfg(feature = "big-integers")]
        python.execute("assert time.time() == 1798600000").unwrap();
    });
    assert_eq!(host.text(), "25000\n");
}

#[cfg(feature = "time")]
type Function = fn(u64) -> u64;

/// A host whose `sleep` returns late or early, or whose clock is not exact.
#[cfg(feature = "time")]
struct Clock {
    now: u64,
    /// The time that a sleep takes, from the time that the script asks for.
    duration: Function,
    /// The time that the clock shows, from the exact time.
    shown: Function,
    /// The time that the interpreter asks for, in each call of `sleep`.
    sleeps: Vec<u32>,
    /// `poll` stops the script after a sleep.
    stop: bool,
}

#[cfg(feature = "time")]
const EXACT: Function = |time| time;

#[cfg(feature = "time")]
impl Clock {
    fn new(duration: Function, shown: Function) -> Self {
        Self {
            now: 5,
            duration,
            shown,
            sleeps: Vec::new(),
            stop: false,
        }
    }

    /// Run a script with this host.
    fn run(&mut self, sleep_interval: u32, script: &str) -> Result<(), String> {
        let _lock = lock();
        let mut heap = heap(65536);
        let limits = Limits {
            sleep_interval,
            ..LIMITS
        };
        Interpreter::new(&mut heap, limits)
            .unwrap()
            .run(self, |python| {
                python.execute(script).map_err(|error| error.to_string())
            })
    }

    fn total(&self) -> u64 {
        self.sleeps.iter().copied().map(u64::from).sum()
    }
}

#[cfg(feature = "time")]
impl Host for Clock {
    fn write(&mut self, _: &[u8]) {}
    fn monotonic(&mut self) -> u64 {
        (self.shown)(self.now)
    }
    fn sleep(&mut self, microseconds: u32) {
        assert!(self.sleeps.len() < 100_000, "the sleep does not end");
        self.sleeps.push(microseconds);
        self.now += (self.duration)(microseconds.into());
    }
    fn poll(&mut self) -> ControlFlow<()> {
        if self.stop && !self.sleeps.is_empty() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    }
}

#[cfg(feature = "time")]
#[test]
fn sleep_measures_the_time() {
    let cases: [(Function, Function, _, _); 7] = [
        (EXACT, EXACT, 1_000_000, 100),
        (|time| time + 1_000, EXACT, 1_001_000, 91),
        (|time| time.div_ceil(2), EXACT, 1_000_000, 212),
        // Clocks with long steps.
        (EXACT, |now| now / 15_625 * 15_625, 1_000_000, 100),
        (EXACT, |now| now / 100_000 * 100_000, 1_000_000, 100),
        // A clock that does not move, and one that goes back: the requested time counts.
        (EXACT, |_| 5, 1_000_000, 100),
        (EXACT, |now| 2_000_000 - now, 1_000_000, 100),
    ];
    for (duration, shown, end, sleeps) in cases {
        let mut host = Clock::new(duration, shown);
        host.run(10_000, "import time\ntime.sleep(1)").unwrap();
        assert_eq!((host.now - 5, host.sleeps.len()), (end, sleeps));
        assert!(host.sleeps.iter().all(|&time| time <= 10_000));
    }
}

#[cfg(feature = "time")]
#[test]
fn default_interval() {
    let interval = Limits::default().sleep_interval;
    let mut host = Clock::new(EXACT, EXACT);
    host.run(interval, "import time\ntime.sleep(1)").unwrap();
    assert_eq!(host.sleeps, [10_000; 100]);
}

#[cfg(feature = "time")]
#[test]
fn one_long_sleep() {
    let mut host = Clock::new(EXACT, EXACT);
    host.run(u32::MAX, "import time\ntime.sleep(1)").unwrap();
    assert_eq!(host.sleeps, [1_000_000]);
}

/// A host that returns early gets a call for the rest, if its clock moves.
#[cfg(feature = "time")]
#[test]
fn early_return() {
    const SCRIPT: &str = "import time\ntime.sleep(1)";
    let half: Function = |time| time.div_ceil(2);
    let mut host = Clock::new(half, EXACT);
    host.run(u32::MAX, SCRIPT).unwrap();
    assert_eq!(host.sleeps[..3], [1_000_000, 500_000, 250_000]);
    assert_eq!(host.now - 5, 1_000_000);

    // Without a clock, the requested time counts: the sleep ends too early.
    let mut host = Clock::new(half, |_| 5);
    host.run(u32::MAX, SCRIPT).unwrap();
    assert_eq!(host.sleeps, [1_000_000]);
    assert_eq!(host.now - 5, 500_000);
}

/// A host wakes for a stop, and `poll` stops the script after the early return.
#[cfg(feature = "time")]
#[test]
fn stop_in_a_long_sleep() {
    let mut host = Clock::new(|_| 1, EXACT);
    host.stop = true;
    let result = host.run(u32::MAX, "import time\ntime.sleep(1000)");
    assert_eq!(result, Err(Error::Abort.to_string()));
    assert_eq!(host.sleeps, [1_000_000_000]);
}

#[cfg(feature = "time")]
#[test]
fn interval_of_zero() {
    let mut host = Clock::new(EXACT, |_| 5);
    host.run(0, "import time\ntime.sleep_us(3)").unwrap();
    assert_eq!(host.sleeps, [1, 1, 1]);
}

/// Times that are larger than the largest interval, also where `usize` has 32 bits.
#[cfg(feature = "time")]
#[test]
fn longest_sleeps() {
    // 1073741823 is the largest small integer of a 32-bit target.
    let mut host = Clock::new(EXACT, EXACT);
    host.run(u32::MAX, "import time\ntime.sleep_ms(1073741823)")
        .unwrap();
    assert_eq!((host.sleeps.len(), host.sleeps[0]), (250, u32::MAX));
    assert_eq!(host.total(), 1_073_741_823_000);
    assert_eq!(host.now - 5, host.total());

    #[cfg(feature = "float")]
    {
        let mut host = Clock::new(EXACT, EXACT);
        host.run(u32::MAX, "import time\ntime.sleep(1e8)").unwrap();
        assert_eq!((host.sleeps.len(), host.sleeps[0]), (23_284, u32::MAX));
        assert_eq!(host.total(), (1e8_f32 * 1e6) as u64);
    }
}

thread_local! {
    static ENTER: Cell<Option<&'static dyn Fn()>> = const { Cell::new(None) };
}

/// Permit [`enter`] to call a function that borrows local variables, during `body`. Crates such as
/// `scoped-tls` give this to a program without `unsafe` code.
fn with_enter(function: &dyn Fn(), body: impl FnOnce()) {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            ENTER.set(None);
        }
    }
    let _reset = Reset;
    // SAFETY: `_reset` removes the reference before this function returns.
    let function = unsafe { std::mem::transmute::<&dyn Fn(), &'static dyn Fn()>(function) };
    ENTER.set(Some(function));
    body();
}

/// A host whose functions use the interpreter.
#[derive(Default)]
struct Enters {
    host: TestHost,
    writes: usize,
    reads: usize,
    polls: usize,
}

fn enter(count: &mut usize) {
    if let Some(function) = ENTER.get() {
        function();
        *count += 1;
    }
}

impl Host for Enters {
    fn write(&mut self, text: &[u8]) {
        enter(&mut self.writes);
        Host::write(&mut self.host, text);
    }
    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }
    fn poll(&mut self) -> Control {
        enter(&mut self.polls);
        Control::Continue
    }
}

impl Files for Enters {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        self.host.status(path)
    }
    fn open(&mut self, path: &str, mode: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.host.open(path, mode)
    }
    fn read(&mut self, file: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        enter(&mut self.reads);
        self.host.read(file, buffer)
    }
    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.host.close(file)
    }
}

/// A function of the host finds a token in a thread-local variable. Each operation gives an error,
/// and the script continues.
#[test]
fn cannot_use_the_interpreter() {
    const SCRIPT: &str = "for i in range(20): print(str(i) * 9, 'text')";
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = Enters::default();
    #[cfg(feature = "import")]
    host.host.files.insert("main.py".to_owned(), SCRIPT);
    interpreter.run(&mut host, |python| {
        let list = python.list([1, 2]).unwrap();
        let operations = || {
            for result in [
                python.execute("print('nested')"),
                python.evaluate("[0] * 1000").map(drop),
                python.object("text").map(drop),
                python.set_global("i", 0),
                python.global("i").map(drop),
                list.call(&[]).map(drop),
                list.attribute("clear").map(drop),
                list.set_item(0, 0),
            ] {
                assert!(matches!(result, Err(Error::Stack)), "{result:?}");
            }
            assert_eq!(list.to_string(), "<unprintable object>");
            // This would make a second exclusive reference to the host.
            write!({ python }, "nested").unwrap_err();
        };
        with_enter(&operations, || {
            python.execute(SCRIPT).unwrap();
            #[cfg(feature = "import")]
            python.run_file("main.py", &[]).unwrap();
            // The program writes, and the function of the host tries to write again.
            writeln!({ python }, "{list}").unwrap();
        });
        assert_eq!(list.to_string(), "[1, 2]");
    });
    assert!(host.writes > 0 && host.polls > 0);
    assert_eq!(host.reads > 0, cfg!(feature = "import"));
    let expected: String = (0..20)
        .map(|i| format!("{} text\n", i.to_string().repeat(9)))
        .collect();
    let count = if cfg!(feature = "import") { 2 } else { 1 };
    assert_eq!(host.host.text(), expected.repeat(count) + "[1, 2]\n");
}
