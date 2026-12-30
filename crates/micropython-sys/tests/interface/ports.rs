//! The functions of the optional modules.

#[cfg(any(feature = "input", feature = "json", feature = "time"))]
use crate::common::*;
#[cfg(any(feature = "json", feature = "time"))]
use micropython_sys::*;

#[cfg(feature = "input")]
#[test]
fn input() {
    let mut host = Host {
        input: "one\n\ntwo".into(),
        ..Host::default()
    };
    with(&mut host, || {
        execute("print([input('? '), input(), input()])").unwrap();
        let failure = execute("input()").unwrap_err();
        assert_eq!(failure.exception.unwrap().type_name(), "EOFError");
    });
    assert_eq!(host.output, "? ['one', '', 'two']\n");
}

#[cfg(feature = "json")]
#[test]
fn json() {
    let mut host = Host::default();
    with(&mut host, || {
        execute("import json\nprint(json.dumps(json.loads('{\"a\": [1, null]}')))").unwrap();
        execute("import io\ntext = io.StringIO()\ntext.write('x')\nassert text.getvalue() == 'x'")
            .unwrap();
        let failure = execute("io.open('file')").unwrap_err();
        assert!(failure.exception.unwrap().is_kind(OS_ERROR));
    });
    assert_eq!(host.output, "{\"a\": [1, null]}\n");
}

#[cfg(feature = "time")]
#[test]
fn time() {
    let mut host = Host::default();
    with(&mut host, || {
        execute("import time\ntime.sleep_ms(25)\nprint(time.ticks_ms())\ntime.sleep(0)").unwrap();
        let failure = execute("time.sleep(-1)").unwrap_err();
        assert!(failure.exception.unwrap().is_kind(VALUE_ERROR));
        if cfg!(feature = "big-integers") {
            let failure = execute("time.time()").unwrap_err();
            assert!(failure.exception.unwrap().is_kind(OS_ERROR));
        }
    });
    assert_eq!(host.output, "25\n");
    assert_eq!(host.slept, [10_000, 10_000, 5_000, 0]);

    // `poll` stops a long sleep.
    host = Host {
        polls_before_stop: Some(10),
        ..Host::default()
    };
    with(&mut host, || {
        let failure = execute("import time\ntime.sleep(100000)").unwrap_err();
        assert_eq!(failure.status, ABORT);
    });
    assert!(host.slept.len() <= 11);

    if cfg!(feature = "big-integers") {
        host = Host {
            wall_clock: Some(1 << 33),
            ..Host::default()
        };
        with(&mut host, || {
            execute("import time\nprint(time.time(), time.time_ns() // 1000000000)").unwrap();
        });
        assert_eq!(host.output, "8589934592 8589934592\n");
    }
}
