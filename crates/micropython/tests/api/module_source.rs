//! Modules that the host gives at their first import.

use micropython::*;

use crate::common::*;

fn double<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.object(arguments.get(0)?.extract::<i32>()? * 2)
}

/// The host gives this table for `plugin`, so its own name has no effect.
const PLUGIN: Module = Module {
    name: "other",
    entries: &[
        ("LIMIT", Value::Integer(30)),
        ("double", Value::Function(Function(&double))),
    ],
};

/// A host that records each name that it gets.
#[derive(Default)]
struct Source {
    test: TestHost,
    names: Vec<String>,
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
        (name == "plugin").then_some(ModuleSource::Rust(&PLUGIN))
    }
}

/// Run a program with a new interpreter that has the registered module `board`.
fn with_source<R>(host: &mut Source, program: impl for<'python> FnOnce(Python<'python>) -> R) -> R {
    const BOARD: Module = Module {
        name: "board",
        entries: &[],
    };
    let _lock = lock();
    let mut heap = heap(256 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.register(&BOARD).unwrap();
    interpreter.run(host, program)
}

fn import_error<'python>(python: &mut Python<'python>, source: &str, message: &str) {
    let error = python.execute(source).unwrap_err();
    assert_eq!(error.to_string(), message, "{source}");
}

#[test]
fn from_the_host() {
    let mut host = Source::default();
    with_source(&mut host, |python| {
        python
            .execute("import plugin\nprint(plugin.LIMIT, plugin.double(4))")
            .unwrap();
        python.execute("from plugin import double").unwrap();
        // The names of MicroPython do not reach the host.
        python.execute("import builtins, __main__").unwrap();
    });
    assert_eq!(host.test.text(), "30 8\n");
    assert_eq!(host.names, ["plugin"]);
}

#[test]
fn one_call_for_each_name() {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut first = Source::default();
    interpreter.run(&mut first, |python| {
        python
            .execute("import plugin\nimport plugin as again\nassert plugin is again")
            .unwrap();
    });
    let mut second = Source::default();
    interpreter.run(&mut second, |python| {
        python
            .execute("import plugin\nprint(plugin.LIMIT)")
            .unwrap();
    });
    assert_eq!(second.test.text(), "30\n");
    assert_eq!(first.names, ["plugin"]);
    assert!(second.names.is_empty());
}

#[test]
fn unknown_name() {
    let mut host = Source::default();
    with_source(&mut host, |mut python| {
        let message = "ImportError: no module named 'missing'";
        import_error(&mut python, "import missing", message);
    });
    assert_eq!(host.names, ["missing"]);
}

#[test]
fn name_of_the_script() {
    let mut host = Source::default();
    with_source(&mut host, |mut python| {
        python
            .execute("import plugin\nprint(plugin.__name__)")
            .unwrap();
        let message = "ImportError: no module named 'other'";
        import_error(&mut python, "import other", message);
    });
    assert_eq!(host.test.text(), "plugin\n");
    assert_eq!(host.names, ["plugin", "other"]);
}

#[test]
fn dotted_name() {
    let mut host = Source::default();
    with_source(&mut host, |mut python| {
        let message = "ImportError: no module named 'plugin.part'";
        import_error(&mut python, "import plugin.part", message);
        import_error(&mut python, "from plugin.part import x", message);
        // The same for a registered module.
        let message = "ImportError: no module named 'board.part'";
        import_error(&mut python, "import board.part", message);
        // The first part of a name can start with a dot.
        for name in [".", ".plugin", "..", "a\\x00.plugin"] {
            let error = python
                .execute(&format!("__import__('{name}')"))
                .unwrap_err();
            assert!(error.is(ExceptionKind::ImportError), "{name}: {error}");
        }
    });
    assert!(
        host.names.iter().all(|name| !name.contains('.')),
        "{:?}",
        host.names
    );
    host.names.retain(|name| !name.starts_with('a'));
    // Without `import`, MicroPython does not load the parts of a dotted name.
    let names: &[&str] = if cfg!(feature = "import") {
        &["plugin"]
    } else {
        &[]
    };
    assert_eq!(host.names, names);
}

/// A script can give a name that no identifier has.
#[test]
fn name_that_is_not_utf8() {
    let mut host = Source::default();
    with_source(&mut host, |python| {
        let error = python.execute("__import__('\\ud800')").unwrap_err();
        assert!(error.is(ExceptionKind::ImportError));
    });
    assert!(host.names.is_empty());
}

#[test]
fn registered_module() {
    let mut host = Source::default();
    with_source(&mut host, |python| {
        python.execute("import board").unwrap();
        #[cfg(feature = "sys")]
        python
            .execute("import sys\nsys.path.clear()\nimport board")
            .unwrap();
    });
    assert!(host.names.iter().all(|name| name != "board"));
}

#[cfg(all(feature = "import", feature = "math"))]
#[test]
fn order() {
    let mut host = Source {
        test: TestHost::with_files(&[("plugin.py", "LIMIT = 1"), ("plain.py", "LIMIT = 2")]),
        ..Source::default()
    };
    with_source(&mut host, |python| {
        python
            .execute(
                "import math, plugin, plain\nprint(math.floor(2.5), plugin.LIMIT, plain.LIMIT)",
            )
            .unwrap();
    });
    assert_eq!(host.test.text(), "2 30 2\n");
    assert_eq!(host.names, ["plugin", "plain"]);
}

/// MicroPython lets a file replace such a module, but the host never gets its name.
#[cfg(feature = "json")]
#[test]
fn extensible_built_in() {
    let mut host = Source::default();
    with_source(&mut host, |python| {
        python
            .execute("import json, ujson\nassert json is ujson")
            .unwrap();
    });
    assert!(host.names.is_empty(), "{:?}", host.names);
}

/// With an empty `sys.path`, MicroPython does not look in the loaded modules.
#[cfg(all(feature = "import", feature = "sys"))]
#[test]
fn empty_path() {
    let mut host = Source {
        test: TestHost::with_files(&[("plain.py", "")]),
        ..Source::default()
    };
    with_source(&mut host, |mut python| {
        python
            .execute(
                "import sys, plain\nsys.path.clear()\n\
                 import plugin\nimport plugin as again\nprint(plugin is again)",
            )
            .unwrap();
        // A module from a file stays hidden, as without the host.
        let message = "ImportError: no module named 'plain'";
        import_error(&mut python, "import plain", message);
    });
    assert_eq!(host.test.text(), "True\n");
    assert_eq!(host.names, ["plain", "plugin", "plain"]);
}

/// The allocation that fails moves through each step of the import.
#[test]
fn full_heap() {
    let _lock = lock();
    let mut failures = 0;
    for size in (4096..6144).step_by(32) {
        let mut heap = heap(size);
        let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
        interpreter.run(&mut Source::default(), |python| {
            python
                .execute("def load():\n    import plugin\n    return plugin.LIMIT")
                .unwrap();
            let load = python.global("load").unwrap().unwrap();
            // Each object is independent, so one old word on the stack keeps only one of them.
            let mut objects = Vec::new();
            while let Ok(object) = python.list(core::iter::empty::<i32>()) {
                objects.push(object);
            }
            loop {
                match load.call(&[]) {
                    Ok(limit) => break assert_eq!(limit.extract::<i32>().unwrap(), 30),
                    Err(Error::Memory(_)) => failures += 1,
                    Err(error) => panic!("{size}: {error}"),
                }
                assert!(objects.pop().is_some(), "{size}: no memory left to release");
            }
        });
    }
    assert!(failures > 0);
}
