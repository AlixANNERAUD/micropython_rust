//! Modules that the host gives as bytecode. `tools/compile-bytecode.sh` makes the files.

use micropython::*;

use crate::common::*;

const COUNTER: &[u8] = include_bytes!("bytecode/counter.mpy");
const ENDLESS: &[u8] = include_bytes!("bytecode/endless.mpy");
const ERROR: &[u8] = include_bytes!("bytecode/error.mpy");
const EXTENDED: &[u8] = include_bytes!("bytecode/extended_language.mpy");
const FLOAT: &[u8] = include_bytes!("bytecode/float_constant.mpy");
const FUNCTIONS: &[u8] = include_bytes!("bytecode/functions.mpy");
#[cfg(all(feature = "import", feature = "sys"))]
const ITSELF: &[u8] = include_bytes!("bytecode/itself.mpy");
const NESTED: &[u8] = include_bytes!("bytecode/nested.mpy");
const OBJECTS: &[u8] = include_bytes!("bytecode/objects.mpy");
const SLICES: &[u8] = include_bytes!("bytecode/slices.mpy");

/// A host with one module of bytecode. It records each name that it gets.
struct Source {
    test: TestHost,
    name: &'static str,
    data: &'static [u8],
    names: Vec<String>,
}

impl Source {
    fn new(name: &'static str, data: &'static [u8]) -> Self {
        Self {
            test: TestHost::default(),
            name,
            data,
            names: Vec::new(),
        }
    }
}

impl Host for Source {
    fn write(&mut self, text: &[u8]) {
        Host::write(&mut self.test, text);
    }
    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(&mut self.test)
    }
    fn module(&mut self, name: &str) -> Option<ModuleSource> {
        self.names.push(name.to_owned());
        // SAFETY: The data is a file of `mpy-cross`. `wrong_header` changes the header, and the
        // interpreter reads nothing after a wrong header.
        (name == self.name).then(|| ModuleSource::Bytecode(unsafe { Bytecode::new(self.data) }))
    }
    fn poll(&mut self) -> Control {
        self.test.poll()
    }
}

/// Run a program with a new interpreter.
fn with_source<R>(
    host: &mut Source,
    heap_size: usize,
    limits: Limits,
    program: impl for<'python> FnOnce(Python<'python>) -> R,
) -> R {
    let _lock = lock();
    let mut heap = heap(heap_size);
    let mut interpreter = Interpreter::new(&mut heap, limits).unwrap();
    interpreter.run(host, program)
}

/// The text of the error of a script, or its output.
fn outcome(name: &'static str, data: &'static [u8], source: &str) -> String {
    let mut host = Source::new(name, data);
    let result = with_source(&mut host, 256 * 1024, LIMITS, |python| {
        python.execute(source).map_err(|error| error.to_string())
    });
    result.map_or_else(|error| error, |()| host.test.text().to_owned())
}

#[test]
fn function_and_class() {
    let script = "import counter as m
c = m.Counter(2)
print(m.add(2, 3), m.Counter().next(), list(c.rest()), m.make_scale(3)(5), m.NAMES, m.__name__)
print(m.message('end', 1, separator=': '))
try: c.next()
except ValueError as error: print(error)
from counter import *
print(LIMIT, add(1, 1))";
    assert_eq!(
        outcome("counter", COUNTER, script),
        "5 1 [1, 2] 15 ('one', 'two', ('three', b'\\x00four')) counter\n\
         the counter stops: 1\nthe counter is at its limit, 2\n30 2\n"
    );
}

/// The interpreter keeps the module for the next `run`, and asks once.
#[test]
fn one_call() {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = Source::new("counter", COUNTER);
    for _ in 0..2 {
        interpreter.run(&mut host, |python| {
            python
                .execute("import counter\nimport counter as again\nassert counter is again")
                .unwrap();
        });
    }
    assert_eq!(host.names, ["counter"]);
}

#[test]
fn error_in_the_body() {
    let mut host = Source::new("error", ERROR);
    with_source(&mut host, 65536, LIMITS, |python| {
        for _ in 0..2 {
            // The names of the module do not reach the script.
            let error = python
                .execute("def load():\n    import error\nload()")
                .unwrap_err();
            assert!(python.global("before").unwrap().is_none());
            let mut text = String::new();
            error.write_traceback(&mut text).unwrap();
            assert_eq!(
                text,
                "Traceback (most recent call last):\n  File \"<string>\", line 3, in <module>\n  \
                 File \"<string>\", line 2, in load\n  File \"error.py\", line 2, in <module>\n\
                 ValueError: in the body\n"
            );
        }
        // In a function that catches the error, the variables of the script are again in use.
        python
            .execute("try: import error\nexcept ValueError: after = 1\nassert after == 1")
            .unwrap();
        assert!(python.global("after").unwrap().is_some());
    });
    assert_eq!(host.names, ["error", "error", "error"]);
}

#[test]
fn stop_in_the_body() {
    let mut host = Source::new("endless", ENDLESS);
    host.test.polls_before_stop = Some(100);
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    for _ in 0..2 {
        host.test.polls = 0;
        interpreter.run(&mut host, |python| {
            let error = python
                .execute("try: import endless\nexcept BaseException: print('no')")
                .unwrap_err();
            assert!(matches!(error, Error::Abort), "{error}");
        });
    }
    // The name is not loaded after the stop.
    assert_eq!(host.names, ["endless", "endless"]);
    assert_eq!(host.test.text(), "");
    // An interrupt is an ordinary exception. The second import asks again, and the stop ends it.
    (host.test.polls, host.test.interrupts) = (0, 10..11);
    interpreter.run(&mut host, |python| {
        let script =
            "try: import endless\nexcept KeyboardInterrupt: print('caught')\nimport endless";
        assert!(matches!(python.execute(script), Err(Error::Abort)));
    });
    assert_eq!(host.names, ["endless"; 4]);
    assert_eq!(host.test.text(), "caught\n");
}

#[test]
fn wrong_header() {
    // The letter, the version, native code for x86, flags of an architecture, and larger integers.
    const CHANGES: [(usize, u8); 5] = [(0, b'C'), (1, 5), (2, 1 << 2), (2, 0x40), (3, 64)];
    static CHANGED: [[u8; COUNTER.len()]; 5] = {
        let mut files = [*include_bytes!("bytecode/counter.mpy"); 5];
        let mut index = 0;
        while index < 5 {
            files[index][CHANGES[index].0] = CHANGES[index].1;
            index += 1;
        }
        files
    };
    for data in &CHANGED {
        let text = outcome("counter", data, "import counter");
        assert!(text.starts_with("ValueError: "), "{:?}: {text}", &data[..4]);
    }
    assert!(outcome("counter", b"", "import counter").starts_with("ValueError: "));
}

/// Bytecode of a feature that is off raises an exception. It never gives a wrong value.
#[test]
fn feature_that_is_off() {
    let float = outcome("f", FLOAT, "import f\nprint(f.HALF)");
    if cfg!(feature = "float") {
        assert_eq!(float, "0.5\n");
    } else {
        assert_eq!(float, "ValueError: decimal numbers not supported");
    }
    // Without its opcode, the virtual machine would continue with a wrong stack.
    let slice = outcome("s", SLICES, "import s\nprint(s.PART)");
    if cfg!(feature = "extended-language") {
        assert_eq!(slice, "234\n");
    } else {
        assert_eq!(slice, "NotImplementedError: slice");
    }
    // `async`, `await`, `:=` and f-strings need the feature only in the parser.
    let extended = outcome("e", EXTENDED, "import e\nprint(e.TEXT)");
    assert_eq!(extended, "the result 4\n");
}

/// The constants and the code stay in the program, and the parser does not run.
#[cfg(feature = "import")]
#[test]
fn stays_in_flash() {
    let smallest = |name: &'static str, script: &str| {
        (1024..65536)
            .step_by(64)
            .find(|size| {
                let mut host = Source::new(name, COUNTER);
                let source = include_str!("bytecode/counter.py");
                host.test.files.insert("counter.py".to_owned(), source);
                with_source(&mut host, *size, LIMITS, |python| {
                    python.execute(script).is_ok()
                })
            })
            .unwrap()
    };
    let script = "import counter\ncounter.Counter().next()";
    let nothing = smallest("counter", "None");
    let bytecode = smallest("counter", script) - nothing;
    let text = smallest("no module", script) - nothing;
    println!("heap: {nothing}, for bytecode: {bytecode}, for text: {text}");
    // On a 64-bit computer, 896 bytes, and 1664 with a copy of the data in the heap.
    assert!(bytecode < 2 * COUNTER.len(), "{bytecode}");
    assert!(bytecode * 2 < text, "{bytecode} {text}");
}

/// The allocation that fails moves through each step of the import.
#[test]
fn full_heap() {
    let mut failures = 0;
    for size in (8192..12288).step_by(32) {
        let mut host = Source::new("counter", COUNTER);
        with_source(&mut host, size, LIMITS, |python| {
            python
                .execute("def load():\n    import counter\n    return counter.Counter().next()")
                .unwrap();
            let load = python.global("load").unwrap().unwrap();
            // Each object is independent, so one old word on the stack keeps only one of them.
            let mut objects = Vec::new();
            while let Ok(object) = python.list(core::iter::empty::<i32>()) {
                objects.push(object);
            }
            loop {
                match load.call(&[]) {
                    Ok(count) => break assert_eq!(count.extract::<i32>().unwrap(), 1),
                    Err(Error::Memory(_)) => failures += 1,
                    Err(error) => panic!("{size}: {error}"),
                }
                assert!(objects.pop().is_some(), "{size}: no memory left to release");
            }
        });
    }
    assert!(failures > 0);
}

/// With `collect-always`, each allocation collects.
#[test]
fn with_each_collection() {
    let script = "import objects\nprint(objects.total, len(objects.table))";
    assert_eq!(outcome("objects", OBJECTS, script), "39800 200\n");
}

/// The loader calls itself for each tuple in a constant, and for each function in a function.
#[test]
fn nested_constants_and_functions() {
    let script = "import nested\nt = nested.NESTED\nn = 0\nwhile t: t, = t; n += 1\nprint(n)";
    assert_eq!(outcome("nested", NESTED, script), "150\n");
    let _lock = lock();
    let mut heap = heap(65536);
    // `Some(true)`: the import raises `RuntimeError`.
    let mut failure = |stack, name, data| {
        let limits = Limits { stack, ..LIMITS };
        let mut interpreter = Interpreter::new(&mut heap, limits).ok()?;
        interpreter.run(&mut Source::new(name, data), |python| {
            let error = python.execute(&format!("import {name}")).err()?;
            Some(error.is(ExceptionKind::RuntimeError))
        })
    };
    // Each build uses another part of the stack. Look for a limit that is enough for another module.
    for (name, data) in [("nested", NESTED), ("functions", FUNCTIONS)] {
        let found = (4..256).map(|size| size * 1024).any(|stack| {
            failure(stack, name, data) == Some(true) && failure(stack, "flat", EXTENDED).is_none()
        });
        assert!(found, "{name}");
    }
}

/// With an empty `sys.path`, MicroPython does not look in the loaded modules.
#[cfg(all(feature = "import", feature = "sys"))]
#[test]
fn empty_path() {
    let mut host = Source::new("itself", ITSELF);
    with_source(&mut host, 65536, LIMITS, |python| {
        python
            .execute(
                "import sys\nsys.path.clear()\nimport itself\n\
                 itself.__getattr__ = itself.__name__ = None\n\
                 import itself as again\nprint(itself is again, again.name)",
            )
            .unwrap();
    });
    assert_eq!(host.test.text(), "True itself\n");
    assert_eq!(host.names, ["itself"]);
}

/// A script has no way to load bytecode.
#[test]
fn only_from_the_host() {
    let mut host = Source::new("no module", COUNTER);
    for path in ["plugin.mpy", "package/__init__.mpy"] {
        host.test.files.insert(path.to_owned(), "x = 1");
    }
    with_source(&mut host, 65536, LIMITS, |python| {
        let error = python.execute("import plugin").unwrap_err();
        assert_eq!(error.to_string(), "ImportError: no module named 'plugin'");
        #[cfg(feature = "import")]
        python
            .execute("import package\nassert not hasattr(package, 'x')")
            .unwrap();
        python
            .execute(&format!("data = bytes({COUNTER:?})"))
            .unwrap();
        for source in ["exec(data)", "eval(data)"] {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::SyntaxError), "{source}: {error}");
        }
        for name in ["marshal", "micropython", "vfs"] {
            let error = python.execute(&format!("import {name}")).unwrap_err();
            assert!(error.is(ExceptionKind::ImportError), "{name}: {error}");
        }
    });
}
