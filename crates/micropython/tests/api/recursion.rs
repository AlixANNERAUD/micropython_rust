//! The stack limit.

use micropython::*;

use crate::common::*;

#[test]
fn in_python() {
    with(&mut TestHost::default(), |python| {
        for _ in 0..3 {
            let error = python.execute("def f(): f()\nf()").unwrap_err();
            assert_eq!(
                error.to_string(),
                "RuntimeError: maximum recursion depth exceeded"
            );
        }
        python.execute("1 + 1").unwrap();
    });
}

/// Python calls Rust, which calls Python, without an end.
#[test]
fn through_rust() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "call",
            Value::Function(Function(&|_, arguments| {
                arguments.get(0)?.call(&[&arguments.get(0)?])
            })),
        )],
    };
    with_module(&mut TestHost::default(), &MODULE, |python| {
        python.execute("import host").unwrap();
        for source in [
            "host.call(host.call)",
            "def f(g): return host.call(g)\nhost.call(f)",
        ] {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::RuntimeError), "{error}");
        }
        python.execute("1 + 1").unwrap();
    });
}

/// `__str__` of an object that Rust formats.
#[test]
fn in_a_formatter() {
    with(&mut TestHost::default(), |python| {
        let list = python
            .evaluate("(lambda a: (a.append(a), a)[1])([])")
            .unwrap();
        assert!(list.to_string().ends_with("<unprintable object>"));
    });
}
