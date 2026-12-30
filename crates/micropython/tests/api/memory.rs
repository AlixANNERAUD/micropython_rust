//! A full heap.

use std::cell::Cell;
#[cfg(feature = "import")]
use std::sync::LazyLock;

use micropython::*;

use crate::common::*;

#[cfg(feature = "import")]
static FILE: LazyLock<String> =
    LazyLock::new(|| "def function(): return [1, 'text', 2]\n".repeat(60));

const SCRIPT: &str = "
start()
class Counter:
    def __init__(self, count): self.count = count
    def items(self): return [str(i) * 5 for i in range(self.count)]
def function(items, number):
    return sorted(Counter(number * 10).items() + items, key=lambda item: item[-1])
result = call(function)
text = str(result) + host.VALUE
";

/// The step in which the heap was full. Each step needs more memory than the one before, also if
/// each allocation collects.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    New,
    Register,
    Prepare,
    Compile,
    Run,
    InRust,
    Import,
    Complete,
}

/// Run all steps with a heap of this size, and return the first step that fails.
fn first_failure(size: usize) -> Step {
    let step = Cell::new(Step::Prepare);
    let start: &Callable = &|python, _| {
        step.set(Step::Run);
        python.none()
    };
    let call: &Callable = &|python, arguments| {
        step.set(Step::InRust);
        let list = python.list(["a text", "another text"])?;
        let copy = python.object(&list)?;
        let result = arguments.get(0)?.call(&[&list, &5])?;
        let result = python.dictionary([(1, &copy), (2, &result)])?;
        step.set(Step::Run);
        Ok(result)
    };
    let entries = [
        ("VALUE", Value::Text("a text of the module")),
        ("start", Value::Function(Function(start))),
        ("call", Value::Function(Function(call))),
    ];
    let module = Module {
        name: "host",
        entries: &entries,
    };
    let mut heap = heap(size);
    let mut interpreter = match Interpreter::new(&mut heap, LIMITS) {
        Ok(interpreter) => interpreter,
        Err(error) => {
            assert_eq!(error, SetupError::OutOfMemory);
            return Step::New;
        }
    };
    if let Err(error) = interpreter.register(&module) {
        assert_eq!(error, SetupError::OutOfMemory);
        return Step::Register;
    }
    let mut host = TestHost::default();
    // The compilation of this file needs more memory than the steps before.
    #[cfg(feature = "import")]
    host.files.insert("file.py", &FILE);
    interpreter.run(&mut host, |python| {
        let result = (|| {
            python.execute("import host\nfrom host import start, call")?;
            step.set(Step::Compile);
            python.execute(SCRIPT)?;
            step.set(Step::Import);
            #[cfg(feature = "import")]
            python.execute("import file")?;
            step.set(Step::Complete);
            Ok(())
        })();
        match result {
            Ok(()) | Err(Error::Memory) => {}
            Err(error) => panic!("{size}: {error}"),
        }
    });
    assert!(host.open.is_none(), "a file stays open");
    // The memory of the failed step is free. In the smallest heaps, the interpreter uses all blocks.
    interpreter.run(&mut host, |python| match python.object("a text") {
        Ok(object) => assert_eq!(object.as_str(), Some("a text")),
        Err(error) => {
            assert!(matches!(error, Error::Memory), "{size}: {error}");
            assert_eq!(step.get(), Step::Prepare, "{size}");
        }
    });
    step.get()
}

/// At each size, each step succeeds or gives `Error::Memory`. Then the interpreter works.
#[test]
fn each_size() {
    let _lock = lock();
    let failures: Vec<_> = (0..32 * 1024).step_by(104).map(first_failure).collect();
    for step in [
        Step::New,
        Step::Register,
        Step::Prepare,
        Step::Compile,
        Step::InRust,
        #[cfg(feature = "import")]
        Step::Import,
        Step::Complete,
    ] {
        assert!(failures.contains(&step), "no size gives {step:?}");
    }
}

/// The memory of a script is free after an error, if nothing refers to it.
#[test]
fn usable_after_an_error() {
    let _lock = lock();
    let mut heap = heap(32 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    for _ in 0..20 {
        interpreter.run(&mut TestHost::default(), |python| {
            let error = python
                .execute("def fill():\n  a = []\n  while True: a.append([a])\nfill()")
                .unwrap_err();
            assert!(matches!(error, Error::Memory), "{error}");
            // A script can catch the error.
            python
                .execute("try: fill()\nexcept MemoryError: pass")
                .unwrap();
            assert!(!python.object(1).unwrap().to_string().is_empty());
        });
    }
}

/// A full heap while Rust makes objects.
#[test]
fn in_conversions() {
    let _lock = lock();
    let mut heap = heap(16 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut TestHost::default(), |python| {
        let mut objects = Vec::new();
        let error = loop {
            match python.object("a string that is not in the table of names") {
                Ok(object) => objects.push(object),
                Err(error) => break error,
            }
        };
        assert!(matches!(error, Error::Memory));
        // The smallest object uses the last blocks.
        while let Ok(object) = python.none() {
            objects.push(object);
        }
        assert!(matches!(
            python.error(ExceptionKind::ValueError, "text"),
            Error::Memory
        ));
        // Without memory, an object still has a text that says so.
        assert_eq!(objects[0].to_string(), "<unprintable object>");
        objects.clear();
        python.execute("1 + 1").unwrap();
    });
}
