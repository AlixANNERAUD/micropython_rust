//! Source files and `import`.

use micropython_sys::*;

use crate::common::*;

fn host(files: &[(&'static str, &str)]) -> Host {
    let files = files
        .iter()
        .map(|(name, text)| (*name, text.as_bytes().to_vec()));
    Host {
        files: files.collect(),
        ..Host::default()
    }
}

fn kind(outcome: Outcome, kind: i32) -> bool {
    outcome.unwrap_err().exception.unwrap().is_kind(kind)
}

#[test]
fn imports() {
    let long = format!("text = '{}'\nimport second\n", "x".repeat(1000));
    let mut host = host(&[
        ("first.py", &long),
        ("second.py", "import first\nvalue = 7"),
        ("package/__init__.py", ""),
        ("package/part.py", "from . import other"),
        ("package/other.py", "name = __name__"),
        ("error.py", "1 / 0"),
    ]);
    with(&mut host, || {
        execute(
            "import first, package.part\nprint(len(first.text), first.second.value)\n\
             print(package.other.name)",
        )
        .unwrap();
        assert!(kind(execute("import missing"), IMPORT_ERROR));
        let failure = execute("import error").unwrap_err();
        let text = failure.exception.unwrap().print(PRINT_TRACEBACK);
        assert!(text.contains("File \"error.py\", line 1"), "{text}");
    });
    assert_eq!(host.output, "1000 7\npackage.other\n");
    assert!(host.open.is_none());
}

/// The file is closed after each kind of error.
#[test]
fn closes_the_file() {
    // The first token is an error, so the parser never owns the file.
    let mut host = host(&[
        ("syntax.py", "a = 1\nb = = 2"),
        ("token.py", "'\\N{x}'\n"),
        ("large.py", &"a = [1, 2, 3]\n".repeat(100)),
    ]);
    with(&mut host, || {
        assert!(kind(execute("import syntax"), SYNTAX_ERROR));
        execute("import token").unwrap_err();
    });
    assert!(host.open.is_none());
    assert_eq!(host.opened, 2);

    // A read error at each position raises `OSError`. It does not cut the source.
    for (reads, too_many_bytes) in (0..20).flat_map(|reads| [(reads, false), (reads, true)]) {
        host.reads_before_error = Some(reads);
        host.too_many_bytes = too_many_bytes;
        with(&mut host, || {
            assert!(kind(execute("import large"), OS_ERROR), "{reads}")
        });
        assert!(host.open.is_none());
    }
}

/// `poll` stops a loop in a module, and a later `import` of the module loads it again.
#[test]
fn abort_in_a_module() {
    let mut host = host(&[("endless.py", "while True: pass")]);
    host.polls_before_stop = Some(50);
    // The second script reaches the module before the next call of `poll`.
    host.poll_interval = Some(20);
    with(&mut host, || {
        for _ in 0..2 {
            assert_eq!(execute("import endless").unwrap_err().status, ABORT);
        }
    });
    assert_eq!(host.opened, 2);
}

/// Each heap size gives a result or an error, and the next `import` works or raises.
#[test]
fn small_heaps() {
    use std::mem::MaybeUninit;
    let _lock = lock();
    let mut host = host(&[(
        "module.py",
        "def f(a):\n  return [a, a + 1]\nvalue = f(1)\n",
    )]);
    let mut memory = vec![MaybeUninit::uninit(); 12 * 1024];
    let mut completed = 0;
    for size in (1024..memory.len()).step_by(32) {
        if start(&mut memory[..size]) != OK {
            continue;
        }
        completed += run(&mut host, STACK_LIMIT, || {
            let source = "held = []\ntry:\n  while True: held.append([held])\nexcept MemoryError: pass\n\
                          for _ in range(80):\n  try:\n    import module\n    module.value\n  except MemoryError:\n    if held: held.pop()\n";
            match execute(source) {
                Ok(_) => 1,
                Err(failure) => {
                    let text = failure.exception.as_ref().map(|e| e.print(PRINT_TRACEBACK));
                    assert_eq!(failure.status, MEMORY, "{size} {text:?}");
                    0
                }
            }
        });
        assert!(host.open.is_none());
        stop();
    }
    assert!(completed > 0);
}

#[test]
fn script_file() {
    let mut host = host(&[
        (
            "directory/main.py",
            "import helper\nprint(helper.value, __name__)",
        ),
        ("directory/helper.py", "value = 1"),
        ("helper.py", "value = 2"),
        ("arguments.py", "import sys\nprint(sys.argv, sys.path)"),
    ]);
    with(&mut host, || {
        run_file("directory/main.py", None).unwrap();
        assert!(kind(run_file("missing.py", None), OS_ERROR));
        if cfg!(feature = "sys") {
            let arguments = Handle::collection(LIST).unwrap();
            arguments.append(&Handle::string("one").unwrap()).unwrap();
            run_file("arguments.py", Some(&arguments)).unwrap();
            run_file("arguments.py", None).unwrap();
            // The script can put any object in `sys.path`.
            execute("sys.path = 5").unwrap();
            run_file("arguments.py", None).unwrap();
        }
    });
    if cfg!(feature = "sys") {
        assert_eq!(
            host.output,
            "1 __main__\n['arguments.py', 'one'] ['']\n['arguments.py'] ['']\n['arguments.py'] ['']\n"
        );
    } else {
        assert_eq!(host.output, "2 __main__\n");
    }
}

/// `poll` runs while the parser reads a file, because the file can have no end.
#[test]
fn abort_in_the_parser() {
    let mut host = host(&[
        ("blank.py", &"\n".repeat(1 << 20)),
        ("text.py", &"a = [1, 2, 3]\n".repeat(100)),
    ]);
    // With 0, the parser does not own the file yet.
    for polls in 0..20 {
        for name in ["blank", "text"] {
            (host.polls, host.polls_before_stop) = (0, Some(polls));
            with(&mut host, || {
                let failure = execute(&format!("import {name}")).unwrap_err();
                assert_eq!(failure.status, ABORT, "{name} {polls}");
            });
            assert!(host.open.is_none());
        }
    }
    // The number of calls stays small, also for a long file.
    (host.polls, host.polls_before_stop) = (0, None);
    host.poll_interval = Some(1000);
    with(&mut host, || {
        execute("import blank, text").unwrap();
    });
    assert_eq!(host.polls, 16);
}

/// The largest number of an error that is a small integer of MicroPython.
const LARGEST: i32 = if cfg!(target_pointer_width = "64") {
    i32::MAX
} else {
    (1 << 30) - 1
};

/// The negation of the smallest number does not fit.
#[test]
fn error_numbers() {
    let mut host = host(&[("module.py", "")]);
    host.reads_before_error = Some(0);
    for (error, number) in [(-13, 13), (i32::MIN, 5), (-LARGEST, LARGEST.into())] {
        host.error = Some(error);
        with(&mut host, || {
            for path in ["missing.py", "module.py"] {
                let exception = run_file(path, None).unwrap_err().exception.unwrap();
                assert!(exception.is_kind(OS_ERROR));
                let value = exception.attribute("value").unwrap();
                assert_eq!(value.as_integer().unwrap(), number, "{path}");
            }
        });
    }
}
