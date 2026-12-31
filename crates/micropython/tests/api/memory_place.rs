//! The place of a `MemoryError`.

use micropython::*;

use crate::common::*;

/// `fill` leaves no free block: each step needs one block, and a global name keeps all of them.
const FILL: &str = "\
def fill():
  global full
  full = None
  while True: full = (full,)
";

/// The same, and the memory is free after the function. An old word on the stack can keep one block, and
/// each block to which this one refers. No block here refers to many others, so almost all are free.
const FILL_AND_FREE: &str = "\
full = [None] * 2000
def fill(i=0):
  try:
    while True: full[i] = (i,); i += 1
  finally:
    while i: i -= 1; full[i] = None
";

/// As `FILL`, and the script continues. `empty` makes the memory free, as `FILL_AND_FREE` does. `a` and
/// `b` exist before the heap is full.
const FILL_AND_CATCH: &str = "\
a = MemoryError('a')
b = MemoryError('b')
full, count = [None] * 2000, 0
def fill():
  global count
  try:
    while True: full[count] = (count,); count += 1
  except MemoryError: pass
def empty():
  global count
  while count: count -= 1; full[count] = None
";

/// A function that raises `error` in its line 6, without a free block. An old word on the stack can keep a block
/// that is free later. The function thus fills the heap immediately before it raises.
fn raise_with_full_heap(name: &str, error: &str) -> String {
    format!(
        "def {name}():\n  global count\n  try:\n    while True: full[count] = (count,); count += 1\n  \
         except MemoryError: pass\n  raise {error}\n"
    )
}

fn with_heap<R>(size: usize, program: impl for<'python> FnOnce(Python<'python>) -> R) -> R {
    let _lock = lock();
    let mut heap = heap(size);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut TestHost::default(), program)
}

fn traceback(error: &Error) -> String {
    let mut text = String::new();
    error.write_traceback(&mut text).unwrap();
    text
}

type Place<'a> = (Option<&'a str>, Option<usize>, Option<&'a str>);

const UNKNOWN: Place = (None, None, None);

fn place<'a>(error: &'a Error) -> Place<'a> {
    let Error::Memory(place) = error else {
        panic!("{error}");
    };
    (place.file(), place.line(), place.function())
}

fn in_script<'a>(line: usize, function: &'a str) -> Place<'a> {
    (Some("<string>"), Some(line), Some(function))
}

/// Run a script that raises `MemoryError`.
fn fail<'python>(python: Python<'python>, script: &str) -> Error<'python> {
    let error = python.execute(script).unwrap_err();
    assert!(matches!(error, Error::Memory(_)), "{error}");
    assert!(!error.is(ExceptionKind::BaseException));
    error
}

#[test]
fn place_of_a_memory_error() {
    with_heap(32 * 1024, |python| {
        let error = fail(
            python,
            "def f():\n    a = []\n    while True: a.append('x' * 100)\nf()",
        );
        assert_eq!(place(&error), in_script(3, "f"));
        assert_eq!(
            traceback(&error),
            "Traceback (most recent call last):\n  File \"<string>\", line 3, in f\nMemoryError\n"
        );
        assert_eq!(error.to_string(), "MemoryError");
        assert_eq!(
            format!("{error:?}"),
            "Memory(MemoryPlace { file: Some(\"<string>\"), line: Some(3), function: Some(\"f\") })"
        );
    });
}

/// The place needs no memory: the heap has no free block, and the script keeps all blocks.
#[test]
fn place_with_a_full_heap() {
    for size in (8 * 1024..16 * 1024).step_by(32) {
        with_heap(size, |python| {
            // In the smallest heaps, the compiler can need all the memory.
            let Ok(()) = python.execute(FILL) else {
                return;
            };
            let error = fail(python, "fill()");
            // With one free block, the call itself can fail. No other place is possible.
            let (_, line, function) = place(&error);
            assert!(
                matches!(
                    (line, function),
                    (Some(4), Some("fill")) | (Some(1), Some("<module>")) | (None, None)
                ),
                "{size}: {error:?}"
            );
            assert!(traceback(&error).ends_with("MemoryError\n"));
        });
    }
    with_heap(16 * 1024, |python| {
        python.execute(FILL).unwrap();
        let error = fail(python, "fill()");
        assert_eq!(place(&error), in_script(4, "fill"));
    });
}

/// The place of `a` is outside the heap, and the script catches `a`. No later error gets this place.
#[test]
fn caught_memory_error() {
    let run = |last: &str, check: &dyn Fn(&Error)| {
        with_heap(32 * 1024, |python| {
            python.execute(FILL_AND_CATCH).unwrap();
            python.execute(&raise_with_full_heap("f", "a")).unwrap();
            let script = format!("fill()\ntry: f()\nexcept MemoryError: {last}");
            check(&python.execute(&script).unwrap_err());
        });
    };
    // The heap can have a free block again: the error then has a traceback, but not this place. The text
    // of an error that is not a `MemoryError` needs a block, so the script makes the memory free.
    run("pass\ntry: raise ValueError\nfinally: empty()", &|error| {
        let text = traceback(error);
        assert!(text.ends_with("ValueError: \n"), "{text}");
        assert!(!text.contains("in f"), "{text}");
    });
    run("pass\nraise MemoryError", &|error| {
        assert_eq!(place(error), in_script(4, "<module>"));
    });
    // This is the same raise, so it keeps its place.
    run("raise", &|error| {
        assert_eq!(place(error), in_script(6, "f"));
    });
}

/// No script runs, so there is no place, also after an error that had one.
#[test]
fn no_script() {
    with_heap(32 * 1024, |python| {
        python.execute(FILL_AND_FREE).unwrap();
        assert_eq!(place(&fail(python, "fill()")), in_script(4, "fill"));
        let error = python.object("text".repeat(10_000).as_str()).unwrap_err();
        assert_eq!(place(&error), UNKNOWN);
        assert_eq!(traceback(&error), "MemoryError\n");
    });
}

/// Rust got the error. The script then raises the same object again, at another line.
#[test]
fn raised_again() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "call",
            Value::Function(Function(&|python, arguments| {
                for (index, line) in [(0, 2), (1, 4), (0, 2)] {
                    let error = arguments.get(index)?.call(&[]).unwrap_err();
                    let Error::Memory(place) = error else {
                        panic!("{error}");
                    };
                    assert_eq!(place.line(), Some(line));
                }
                python.none()
            })),
        )],
    };
    const FUNCTIONS: &str = "def first():\n  raise a\ndef second():\n  raise a";
    for script in ["first()", "fill()\ntry: first()\nfinally: empty()"] {
        with_heap(32 * 1024, |python| {
            python.execute(FILL_AND_CATCH).unwrap();
            python.execute(FUNCTIONS).unwrap();
            let first = fail(python, script);
            assert_eq!(place(&first), in_script(2, "first"), "{script}");
            let second = fail(python, "second()");
            assert_eq!(place(&second), in_script(4, "second"), "{script}");
            assert_eq!(place(&first), in_script(2, "first"), "{script}");
        });
    }
    // Also between two levels of Python.
    with_module(&mut TestHost::default(), &MODULE, |python| {
        python.execute("import host\na = MemoryError()").unwrap();
        python.execute(FUNCTIONS).unwrap();
        python.execute("host.call(first, second)").unwrap();
    });
}

/// Two exceptions exist at a time and the heap is full: the first one loses its place, and does not get
/// the place of the other one.
#[test]
fn two_errors_with_a_full_heap() {
    for (other, expected) in [
        ("def inner(): pass", in_script(6, "outer")),
        (&raise_with_full_heap("inner", "b"), UNKNOWN),
    ] {
        with_heap(32 * 1024, |python| {
            python.execute(FILL_AND_CATCH).unwrap();
            python.execute(&raise_with_full_heap("outer", "a")).unwrap();
            python.execute(other).unwrap();
            let error = fail(
                python,
                "fill()\ntry: outer()\nfinally:\n  try: inner()\n  except MemoryError: pass",
            );
            assert_eq!(place(&error), expected, "{other}");
        });
    }
}

/// A script can raise one exception object many times, and remove the old traceback first.
#[test]
fn removed_traceback() {
    let full = raise_with_full_heap("first", "a") + &raise_with_full_heap("second", "a");
    let free = "def first(): raise a\ndef second():\n  raise a";
    for (functions, line) in [(full.as_str(), 12), (free, 3)] {
        with_heap(32 * 1024, |python| {
            python.execute(FILL_AND_CATCH).unwrap();
            python.execute(functions).unwrap();
            let error = fail(
                python,
                "try: first()\nexcept MemoryError: a.__traceback__ = None\nsecond()",
            );
            assert_eq!(place(&error), in_script(line, "second"));
        });
    }
}

/// An error keeps its place while the program continues.
#[test]
fn place_after_other_errors() {
    with_heap(32 * 1024, |python| {
        python.execute(FILL_AND_FREE).unwrap();
        let first = fail(python, "fill()");
        // Many new names and objects, and some collections.
        for i in 0..200 {
            python
                .execute(&format!(
                    "def name_{i}(): return [1, 'text'] * 20\nname_{i}()\ndel name_{i}"
                ))
                .unwrap();
        }
        let second = fail(python, "\n\n\nraise MemoryError");
        python.execute("missing").unwrap_err();
        let third = fail(python, "\nfill()");
        assert_eq!(place(&first), in_script(4, "fill"));
        assert_eq!(place(&second), in_script(4, "<module>"));
        assert_eq!(place(&third), in_script(4, "fill"));
        drop(first);
        assert_eq!(place(&second), in_script(4, "<module>"));
    });
}

/// The exception of the script has the built-in one in it.
#[test]
fn subclass() {
    for script in ["f()", "fill()\nf()"] {
        with_heap(32 * 1024, |python| {
            python.execute(FILL_AND_CATCH).unwrap();
            python
                .execute("class Special(MemoryError): pass\na = Special()\ndef f():\n  raise a")
                .unwrap();
            assert_eq!(place(&fail(python, script)), in_script(4, "f"), "{script}");
        });
    }
}

/// Rust makes the error: it has no place. In the script, it gets the place of the call.
#[test]
fn memory_error_of_rust() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[
            (
                "fail",
                Value::Function(Function(&|_, _| Err(Error::Memory(MemoryPlace::default())))),
            ),
            (
                "call",
                Value::Function(Function(&|_, arguments| {
                    let error = arguments.get(0)?.call(&[]).unwrap_err();
                    assert_eq!(place(&error), in_script(3, "f"));
                    Err(error)
                })),
            ),
        ],
    };
    assert_eq!(place(&Error::Memory(MemoryPlace::default())), UNKNOWN);
    // These errors have no place and no traceback.
    assert_eq!(traceback(&Error::Abort), "the program stopped the script\n");
    with_module(&mut TestHost::default(), &MODULE, |python| {
        let error = fail(python, "import host\n\nhost.fail()");
        assert_eq!(place(&error), in_script(3, "<module>"));
        // The error loses its first place in a Rust function.
        let error = fail(
            python,
            "import host\ndef f():\n  raise MemoryError\ndef g():\n  host.call(f)\ng()",
        );
        assert_eq!(place(&error), in_script(5, "g"));
    });
}

#[cfg(feature = "import")]
#[test]
fn place_in_a_file() {
    let mut host = TestHost::with_files(&[(
        "module.py",
        "def fill():\n  a = []\n  while True: a.append([a])\n",
    )]);
    with(&mut host, |python| {
        let error = fail(python, "import module\nmodule.fill()");
        assert_eq!(place(&error), (Some("module.py"), Some(3), Some("fill")));
    });
}

/// The script can print the place too, also with a full heap.
#[cfg(feature = "sys")]
#[test]
fn printed_by_the_script() {
    let mut host = TestHost::default();
    let _lock = lock();
    let mut heap = heap(32 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut host, |python| {
        python.execute(FILL_AND_CATCH).unwrap();
        python.execute("import sys").unwrap();
        for (name, error) in [("f", "a"), ("g", "b")] {
            python.execute(&raise_with_full_heap(name, error)).unwrap();
        }
        python
            .execute(
                "fill()\ntry: f()\nexcept MemoryError: sys.print_exception(a)\n\
                 try: g()\nexcept MemoryError: sys.print_exception(b)\nsys.print_exception(a)",
            )
            .unwrap();
    });
    // The exception `b` took the place of `a`. The last text then has no place, and not a wrong one.
    assert_eq!(
        host.text(),
        "Traceback (most recent call last):\n  File \"<string>\", line 6, in f\nMemoryError: a\n\
         Traceback (most recent call last):\n  File \"<string>\", line 6, in g\nMemoryError: b\n\
         MemoryError: a\n"
    );
}

/// The place makes no error larger.
#[test]
fn size_of_an_error() {
    assert_eq!(size_of::<Error>(), 2 * size_of::<usize>());
}
