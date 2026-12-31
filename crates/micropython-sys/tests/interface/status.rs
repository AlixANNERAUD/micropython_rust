//! Each status, and the state after it.

use micropython_sys::*;

use crate::common::*;

fn status(source: &str) -> i32 {
    execute(source).unwrap_err().status
}

#[test]
fn exceptions() {
    with(&mut Host::default(), || {
        let failure = execute("def f():\n  return missing\nf()").unwrap_err();
        assert_eq!(failure.status, EXCEPTION);
        let exception = failure.exception.unwrap();
        assert!(exception.is_kind(NAME_ERROR) && exception.is_kind(BASE_EXCEPTION));
        assert!(!exception.is_kind(TYPE_ERROR));
        assert_eq!(exception.type_name(), "NameError");
        assert_eq!(
            exception.print(PRINT_STRING),
            "name 'missing' isn't defined"
        );
        assert_eq!(
            exception.print(PRINT_EXCEPTION),
            "NameError: name 'missing' isn't defined"
        );
        assert_eq!(
            exception.print(PRINT_TRACEBACK),
            "Traceback (most recent call last):\n  File \"<string>\", line 3, in <module>\n  \
             File \"<string>\", line 2, in f\nNameError: name 'missing' isn't defined\n"
        );

        let exception = execute("a = (").unwrap_err().exception.unwrap();
        assert!(exception.is_kind(SYNTAX_ERROR));
        assert_eq!(status("class E(Exception): pass\nraise E(1)"), EXCEPTION);
        execute("print").unwrap();
    });
}

#[test]
fn exit() {
    with(&mut Host::default(), || {
        let failure = execute("raise SystemExit(3)").unwrap_err();
        assert_eq!(failure.status, EXIT);
        let code = failure.exception.unwrap().attribute("value").unwrap();
        assert_eq!(code.as_integer().unwrap(), 3);
    });
}

#[test]
fn memory() {
    with(&mut Host::default(), || {
        assert_eq!(
            status(
                "def f():\n  a = []\n  try:\n    while True: a.append(bytes(100))\n  \
                 finally: a.clear()\nf()"
            ),
            MEMORY
        );
        let failure = execute("def f():\n  raise MemoryError\nf()").unwrap_err();
        assert_eq!(failure.status, MEMORY);
        assert_eq!(
            failure.place,
            Some(("<string>".to_owned(), 2, "f".to_owned()))
        );
        // No script runs.
        let failure = Handle::bytes(&[0; 1 << 20]).unwrap_err();
        assert_eq!((failure.status, failure.place), (MEMORY, None));
        // The collector frees the items. Old words on the stack can keep some objects alive that
        // nothing uses, so the script removes the items: each word then keeps at most one item.
        execute("b = bytes(50000)").unwrap();
    });
}

#[test]
fn stack() {
    with(&mut Host::default(), || {
        let failure = execute("def f(): f()\nf()").unwrap_err();
        assert_eq!(failure.status, EXCEPTION);
        assert!(failure.exception.unwrap().is_kind(RUNTIME_ERROR));

        // Another stack is outside the limit.
        #[cfg(not(target_family = "wasm"))]
        std::thread::scope(|scope| {
            let other = scope.spawn(|| status("1"));
            assert_eq!(other.join().unwrap(), STACK);
        });
        execute("1").unwrap();
    });
}

/// `poll` stops a script that catches each exception, a loop, and a recursion without a loop.
#[test]
fn abort() {
    for source in [
        "while True: pass",
        "while True:\n  try:\n    while True: pass\n  except BaseException: pass\n  finally: print('no')",
        "def f(n):\n  if n: f(n - 1); f(n - 1)\nf(20)",
        // No jump and no return: each call ends with an exception, at first from the stack limit.
        "def f():\n  try: f()\n  finally: f()\nf()",
        "def g():\n  while True: yield 1\nsum(g())",
        "def g():\n  while True: yield 1\nsorted(range(9), key=lambda x: sum(g()))",
    ] {
        let mut host = Host {
            polls_before_stop: Some(100),
            ..Host::default()
        };
        with(&mut host, || {
            // The globals are those of the script again after the abort.
            assert_eq!(status(source), ABORT, "{source}");
            assert_eq!(status("while True: pass"), ABORT);
            Handle::integer(1).unwrap();
        });
        assert_eq!(host.output, "");
        assert_eq!(host.polls, 102);
    }
}

#[test]
fn kinds_of_exceptions() {
    with(&mut Host::default(), || {
        for (kind, name, source) in [
            (ATTRIBUTE_ERROR, "AttributeError", "''.missing"),
            (INDEX_ERROR, "IndexError", "[][0]"),
            (
                NOT_IMPLEMENTED_ERROR,
                "NotImplementedError",
                "raise NotImplementedError",
            ),
        ] {
            let raised = execute(source).unwrap_err().exception.unwrap();
            assert!(raised.is_kind(kind), "{name}");
            let made = Handle::exception(kind, "text").unwrap();
            assert!(made.is_kind(kind) && !made.is_kind(KEY_ERROR));
            assert_eq!(made.print(PRINT_EXCEPTION), format!("{name}: text"));
        }
    });
}

#[test]
fn poll_interval() {
    let polls = |interval| {
        let mut host = Host {
            poll_interval: Some(interval),
            ..Host::default()
        };
        with(&mut host, || {
            execute("for _ in range(1000): pass").unwrap();
        });
        host.polls
    };
    let all = polls(1);
    assert!(all >= 1000);
    assert_eq!(polls(7), all / 7);
    assert_eq!(polls(u32::MAX), 0);
}
