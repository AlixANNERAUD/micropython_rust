//! `Python::needs_more_lines` and `Python::execute_interactive`: a Python prompt.

use std::fmt::Write;

use micropython::*;

use crate::common::*;

/// Run each statement, and write an error where the statements write.
fn session(host: &mut TestHost, statements: &[&str]) -> String {
    host.output.clear();
    with(host, |mut python| {
        for statement in statements {
            if let Err(error) = python.execute_interactive(statement) {
                writeln!(python, "{error}").unwrap();
            }
        }
    });
    host.text().to_owned()
}

fn output(statements: &[&str]) -> String {
    session(&mut TestHost::default(), statements)
}

#[test]
fn writes_the_value_of_an_expression() {
    assert_eq!(
        output(&["1 + 2", "None", "x = 5", "x", "'a'"]),
        "3\n5\n'a'\n"
    );
    assert_eq!(output(&["x = 1; x; None; x + 1;"]), "1\n2\n");
    assert_eq!(
        output(&["print(1)", "[None, 'é', b'a']"]),
        "1\n[None, 'é', b'a']\n"
    );
    // `execute` writes no value.
    let mut host = TestHost::default();
    with(&mut host, |python| python.execute("1 + 2").unwrap());
    assert_eq!(host.text(), "");
}

#[test]
fn runs_a_block() {
    assert_eq!(output(&["for i in range(2):\n    i\n"]), "0\n1\n");
    assert_eq!(output(&["if True: 'yes'"]), "'yes'\n");
    assert_eq!(output(&["def f():\n    7\n    return 1\n", "f()"]), "1\n");
    assert_eq!(output(&["class A:\n    x = 1\n    x\n", "A.x"]), "1\n");
    let decorated = [
        "def nine(function):\n    return lambda: 9\n",
        "@nine\ndef f():\n    pass\n",
        "f()",
    ];
    assert_eq!(output(&decorated), "9\n");
}

#[test]
fn runs_a_statement_of_several_lines() {
    assert_eq!(output(&["'''a\nb'''"]), "'a\\nb'\n");
    assert_eq!(output(&["(1,\n 2)"]), "(1, 2)\n");
    assert_eq!(output(&["1 + \\\n2"]), "3\n");
}

#[test]
fn does_nothing_without_a_statement() {
    assert_eq!(
        output(&[
            "",
            "\n",
            "  ",
            "  \n\n",
            "# a comment",
            "\n# a comment\n",
            "\t# é"
        ]),
        ""
    );
    // The statement must start on the first line. A prompt gives each empty line alone.
    let syntax = "SyntaxError: invalid syntax\n";
    assert_eq!(output(&["\n1"]), syntax);
    assert_eq!(output(&["1\n\n"]), "1\n");
    assert_eq!(output(&["1  # a comment\n"]), "1\n");
}

#[test]
fn refuses_wrong_text() {
    let mut host = TestHost::default();
    let syntax = "SyntaxError: invalid syntax\n";
    assert_eq!(session(&mut host, &["1 +"]), syntax);
    assert_eq!(session(&mut host, &["1\u{0}2"]), syntax);
    assert_eq!(session(&mut host, &["(1,"]), syntax);
    assert_eq!(
        session(&mut host, &["  1"]),
        "IndentationError: unexpected indent\n"
    );
    // Two statements on two lines: none of them runs.
    let text = session(&mut host, &["a = 1\nb = 2", "a"]);
    assert_eq!(text, format!("{syntax}NameError: name 'a' isn't defined\n"));
    let text = session(&mut host, &["if True:\n    1\n2\n"]);
    assert_eq!(text, syntax);
}

#[test]
fn keeps_the_names() {
    let _lock = lock();
    let mut host = TestHost::default();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut host, |python| {
        python.execute_interactive("x = 1").unwrap();
        python.execute("x += 1").unwrap();
    });
    interpreter.run(&mut host, |python| {
        python.execute_interactive("x").unwrap();
    });
    assert_eq!(host.text(), "2\n");
}

/// The script can replace the function that writes a value. It is an ordinary name.
#[test]
fn calls_repl_print_of_the_script() {
    let statements = [
        "def __repl_print__(value):\n    print('value', value)\n",
        "1",
        "None",
        "__repl_print__ = 1",
        "2",
        "del __repl_print__",
        "3",
    ];
    assert_eq!(
        output(&statements),
        "value 1\nvalue None\nTypeError: 'int' object isn't callable\n3\n"
    );
    // `_` of CPython does not exist.
    assert_eq!(
        output(&["1", "_"]),
        "1\nNameError: name '_' isn't defined\n"
    );
}

#[test]
fn gives_the_error_of_repr() {
    let statements = [
        "class A:\n    def __repr__(self):\n        raise ValueError('no')\n",
        "A()",
        "class B:\n    def __repr__(self):\n        return self\n",
        "B()",
        "a = []; a.append(a)",
        "a",
        "1",
    ];
    let text = output(&statements);
    assert!(text.starts_with("ValueError: no\n"), "{text}");
    assert!(text.ends_with("1\n"), "{text}");
    assert_eq!(text.matches("maximum recursion depth").count(), 2, "{text}");
}

#[test]
fn stops_a_statement() {
    for statement in [
        "while True: pass",
        "class A:\n    def __repr__(self):\n        while True: pass\n",
    ] {
        let mut host = TestHost {
            polls_before_stop: Some(100),
            ..TestHost::default()
        };
        with(&mut host, |python| {
            let result = python
                .execute_interactive(statement)
                .and_then(|()| python.execute_interactive("A()"));
            assert!(matches!(result, Err(Error::Abort)));
        });
    }
}

#[test]
fn interrupts_a_statement() {
    let mut host = TestHost {
        interrupts: 10..11,
        ..TestHost::default()
    };
    let text = session(&mut host, &["while True: pass", "1"]);
    assert_eq!(text, "KeyboardInterrupt: \n1\n");
}

/// A Rust function can run a statement in the middle of a script.
#[test]
fn runs_in_a_function_of_rust() {
    const MODULE: Module = Module {
        name: "host",
        entries: &[(
            "prompt",
            Value::Function(Function(&|python, _| {
                assert!(python.needs_more_lines("(")?);
                python.execute_interactive("x")?;
                python.none()
            })),
        )],
    };
    let mut host = TestHost::default();
    with_module(&mut host, &MODULE, |python| {
        python.execute("import host\nx = 5\nhost.prompt()").unwrap();
    });
    assert_eq!(host.text(), "5\n");
}

#[test]
fn finds_that_a_statement_needs_more_lines() {
    let more = [
        "if x:",
        "if x:\n    pass",
        "if x:\n    pass\n    ",
        "for i in x:",
        "while x:",
        "try:",
        "with x:",
        "def f():",
        "class A:",
        "@f",
        "@f\ndef g():\n    pass",
        "(",
        "[1,",
        "{1: 2,",
        "f(x,\n  y,",
        "\"\"\"",
        "x = '''a\nb",
        "x = 1 + \\",
        "(\u{0}",
        "\"\"\"\u{0}",
    ];
    let complete = [
        "",
        " ",
        "\n",
        "x",
        "x = 1",
        "iffy = 1",
        "classes",
        "if x:\n    pass\n",
        "@f\ndef g():\n    pass\n",
        "x = '('",
        "x = \"[\"",
        "x = 'a\\\\'",
        "x = ')'; y = (1)",
        ")",
        "'",
        "f(x,\n  y)",
        "\"\"\"a\nb\"\"\"",
        "\u{0}",
        "\"\"\"\u{0}\"\"\"",
        "é = 1",
        "'é'",
    ];
    with(&mut TestHost::default(), |python| {
        for text in more {
            assert!(python.needs_more_lines(text).unwrap(), "{text:?}");
        }
        for text in complete {
            assert!(!python.needs_more_lines(text).unwrap(), "{text:?}");
        }
    });
}

#[cfg(feature = "extended-language")]
#[test]
fn needs_more_lines_after_async() {
    with(&mut TestHost::default(), |python| {
        assert!(python.needs_more_lines("async def f():").unwrap());
    });
}

/// Each character that the check reads, at each place of a short text.
#[test]
fn checks_each_short_text() {
    const CHARACTERS: [char; 10] = ['\'', '"', '\\', '(', ')', '\n', '@', 'i', '\u{0}', 'é'];
    with(&mut TestHost::default(), |python| {
        for length in 1..=4 {
            for mut number in 0..CHARACTERS.len().pow(length) {
                let mut text = String::new();
                for _ in 0..length {
                    text.push(CHARACTERS[number % CHARACTERS.len()]);
                    number /= CHARACTERS.len();
                }
                python.needs_more_lines(&text).unwrap();
            }
        }
    });
}

#[test]
fn reports_a_full_heap() {
    let _lock = lock();
    let mut host = TestHost::default();
    let mut heap = heap(16 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let long = "(".repeat(32 * 1024);
    interpreter.run(&mut host, |python| {
        let error = python.needs_more_lines(&long).unwrap_err();
        assert!(matches!(error, Error::Memory(_)), "{error}");
        let error = python.execute_interactive(&long).unwrap_err();
        assert!(matches!(error, Error::Memory(_)), "{error}");
        let error = python.execute_interactive("[0] * 100000").unwrap_err();
        assert!(matches!(error, Error::Memory(_)), "{error}");
        // The copy of each text is free after the call.
        for _ in 0..100 {
            assert!(python.needs_more_lines(&long[..1024]).unwrap());
        }
        python.execute_interactive("1").unwrap();
    });
    assert_eq!(host.text(), "1\n");
}
