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

/// The same, and the memory is free after the function.
const FILL_AND_FREE: &str = "\
def fill():

  a = None
  while True: a = (a,)
";

/// As `FILL`, and the script continues. `a` and `b` exist before the heap is full.
const FILL_AND_CATCH: &str = "\
a = MemoryError('a')
b = MemoryError('b')
def fill():
  global full
  full = None
  try:
    while True: full = (full,)
  except MemoryError: pass
";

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

/// The script catches the error and raises another one: no old place. On WebAssembly, the memory is free
/// after the loop.
#[test]
fn caught_memory_error() {
    with_heap(32 * 1024, |python| {
        python.execute(FILL_AND_FREE).unwrap();
        let error = python
            .execute(
                "try: fill()\nexcept MemoryError: pass\nfor i in range(2): pass\n\
                 raise ValueError('text')",
            )
            .unwrap_err();
        assert_eq!(
            traceback(&error),
            "Traceback (most recent call last):\n  File \"<string>\", line 4, in <module>\n\
             ValueError: text\n"
        );
        let error = fail(
            python,
            "try: fill()\nexcept MemoryError: pass\n\nraise MemoryError",
        );
        assert_eq!(place(&error), in_script(4, "<module>"));
        // The same error again has its first place.
        let error = fail(python, "try: fill()\nexcept MemoryError: raise");
        assert_eq!(place(&error), in_script(4, "fill"));
        // No script runs, so there is no place.
        let error = python.object("text".repeat(10_000).as_str()).unwrap_err();
        assert_eq!(place(&error), UNKNOWN);
        assert_eq!(traceback(&error), "MemoryError\n");
    });
}

/// Two exceptions exist at a time and the heap is full: neither one shows the place of the other.
#[test]
fn two_errors_with_a_full_heap() {
    with_heap(32 * 1024, |python| {
        python.execute(FILL_AND_CATCH).unwrap();
        python
            .execute(
                "def inner():\n  raise b\ndef outer():\n  try:\n    raise a\n  finally:\n    \
                 try: inner()\n    except MemoryError: pass",
            )
            .unwrap();
        let error = fail(python, "fill()\nouter()");
        let place = place(&error);
        assert!(
            place == in_script(5, "outer") || place == UNKNOWN,
            "{error:?}"
        );
    });
}

/// A script can raise one exception object many times, and remove the old traceback first.
#[test]
fn removed_traceback() {
    for full in [false, true] {
        with_heap(32 * 1024, |python| {
            python.execute(FILL_AND_CATCH).unwrap();
            python
                .execute("def first():\n  raise a\ndef second():\n  raise a")
                .unwrap();
            let start = if full { "fill()" } else { "" };
            let error = fail(
                python,
                &format!(
                    "{start}\ntry: first()\nexcept MemoryError: a.__traceback__ = None\nsecond()"
                ),
            );
            assert_eq!(place(&error), in_script(4, "second"), "{full}");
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

#[test]
fn subclass() {
    with_heap(32 * 1024, |python| {
        python.execute(FILL_AND_CATCH).unwrap();
        python
            .execute("class Special(MemoryError): pass\na = Special()\ndef f():\n  raise a")
            .unwrap();
        for script in ["f()", "a.__traceback__ = None\nfill()\nf()"] {
            assert_eq!(place(&fail(python, script)), in_script(4, "f"), "{script}");
        }
    });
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
    with_module(&mut TestHost::default(), &MODULE, |python| {
        let error = fail(python, "import host\n\nhost.fail()");
        assert_eq!(place(&error), in_script(3, "<module>"));
        // The error loses its first place in a Rust function.
        let error = fail(
            python,
            "import host\ndef f():\n  raise MemoryError\ndef g():\n  host.call(f)\ng()",
        );
        assert_eq!(place(&error), in_script(5, "g"));
        // An error of another thread does not read the interpreter.
        #[cfg(not(target_family = "wasm"))]
        std::thread::scope(|scope| {
            scope.spawn(|| assert_eq!(place(&Error::Memory(MemoryPlace::default())), UNKNOWN));
        });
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
        python
            .execute("import sys\ndef f():\n  raise a\ndef g():\n  raise b")
            .unwrap();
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
        "Traceback (most recent call last):\n  File \"<string>\", line 3, in f\nMemoryError: a\n\
         Traceback (most recent call last):\n  File \"<string>\", line 5, in g\nMemoryError: b\n\
         MemoryError: a\n"
    );
}

/// The place makes no error larger.
#[test]
fn size_of_an_error() {
    assert_eq!(size_of::<Error>(), 2 * size_of::<usize>());
}
