//! The module `random` and `os.urandom`.

use micropython::*;

use crate::common::*;

/// A host with random numbers: the bytes are `first`, `first + 1` and so on.
#[derive(Default)]
struct Numbers {
    first: u8,
    /// The length of the buffer of each call of `random`.
    calls: Vec<usize>,
    /// `random` gives this error.
    error: Option<ErrorNumber>,
    /// Each call of `random` gives `NOT_READY` this number of times first.
    not_ready: usize,
    waited: usize,
    polls: usize,
    /// `poll` stops the script after this number of calls.
    polls_before_stop: Option<usize>,
    /// `poll` gives `Interrupt` at this call.
    interrupt: Option<usize>,
    output: Vec<u8>,
}

impl Numbers {
    fn new(first: u8) -> Self {
        Self {
            first,
            ..Self::default()
        }
    }

    fn text(&self) -> &str {
        std::str::from_utf8(&self.output).unwrap()
    }
}

impl Host for Numbers {
    fn write(&mut self, text: &[u8]) {
        self.output.extend_from_slice(text);
    }
    fn random(&mut self, buffer: &mut [u8]) -> Result<(), ErrorNumber> {
        self.calls.push(buffer.len());
        if let Some(error) = self.error {
            return Err(error);
        }
        if self.waited < self.not_ready {
            self.waited += 1;
            return Err(ErrorNumber::NOT_READY);
        }
        self.waited = 0;
        for (index, byte) in buffer.iter_mut().enumerate() {
            *byte = self.first.wrapping_add(index as u8);
        }
        Ok(())
    }
    fn poll(&mut self) -> Control {
        self.polls += 1;
        match self.polls_before_stop {
            Some(count) if self.polls > count => Control::Stop,
            _ if self.interrupt == Some(self.polls) => Control::Interrupt,
            _ => Control::Continue,
        }
    }
}

/// A host with no function but `write`.
struct Silent;

impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

/// Run a program with a new interpreter.
fn start<R>(host: &mut dyn Host, program: impl for<'python> FnOnce(Python<'python>) -> R) -> R {
    let _lock = lock();
    let mut heap = heap(256 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(host, program)
}

/// Run a script with a new interpreter. The error is the line of the type and the message.
fn execute(host: &mut dyn Host, script: &str) -> Result<(), String> {
    start(host, |python| {
        python.execute(script).map_err(|error| error.to_string())
    })
}

/// The first numbers of a new interpreter.
const SCRIPT: &str = "import random\nprint(random.getrandbits(32), random.getrandbits(32))";

fn first_numbers(first: u8) -> String {
    let mut host = Numbers::new(first);
    execute(&mut host, SCRIPT).unwrap();
    host.text().to_owned()
}

#[test]
fn same_seed() {
    let one = first_numbers(1);
    assert_eq!(first_numbers(1), one);
    assert_ne!(first_numbers(2), one);
}

#[test]
fn one_seed_for_each_interpreter() {
    let mut host = Numbers::new(1);
    let _lock = lock();
    let mut memory = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut memory, LIMITS).unwrap();
    for _ in 0..2 {
        interpreter.run(&mut host, |python| {
            python.execute(SCRIPT).unwrap();
        });
    }
    assert_eq!(host.calls, [4], "one seed of 32 bits");
    let two_runs = host.text().to_owned();
    drop(interpreter);
    // A seed of the script does not go to the next interpreter.
    let mut interpreter = Interpreter::new(&mut memory, LIMITS).unwrap();
    interpreter.run(&mut host, |python| {
        python.execute("import random\nrandom.seed(7)").unwrap();
    });
    assert_eq!(host.calls, [4]);
    drop(interpreter);
    let mut interpreter = Interpreter::new(&mut memory, LIMITS).unwrap();
    host.output.clear();
    interpreter.run(&mut host, |python| {
        python.execute(SCRIPT).unwrap();
    });
    assert_eq!(host.calls, [4, 4]);
    assert_eq!(two_runs.lines().next(), host.text().lines().next());
}

#[test]
fn seed_of_the_script() {
    let mut host = Numbers::new(1);
    execute(
        &mut host,
        "import random\nrandom.seed(5)\nfirst = random.getrandbits(32)\n\
         random.seed(5)\nprint(first == random.getrandbits(32))",
    )
    .unwrap();
    assert_eq!(host.text(), "True\n");
    assert!(host.calls.is_empty());
    // Without an argument, the seed comes from the host again.
    host.output.clear();
    execute(
        &mut host,
        "import random\nfirst = random.getrandbits(32)\nrandom.seed()\n\
         a = random.getrandbits(32)\nrandom.seed(None)\n\
         print(first == a, a == random.getrandbits(32))",
    )
    .unwrap();
    assert_eq!(host.text(), "True True\n");
    assert_eq!(host.calls, [4, 4, 4]);
}

#[test]
fn no_random() {
    // `import` works, and each function that needs a number raises.
    let mut calls = vec![
        "random.getrandbits(8)",
        "random.randint(1, 6)",
        "random.randrange(6)",
        "random.choice('abc')",
        "random.seed()",
        "os.urandom(4)",
    ];
    if cfg!(feature = "float") {
        calls.extend(["random.random()", "random.uniform(1, 2)"]);
    }
    for call in calls {
        let script = format!("import random, os\n{call}");
        let error = execute(&mut Silent, &script).unwrap_err();
        assert_eq!(error, "OSError: 95", "{call}");
    }
    execute(
        &mut Silent,
        "import random\nfrom random import randint, seed\nseed(1)\n\
         assert 0 <= random.getrandbits(8) < 256\nassert 1 <= randint(1, 6) <= 6",
    )
    .unwrap();
}

#[test]
fn error_of_the_host() {
    let expected = first_numbers(1);
    let mut host = Numbers {
        error: Some(ErrorNumber::INPUT_OUTPUT),
        ..Numbers::new(1)
    };
    start(&mut host, |python| {
        let error = python.execute(SCRIPT).unwrap_err();
        assert_eq!(error.to_string(), "OSError: 5");
    });
    // The next use asks again.
    let _lock = lock();
    let mut memory = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut memory, LIMITS).unwrap();
    interpreter.run(&mut host, |python| {
        python.execute(SCRIPT).unwrap_err();
    });
    host.error = None;
    interpreter.run(&mut host, |python| {
        python.execute(SCRIPT).unwrap();
    });
    assert_eq!(host.text(), expected);
}

#[test]
fn waiting_random() {
    let ready = first_numbers(1);
    let mut host = Numbers {
        not_ready: 3,
        ..Numbers::new(1)
    };
    execute(&mut host, SCRIPT).unwrap();
    assert_eq!(host.text(), ready);
    assert_eq!(host.calls, [4, 4, 4, 4]);
    assert!(host.polls >= 3);
}

/// The interrupted call takes no seed, so the next one gives the first numbers.
#[test]
fn interrupt_while_random_waits() {
    for script in [SCRIPT, "import os\nos.urandom(8)"] {
        let mut host = Numbers {
            not_ready: 9,
            interrupt: Some(5),
            ..Numbers::new(1)
        };
        start(&mut host, |python| {
            let error = python.execute(script).unwrap_err();
            assert_eq!(error.to_string(), "KeyboardInterrupt: ");
            python.execute(SCRIPT).unwrap();
        });
        assert_eq!(host.text(), first_numbers(1), "{script}");
    }
}

#[test]
fn stop_while_random_waits() {
    for script in [
        "import random\nrandom.getrandbits(8)",
        "import os\nos.urandom(8)",
    ] {
        let mut host = Numbers {
            not_ready: usize::MAX,
            polls_before_stop: Some(5),
            ..Numbers::new(1)
        };
        start(&mut host, |python| {
            assert!(matches!(python.execute(script), Err(Error::Abort)));
        });
        assert_eq!(host.polls, 6, "{script}");
        // One poll is the start of the script.
        assert_eq!(host.calls.len(), 5, "{script}");
    }
}

#[test]
fn urandom() {
    let mut host = Numbers::new(65);
    execute(
        &mut host,
        "import os\nprint(os.urandom(3), os.urandom(0), len(os.urandom(1000)))",
    )
    .unwrap();
    assert_eq!(host.text(), "b'ABC' b'' 1000\n");
    assert_eq!(host.calls, [3, 0, 1000]);
    let error = execute(&mut host, "import os\nos.urandom(-1)").unwrap_err();
    assert!(error.starts_with("ValueError"), "{error}");
    let error = start(&mut host, |python| {
        matches!(
            python.execute("import os\nos.urandom(1 << 28)"),
            Err(Error::Memory(_))
        )
    });
    assert!(error);
}

#[test]
fn ranges() {
    let mut host = Numbers::new(3);
    execute(
        &mut host,
        "import random\nfor i in range(200):\n \
         assert 0 <= random.randrange(5) < 5\n assert -3 <= random.randrange(-3, 3) < 3\n \
         assert random.randrange(10, 0, -2) in (10, 8, 6, 4, 2)\n assert random.choice([1, 2]) in (1, 2)\n \
         assert -2147483647 <= random.randint(-1073741824, 1073741823) <= 1073741823",
    )
    .unwrap();
    for script in [
        "random.randrange(0)",
        "random.randrange(2, 2)",
        "random.randint(2, 1)",
        "random.randrange(1, 5, 0)",
        "random.getrandbits(33)",
    ] {
        let error = execute(&mut host, &format!("import random\n{script}")).unwrap_err();
        assert!(error.starts_with("ValueError"), "{script}: {error}");
    }
}

/// UPSTREAM(#45): a range of 2^32 numbers is 0 numbers for `modrandom.c`, and it then loops forever in
/// C, where `poll` cannot stop it.
#[cfg(feature = "big-integers")]
#[test]
fn range_that_does_not_fit() {
    for script in [
        "random.randint(0, 0xffffffff)",
        "random.randint(-0x80000000, 0x7fffffff)",
        "random.randrange(1 << 32)",
        "random.randrange(0, 1 << 32)",
        "random.choice(range(1 << 32))",
        "random.randrange(0, 1 << 32, 1)",
    ] {
        let mut host = Numbers::new(1);
        let result = execute(&mut host, &format!("import random\n{script}"));
        let error = result.expect_err(script);
        assert!(
            error.starts_with("OverflowError") || error.starts_with("TypeError"),
            "{script}: {error}"
        );
    }
    let mut host = Numbers::new(1);
    execute(
        &mut host,
        "import random\nassert -0x7fffffff <= random.randint(-0x7fffffff, 0x7fffffff) <= 0x7fffffff\n\
         assert 0 <= random.randrange(0x7fffffff) < 0x7fffffff\nassert 0 <= random.getrandbits(32) <= 0xffffffff",
    )
    .unwrap();
}
