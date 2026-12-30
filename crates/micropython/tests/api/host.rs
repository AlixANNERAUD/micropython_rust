//! The functions of `Host`.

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
