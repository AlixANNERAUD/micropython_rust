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
