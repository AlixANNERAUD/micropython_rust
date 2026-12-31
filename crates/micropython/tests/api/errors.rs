//! An error at each place where a script can raise.

use std::fmt::Write;

use micropython::*;

use crate::common::*;

fn traceback(error: &Error) -> String {
    let mut text = String::new();
    error.write_traceback(&mut text).unwrap();
    text
}

#[test]
fn syntax() {
    with(&mut TestHost::default(), |python| {
        let error = python.execute("a = 1\nb = )").unwrap_err();
        assert!(error.is(ExceptionKind::SyntaxError));
        assert_eq!(error.to_string(), "SyntaxError: invalid syntax");
        assert_eq!(
            traceback(&error),
            "Traceback (most recent call last):\n  File \"<string>\", line 2\nSyntaxError: invalid syntax\n"
        );
        // One expression, not a statement.
        let error = python.evaluate("a = 1").unwrap_err();
        assert!(error.is(ExceptionKind::SyntaxError));
    });
}

#[test]
fn run_time() {
    with(&mut TestHost::default(), |python| {
        let error = python
            .execute("def function():\n  return missing\n\nfunction()")
            .unwrap_err();
        assert!(error.is(ExceptionKind::NameError));
        assert!(error.is(ExceptionKind::BaseException));
        assert!(!error.is(ExceptionKind::TypeError));
        assert_eq!(error.exit_code(), None);
        let Error::Exception(exception) = &error else {
            panic!("{error}");
        };
        assert_eq!(exception.type_name(), "NameError");
        assert_eq!(exception.to_string(), "name 'missing' isn't defined");
        assert_eq!(
            traceback(&error),
            "Traceback (most recent call last):\n  File \"<string>\", line 4, in <module>\n  \
             File \"<string>\", line 2, in function\nNameError: name 'missing' isn't defined\n"
        );
    });
}

/// Rust can raise each kind of exception, and recognize it.
#[test]
fn kinds() {
    with(&mut TestHost::default(), |python| {
        for (kind, name) in [
            (ExceptionKind::BaseException, "BaseException"),
            (ExceptionKind::AttributeError, "AttributeError"),
            (ExceptionKind::ImportError, "ImportError"),
            (ExceptionKind::IndexError, "IndexError"),
            (ExceptionKind::KeyError, "KeyError"),
            (ExceptionKind::NameError, "NameError"),
            (ExceptionKind::NotImplementedError, "NotImplementedError"),
            (ExceptionKind::OsError, "OSError"),
            (ExceptionKind::OverflowError, "OverflowError"),
            (ExceptionKind::RuntimeError, "RuntimeError"),
            (ExceptionKind::SyntaxError, "SyntaxError"),
            (ExceptionKind::TypeError, "TypeError"),
            (ExceptionKind::ValueError, "ValueError"),
        ] {
            let error = python.error(kind, "text");
            assert_eq!(error.to_string(), format!("{name}: text"));
            assert!(error.is(kind) && error.is(ExceptionKind::BaseException));
        }
    });
}

#[test]
fn in_a_rust_function() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[
            (
                "fail",
                Value::Function(Function(&|python, _| {
                    Err(python.error(ExceptionKind::ValueError, "text from Rust"))
                })),
            ),
            (
                "call",
                Value::Function(Function(&|_, arguments| arguments.get(0)?.call(&[]))),
            ),
        ],
    };
    let mut host = TestHost::default();
    with_module(&mut host, &MODULE, |python| {
        let error = python.execute("import host\nhost.fail()").unwrap_err();
        assert_eq!(error.to_string(), "ValueError: text from Rust");
        assert!(traceback(&error).contains("line 2, in <module>"));
        // The error passes through Rust, and Python catches it.
        python
            .execute("try: host.call(lambda: 1 // 0)\nexcept ZeroDivisionError as e: print(e)")
            .unwrap();
        // The script calls Rust with too few arguments, or with an object that is not a function.
        let error = python.execute("host.call()").unwrap_err();
        assert_eq!(error.to_string(), "TypeError: missing argument");
        let error = python.execute("host.call(1)").unwrap_err();
        assert_eq!(error.to_string(), "TypeError: 'int' object isn't callable");
    });
    assert_eq!(host.text(), "divide by zero\n");
}

#[test]
fn inside_print() {
    let mut host = TestHost::default();
    with(&mut host, |python| {
        let error = python
            .execute("class C:\n  def __str__(self): return 1 // 0\nprint('before', C())")
            .unwrap_err();
        assert_eq!(error.to_string(), "ZeroDivisionError: divide by zero");
    });
    assert_eq!(host.text(), "before ");
}

#[test]
fn exit() {
    with(&mut TestHost::default(), |python| {
        for (source, code) in [
            ("raise SystemExit", 0),
            ("raise SystemExit(None)", 0),
            ("raise SystemExit(3)", 3),
            ("raise SystemExit(-1)", -1),
            ("raise SystemExit(False)", 0),
            ("raise SystemExit(True)", 1),
            ("raise SystemExit('text')", 1),
            ("class Exit(SystemExit): pass\nraise Exit(4)", 4),
        ] {
            let error = python.execute(source).unwrap_err();
            assert!(matches!(error, Error::Exit(_)), "{source}: {error}");
            assert_eq!(error.exit_code(), Some(code), "{source}");
        }
        let error = python.execute("raise SystemExit(3)").unwrap_err();
        assert_eq!(error.to_string(), "SystemExit: 3");
    });
}

/// The token gives the text to the host, also if the heap is full.
#[test]
fn traceback_to_the_host() {
    let mut host = TestHost::default();
    with(&mut host, |mut python| {
        let error = python.execute("print('before')\nmissing").unwrap_err();
        error.write_traceback(&mut python).unwrap();
        python.execute("print('after')").unwrap();

        let error = python.execute("a = []\nwhile True: a = [a]").unwrap_err();
        error.write_traceback(&mut python).unwrap();
        while python.none().map(std::mem::forget).is_ok() {}
        error.write_traceback(&mut python).unwrap();
    });
    assert_eq!(
        host.text(),
        "before\nTraceback (most recent call last):\n  File \"<string>\", line 2, in <module>\n\
         NameError: name 'missing' isn't defined\nafter\n\
         Traceback (most recent call last):\n  File \"<string>\", line 2, in <module>\nMemoryError\n\
         Traceback (most recent call last):\n  File \"<string>\", line 2, in <module>\nMemoryError\n"
    );
}

/// The program can put any object in an error.
#[test]
fn errors_of_the_program() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "fail",
            Value::Function(Function(&|python, arguments| {
                Err(match arguments.get(0)?.extract::<i32>()? {
                    0 => Error::Exception(python.object("not an exception")?),
                    1 => Error::Exit(python.none()?),
                    2 => Error::Memory(MemoryPlace::default()),
                    3 => Error::Stack,
                    _ => Error::Abort,
                })
            })),
        )],
    };
    with_module(&mut TestHost::default(), &MODULE, |python| {
        python.execute("import host").unwrap();
        for (source, text) in [
            (
                "host.fail(0)",
                "TypeError: exceptions must derive from BaseException",
            ),
            (
                "host.fail(1)",
                "TypeError: exceptions must derive from BaseException",
            ),
            ("host.fail(2)", "MemoryError"),
            (
                "host.fail(3)",
                "RuntimeError: maximum recursion depth exceeded",
            ),
            ("host.fail(4)", "the program stopped the script"),
        ] {
            assert_eq!(
                python.execute(source).unwrap_err().to_string(),
                text,
                "{source}"
            );
        }
        let wrong = Error::Exit(python.object("text").unwrap());
        assert_eq!(wrong.exit_code(), Some(1));
        assert!(!wrong.is(ExceptionKind::BaseException));
        assert_eq!(traceback(&wrong), "'text'\n");
        assert_eq!(
            traceback(&Error::Memory(MemoryPlace::default())),
            "MemoryError\n"
        );
    });
}

/// The error works with the traits of Rust.
#[test]
fn as_a_rust_error() {
    fn run<'python>(python: Python<'python>) -> Result<(), Box<dyn std::error::Error + 'python>> {
        let mut text = String::new();
        write!(text, "{}", python.evaluate("1 + 1")?)?;
        python.execute("missing")?;
        Ok(())
    }
    with(&mut TestHost::default(), |python| {
        assert_eq!(
            run(python).unwrap_err().to_string(),
            "NameError: name 'missing' isn't defined"
        );
    });
}
