//! `Host::poll` stops a script.

use micropython::*;

use crate::common::*;

/// The script catches all exceptions, but not the stop.
const LOOP: &str = "while True:\n  try:\n    while True: pass\n  except BaseException: print('no')\n  finally: print('no')";

fn stops(host: &mut TestHost, module: &Module, program: impl Fn(Python) -> Result<(), Error>) {
    for polls in [0, 1, 7, 100] {
        host.polls = 0;
        host.polls_before_stop = Some(polls);
        with_module(host, module, |python| {
            let error = program(python).unwrap_err();
            assert!(matches!(error, Error::Abort), "{error}");
            // The stop is complete, and the interpreter is usable.
            assert_eq!(python.object(5).unwrap().extract::<i32>().unwrap(), 5);
        });
        assert_eq!(host.polls, polls + 1);
        assert_eq!(host.text(), "");
        assert!(host.open.is_none(), "a file stays open");
    }
}

const EMPTY: Module = Module {
    name: "empty",
    entries: &[],
};

#[test]
fn endless_loop() {
    stops(&mut TestHost::default(), &EMPTY, |python| {
        python.execute(LOOP)
    });
}

#[test]
fn endless_recursion() {
    stops(&mut TestHost::default(), &EMPTY, |python| {
        python.execute("def f():\n  try: f()\n  finally: f()\nf()")
    });
}

#[cfg(feature = "import")]
#[test]
fn in_a_module() {
    let mut host = TestHost::with_files(&[("endless.py", LOOP)]);
    stops(&mut host, &EMPTY, |python| {
        python.execute("try: import endless\nexcept BaseException: print('no')")
    });
}

#[cfg(feature = "time")]
#[test]
fn in_a_sleep() {
    let mut host = TestHost::default();
    stops(&mut host, &EMPTY, |python| {
        python.execute("import time\ntry: time.sleep(1000)\nexcept BaseException: print('no')")
    });
    assert!(host.slept < 2_000_000);
}

/// A Rust function calls Python, and hides the error. The stop continues.
#[test]
fn in_python_that_rust_called() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "hide",
            Value::Function(Function(&|python, arguments| {
                if let Err(error) = arguments.get(0)?.call(&[]) {
                    assert!(matches!(error, Error::Abort));
                    assert!(matches!(python.object(1), Err(Error::Abort)));
                }
                Err(Error::Memory(MemoryPlace::default()))
            })),
        )],
    };
    stops(&mut TestHost::default(), &MODULE, |python| {
        python.execute(
            "import host\ndef loop():\n  while True: pass\n\
             def middle():\n  try: host.hide(loop)\n  except BaseException: print('no')\n\
             while True: host.hide(middle)",
        )
    });
}

/// The interval is the number of events for each call of `poll`.
#[test]
fn interval() {
    let _lock = lock();
    let mut counts = Vec::new();
    for poll_interval in [0, 1, 10, 100] {
        let mut heap = heap(65536);
        let limits = Limits {
            poll_interval,
            ..LIMITS
        };
        let mut host = TestHost::default();
        Interpreter::new(&mut heap, limits)
            .unwrap()
            .run(&mut host, |python| {
                python.execute("for i in range(1000): pass").unwrap()
            });
        counts.push(host.polls);
    }
    assert_eq!(counts[0], counts[1]);
    assert!(counts[1] >= 1000);
    assert_eq!(counts[2], counts[1] / 10);
    assert_eq!(counts[3], counts[1] / 100);
}

/// `Display` has no place for the error, so the text shows that it is not complete.
#[test]
fn during_display() {
    let mut host = TestHost {
        polls_before_stop: Some(100),
        ..TestHost::default()
    };
    with(&mut host, |python| {
        python
            .execute("class C:\n  def __str__(self):\n    while True: pass")
            .unwrap();
        let object = python.evaluate("C()").unwrap();
        assert_eq!(object.to_string(), "<unprintable object>");
        assert_eq!(python.object(5).unwrap().extract::<i32>().unwrap(), 5);
    });
    assert_eq!(host.polls, 101);
}
