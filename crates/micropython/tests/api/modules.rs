//! Python modules in Rust.

use std::cell::{Cell, RefCell};

use micropython::*;

use crate::common::*;

fn add<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let mut sum = 0;
    for index in 0..arguments.count() {
        sum += arguments.get(index)?.extract::<i32>()?;
    }
    python.object(sum)
}

const BOARD: Module = Module {
    name: "board",
    entries: &[
        ("LIMIT", Value::Integer(-30)),
        ("NAME", Value::Text("the board")),
        ("add", Value::Function(Function(&add))),
        ("LIMIT", Value::Integer(1)),
    ],
};

#[test]
fn table() {
    let mut host = TestHost::default();
    with_module(&mut host, &BOARD, |python| {
        python
            .execute(
                "import board\nfrom board import add, NAME\n\
                 print(board.LIMIT, NAME, add(), add(1, 2, 3))\n\
                 print(hasattr(board, 'missing'))",
            )
            .unwrap();
        let error = python.execute("board.missing").unwrap_err();
        assert_eq!(
            error.to_string(),
            "AttributeError: module has no attribute 'missing'"
        );
        let error = python.execute("add(a=1)").unwrap_err();
        assert!(error.is(ExceptionKind::TypeError));
        // `*` does not show the names of the table.
        python.execute("from board import *").unwrap();
        assert!(python.global("LIMIT").unwrap().is_none());
    });
    assert_eq!(host.text(), "-30 the board 0 6\nFalse\n");
}

/// `import` reads `__path__` of the parent. Without `dynamic-modules`, the table raises for it.
#[test]
fn submodule_of_a_table() {
    let expected = if cfg!(all(feature = "import", not(feature = "dynamic-modules"))) {
        "AttributeError: module has no attribute '__path__'"
    } else {
        "ImportError: no module named 'board.part'"
    };
    with_module(&mut TestHost::default(), &BOARD, |python| {
        let error = python.execute("import board.part").unwrap_err();
        assert_eq!(error.to_string(), expected);
    });
}

/// The exception of `__path__`: a table with this entry has the files of the directory as submodules.
#[cfg(feature = "import")]
#[test]
fn table_with_a_path() {
    const PACKAGE: Module = Module {
        name: "package",
        entries: &[("__path__", Value::Text("lib"))],
    };
    let mut host = TestHost::with_files(&[("lib/part.py", "NAME = 'part'")]);
    with_module(&mut host, &PACKAGE, |python| {
        python
            .execute("import package.part\nprint(package.part.NAME)")
            .unwrap();
    });
    assert_eq!(host.text(), "part\n");
}

/// Only an `AttributeError` for `__path__` means that a module has none.
#[cfg(feature = "import")]
#[test]
fn error_for_the_path_of_a_module() {
    let source = "def __getattr__(name):\n    raise ValueError(name)";
    let mut host = TestHost::with_files(&[("value.py", source)]);
    with(&mut host, |python| {
        let error = python.execute("import value.x").unwrap_err();
        assert!(error.is(ExceptionKind::ValueError), "{error}");
    });
}

/// With an empty `sys.path` and the feature `import`, MicroPython does not look in the loaded
/// modules. `dynamic-modules` finds a module with a table there.
#[cfg(feature = "sys")]
#[test]
fn table_with_an_empty_path() {
    let found = cfg!(any(feature = "dynamic-modules", not(feature = "import")));
    with_module(&mut TestHost::default(), &BOARD, |python| {
        python.execute("import sys\nsys.path.clear()").unwrap();
        assert_eq!(python.execute("import board").is_ok(), found);
    });
}

#[cfg(feature = "float")]
#[test]
fn float_constant() {
    const MODULE: Module = Module {
        name: "constants",
        entries: &[("HALF", Value::Float(0.5))],
    };
    with_module(&mut TestHost::default(), &MODULE, |python| {
        let half = python.evaluate("__import__('constants').HALF").unwrap();
        assert_eq!(half.extract::<f32>().unwrap(), 0.5);
    });
}

/// A closure can borrow state of the program. Python can call it while it runs.
#[test]
fn closures() {
    let calls = Cell::new(0);
    let texts = RefCell::new(Vec::new());
    let again: &Callable = &|python, arguments| {
        calls.set(calls.get() + 1);
        let depth: i32 = arguments.get(1)?.extract()?;
        if depth > 0 {
            arguments.get(0)?.call(&[&arguments.get(0)?, &(depth - 1)])
        } else {
            python.none()
        }
    };
    let keep: &Callable = &|python, arguments| {
        texts.borrow_mut().push(arguments.get(0)?.to_string());
        python.none()
    };
    let entries = [
        ("again", Value::Function(Function(again))),
        ("keep", Value::Function(Function(keep))),
    ];
    let module = Module {
        name: "host",
        entries: &entries,
    };
    with_module(&mut TestHost::default(), &module, |python| {
        python
            .execute("import host\nhost.again(host.again, 3)\nhost.keep('one')\nhost.keep([2])")
            .unwrap();
    });
    assert_eq!(calls.get(), 4);
    assert_eq!(texts.into_inner(), ["one", "[2]"]);
}

#[test]
fn names_of_modules() {
    let _lock = lock();
    let mut heap = heap(65536);
    let long = "n".repeat(256);
    let module = |name| Module { name, entries: &[] };
    let modules = [
        module("board"),
        module("board"),
        module("builtins"),
        module(&long),
        module(&long[1..]),
        module(""),
    ];
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let results: Vec<_> = modules
        .iter()
        .map(|module| interpreter.register(module))
        .collect();
    let refused = Err(SetupError::ModuleName);
    assert_eq!(results, [Ok(()), refused, refused, refused, Ok(()), Ok(())]);
    assert_eq!(
        SetupError::ModuleName.to_string(),
        "the interpreter cannot add the name of the module"
    );
}

/// The arguments show their values, for a log.
#[test]
fn debug_of_arguments() {
    let module = Module {
        name: "host",
        entries: &[(
            "show",
            Value::Function(Function(&|python, arguments| {
                python.object(format!("{arguments:?}").as_str())
            })),
        )],
    };
    with_module(&mut TestHost::default(), &module, |python| {
        let text = python
            .evaluate("__import__('host').show(1, 'two')")
            .unwrap();
        assert_eq!(text.as_str(), Some("[Ok(1), Ok('two')]"));
    });
}
