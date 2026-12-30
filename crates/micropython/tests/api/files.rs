//! Scripts and modules from files of the host.

use micropython::*;

use crate::common::*;

fn run_file(host: &mut TestHost, path: &str) -> Result<(), String> {
    let result = with(host, |python| {
        python.run_file(path, &[]).map_err(|error| {
            let mut text = String::new();
            error.write_traceback(&mut text).unwrap();
            text
        })
    });
    assert!(host.open.is_none(), "a file stays open");
    result
}

#[test]
fn import() {
    let mut host = TestHost::with_files(&[
        (
            "main.py",
            "import helper\nfrom package import inner\nprint(helper.VALUE, inner.VALUE)",
        ),
        ("helper.py", "VALUE = 1"),
        ("package/__init__.py", ""),
        ("package/inner.py", "VALUE = 2"),
    ]);
    run_file(&mut host, "main.py").unwrap();
    assert_eq!(host.text(), "1 2\n");
}

#[test]
fn error_in_a_module() {
    let mut host = TestHost::with_files(&[
        ("main.py", "\nimport helper"),
        ("helper.py", "def fail():\n  return 1 // 0\nfail()"),
        ("syntax.py", "import broken"),
        ("broken.py", ")"),
        ("absent.py", "import missing"),
    ]);
    let text = run_file(&mut host, "main.py").unwrap_err();
    assert_eq!(
        text,
        "Traceback (most recent call last):\n  File \"main.py\", line 2, in <module>\n  \
         File \"helper.py\", line 3, in <module>\n  File \"helper.py\", line 2, in fail\n\
         ZeroDivisionError: divide by zero\n"
    );
    let text = run_file(&mut host, "syntax.py").unwrap_err();
    assert!(
        text.contains("File \"broken.py\", line 1\nSyntaxError"),
        "{text}"
    );
    let text = run_file(&mut host, "absent.py").unwrap_err();
    assert!(
        text.ends_with("ImportError: no module named 'missing'\n"),
        "{text}"
    );
}

#[test]
fn modules_that_import_each_other() {
    let mut host = TestHost::with_files(&[
        (
            "main.py",
            "import first\nprint(first.get(), first.second.first is first)",
        ),
        ("first.py", "import second\ndef get(): return second.VALUE"),
        ("second.py", "import first\nVALUE = 5"),
    ]);
    run_file(&mut host, "main.py").unwrap();
    assert_eq!(host.text(), "5 True\n");
}

#[test]
fn errors_of_the_host() {
    let mut host = TestHost::with_files(&[("main.py", "print(1)")]);
    let text = run_file(&mut host, "missing.py").unwrap_err();
    assert!(
        text.ends_with("OSError: (2, \"can't open missing.py\")\n"),
        "{text}"
    );
    for (number, expected) in [(5, 5), (5000, 5000), (0, 5), (-3, 5), (i32::MIN, 5)] {
        host.read_error = Some(ErrorNumber(number));
        let text = run_file(&mut host, "main.py").unwrap_err();
        assert!(text.ends_with(&format!("OSError: {expected}\n")), "{text}");
    }
}

/// The parser reads this file in more than three blocks.
const LONG: &str = concat!(
    "text = '",
    "0123456789012345678901234567890123456789012345678901234567890123456789",
    "0123456789012345678901234567890123456789012345678901234567890123456789",
    "0123456789012345678901234567890123456789012345678901234567890123456789",
    "'\n",
);

fn files_that_wait(functions: &[&'static str], count: usize) -> TestHost {
    TestHost {
        not_ready: (functions.to_vec(), count),
        ..TestHost::with_files(&[
            ("main.py", "import helper\nprint(helper.VALUE)"),
            ("helper.py", "VALUE = 1"),
            ("empty.py", ""),
            ("long.py", LONG),
        ])
    }
}

/// The interpreter calls `poll`, then the same function again.
#[test]
fn files_that_are_not_ready() {
    let functions = ["status", "open", "read", "close"];
    let mut ready = files_that_wait(&functions, 0);
    run_file(&mut ready, "main.py").unwrap();
    let mut host = files_that_wait(&functions, 3);
    run_file(&mut host, "main.py").unwrap();
    assert_eq!(host.text(), "1\n");
    let calls = ready.file_calls.len();
    assert_eq!(host.file_calls.len(), 4 * calls);
    assert_eq!(host.polls, ready.polls + 3 * calls);
}

/// `poll` can stop a script while the host is not ready. The interpreter then closes an open file, and
/// does not wait for this.
#[test]
fn stop_while_a_file_waits() {
    let calls = |function, program: fn(Python<'_>) -> bool| {
        let mut host = files_that_wait(&[function], usize::MAX);
        host.polls_before_stop = Some(2);
        assert!(with(&mut host, program), "{function}");
        assert_eq!(host.polls, 3, "{function}");
        host.file_calls
    };
    let file = |python: Python<'_>| matches!(python.run_file("empty.py", &[]), Err(Error::Abort));
    assert_eq!(calls("open", file), ["open", "open", "open"]);
    assert_eq!(
        calls("read", file),
        ["open", "read", "read", "read", "close"]
    );
    // The first call of `poll` is after `read`.
    assert_eq!(
        calls("close", file),
        ["open", "read", "close", "close", "close"]
    );
    // The stop comes while the parser reads. The interpreter calls `poll` no more.
    let long = |python: Python<'_>| matches!(python.run_file("long.py", &[]), Err(Error::Abort));
    assert_eq!(
        calls("close", long),
        ["open", "read", "read", "read", "close"]
    );
    // The first call of `poll` is at the start of the script.
    let import = |python: Python<'_>| matches!(python.execute("import helper"), Err(Error::Abort));
    assert_eq!(calls("status", import), ["status", "status"]);
}

/// `import` continues after an error of `status`.
#[test]
fn error_of_status() {
    let mut host = TestHost::with_files(&[("main.py", "import helper"), ("helper.py", "")]);
    host.status_error = Some(ErrorNumber(13));
    let text = run_file(&mut host, "main.py").unwrap_err();
    assert!(
        text.ends_with("ImportError: no module named 'helper'\n"),
        "{text}"
    );
}

/// Some editors write this mark at the start of a file. A host can give one byte for each call.
#[test]
fn byte_order_mark() {
    for block in [1, 2, 64] {
        let mut host = TestHost::with_files(&[
            ("main.py", "\u{feff}import helper\nprint(helper.VALUE)"),
            ("helper.py", "\u{feff}VALUE = 1"),
            ("empty.py", "\u{feff}"),
            ("short.py", "1"),
            // The first byte of this name is also the first byte of the mark.
            ("name.py", "\u{ff21} = 2\nprint(\u{ff21})"),
            ("second.py", "\u{feff}\u{feff}"),
        ]);
        host.block = Some(block);
        for path in ["main.py", "empty.py", "short.py", "name.py"] {
            run_file(&mut host, path).unwrap();
        }
        assert_eq!(host.text(), "1\n2\n");
        run_file(&mut host, "second.py").unwrap_err();
    }
}

/// A path that is not UTF-8 does not reach the host.
#[test]
fn name_that_is_not_text() {
    with(&mut TestHost::default(), |python| {
        let error = python.execute(r"__import__('\ud800')").unwrap_err();
        assert!(error.is(ExceptionKind::ImportError));
    });
}

// Without `sys`, the interpreter does not look in the directory of the file.
#[cfg(feature = "sys")]
#[test]
fn path_that_is_too_long() {
    let maximum = if usize::BITS < 64 { 127 } else { 255 };
    let run = |length: usize| {
        let directory = "d".repeat(length - "/lib.py".len());
        let main = format!("{directory}/m.py");
        let library = format!("{directory}/lib.py");
        let mut host = TestHost::with_files(&[(&main, "import lib"), (&library, "")]);
        run_file(&mut host, &main)
    };
    run(maximum).unwrap();
    let text = run(maximum + 1).unwrap_err();
    assert!(text.ends_with("RuntimeError: path too long\n"), "{text}");
}

#[cfg(feature = "sys")]
#[test]
fn arguments_and_directory() {
    let mut host = TestHost::with_files(&[
        (
            "scripts/main.py",
            "import sys, helper\nprint(sys.argv, sys.path[0])\nsys.exit(3)",
        ),
        ("scripts/helper.py", ""),
    ]);
    with(&mut host, |python| {
        let error = python
            .run_file("scripts/main.py", &["one", "two"])
            .unwrap_err();
        assert_eq!(error.exit_code(), Some(3));
    });
    assert_eq!(host.text(), "['scripts/main.py', 'one', 'two'] scripts\n");
}
