//! Calls between Rust and Python.

use std::cell::Cell as Shared;

use micropython_sys::*;

use crate::common::*;

/// Call the first argument with the other arguments.
static APPLY: Function = Function(|arguments| {
    let list = Handle::collection(LIST)?;
    for argument in &arguments[1..] {
        list.append(argument)?;
    }
    arguments[0].call(Some(&list)).map(Some)
});

static FAIL: Function = Function(|arguments| {
    let status = arguments[0].as_integer()? as i32;
    let exception = match status {
        EXCEPTION => Some(Handle::exception(KEY_ERROR, "text from Rust")?),
        _ => None,
    };
    Err(Failure {
        status,
        exception,
        place: None,
    })
});

static NOTHING: Function = Function(|_| Ok(None));

static MODULE: Module = Module(&[
    ("apply", || Handle::function(&APPLY).map(Some)),
    ("fail", || Handle::function(&FAIL).map(Some)),
    ("nothing", || Handle::function(&NOTHING).map(Some)),
    ("number", || Handle::integer(42).map(Some)),
    ("broken", || {
        Err(Failure {
            status: EXCEPTION,
            exception: Some(Handle::exception(VALUE_ERROR, "no")?),
            place: None,
        })
    }),
]);

fn exception(source: &str) -> String {
    let failure = execute(source).unwrap_err();
    assert_eq!(failure.status, EXCEPTION);
    failure.exception.unwrap().print(PRINT_EXCEPTION)
}

#[test]
fn module() {
    let mut host = Host::default();
    with(&mut host, || {
        new_module("host", &MODULE).unwrap();
        execute(
            "import host\nfrom host import number, apply\nprint(number, host.nothing(), host)\n\
             print(apply(lambda a, b: a + b, 1, 2))\nprint(hasattr(host, 'missing'))",
        )
        .unwrap();
        assert_eq!(
            exception("host.missing"),
            "AttributeError: module has no attribute 'missing'"
        );
        assert_eq!(exception("host.broken"), "ValueError: no");
        assert_eq!(
            exception("host.__getattr__(1)"),
            "TypeError: can't convert 'int' object to str implicitly"
        );
        assert!(exception("host.nothing(a=1)").starts_with("TypeError"));

        for name in ["host", "builtins", "__main__"] {
            let failure = new_module(name, &MODULE).unwrap_err();
            assert!(failure.exception.unwrap().is_kind(VALUE_ERROR), "{name}");
        }
    });
    assert_eq!(host.output, "42 None <module 'host'>\n3\nFalse\n");
}

/// A module is complete, or it does not exist.
#[test]
fn module_without_memory() {
    with(&mut Host::default(), || {
        // Each cell uses one block of the heap.
        let mut cells: Vec<_> = std::iter::from_fn(|| Handle::constant(NONE).ok()).collect();
        let mut failures = 0;
        while let Err(failure) = new_module("host", &MODULE) {
            assert_eq!(failure.status, MEMORY);
            failures += 1;
            cells.pop();
        }
        assert!(failures > 5);
        cells.clear();
        let number = evaluate("__import__('host').number").unwrap();
        assert_eq!(number.as_integer().unwrap(), 42);
    });
}

#[test]
fn failures_of_rust_functions() {
    let mut host = Host::default();
    with(&mut host, || {
        new_module("host", &MODULE).unwrap();
        execute("import host").unwrap();
        assert_eq!(exception("host.fail(1)"), "KeyError: text from Rust");
        assert_eq!(execute("host.fail(3)").unwrap_err().status, MEMORY);
        assert_eq!(
            exception("host.fail(4)"),
            "RuntimeError: maximum recursion depth exceeded"
        );
        // An exception passes through Rust, and Python catches it.
        execute(
            "try:\n  host.apply(lambda: 1 // 0)\nexcept ZeroDivisionError as error: print(error)",
        )
        .unwrap();
        // Rust stops the script.
        assert_eq!(
            execute("try: host.fail(5)\nexcept BaseException: print('no')")
                .unwrap_err()
                .status,
            ABORT
        );
        execute("host.nothing()").unwrap();
    });
    assert_eq!(host.output, "divide by zero\n");
}

thread_local! {
    static SEEN: Shared<i32> = const { Shared::new(OK) };
}

/// Call the argument, and hide the failure from Python.
static HIDE: Function = Function(|arguments| {
    let status = arguments[0].call(None).unwrap_err().status;
    SEEN.set(status);
    // No operation is possible during an abort.
    assert_eq!(Handle::integer(1).unwrap_err().status, ABORT);
    Ok(None)
});

/// An abort goes through Rust, Python, Rust and Python, although the Rust function hides it.
#[test]
fn nested_abort() {
    let mut host = Host {
        polls_before_stop: Some(20),
        ..Host::default()
    };
    with(&mut host, || {
        set_global("hide", &Handle::function(&HIDE).unwrap()).unwrap();
        set_global("apply", &Handle::function(&APPLY).unwrap()).unwrap();
        let failure = execute(
            "def loop():\n  while True: pass\n\
             def middle():\n  try: apply(hide, loop)\n  except BaseException: print('no')\n  print('no')\n\
             apply(middle)",
        )
        .unwrap_err();
        assert_eq!(failure.status, ABORT);
        assert_eq!(SEEN.get(), ABORT);
        // The abort is complete.
        Handle::integer(1).unwrap();
    });
    assert_eq!(host.output, "");
}

/// A Rust function that removes an item of its own argument list from the list.
static CLEAR: Function = Function(|arguments| {
    arguments[0].attribute("clear")?.call(None)?;
    execute("filler = [[i] for i in range(200)]")?;
    arguments[1].copy().map(Some)
});

/// Python can change the list of arguments during the call.
#[test]
fn arguments_stay_alive() {
    with(&mut Host::default(), || {
        let list = Handle::collection(LIST).unwrap();
        list.append(&list).unwrap();
        list.append(&Handle::string("a string that is not interned").unwrap())
            .unwrap();
        let result = Handle::function(&CLEAR).unwrap().call(Some(&list)).unwrap();
        assert_eq!(
            result.data(false).unwrap(),
            b"a string that is not interned"
        );
        assert_eq!(list.length().unwrap(), 0);
    });
}

/// A Rust function that returns a list of its arguments.
static COLLECT: Function = Function(|arguments| {
    let list = Handle::collection(LIST)?;
    for argument in &arguments {
        list.append(argument)?;
    }
    Ok(Some(list))
});

/// Each callee allocates memory before it reads its arguments. The arguments must stay alive,
/// although only C code holds them. There are 20: what each callee allocates first then fits in
/// the memory of the arguments, so a callee that loses them reads wrong objects.
#[test]
fn callees_that_allocate_first() {
    with(&mut Host::default(), || {
        execute(
            "def generator(*a):\n  yield from a\n\
             class Instance:\n  def __init__(self, *a): self.a = a\n  \
             def __iter__(self): return iter(self.a)\n  \
             def method(self, *a): return a\nmethod = Instance().method\n\
             def locals_(*a):\n  b = c = d = e = f = g = h = i = j = k = l = a\n  return l\n\
             def outer():\n  b = ()\n  return lambda *a: b + a\nclosure = outer()",
        )
        .unwrap();
        set_global("collect", &Handle::function(&COLLECT).unwrap()).unwrap();
        let arguments = Handle::collection(LIST).unwrap();
        for number in 0..20 {
            let text = format!("the argument {number}");
            arguments.append(&Handle::string(&text).unwrap()).unwrap();
        }
        let expected = arguments.print(PRINT_REPRESENTATION);
        for name in [
            "generator",
            "Instance",
            "method",
            "locals_",
            "closure",
            "collect",
        ] {
            let result = global(name).unwrap().call(Some(&arguments)).unwrap();
            set_global("result", &result).unwrap();
            let result = evaluate("list(result)").unwrap();
            assert_eq!(result.print(PRINT_REPRESENTATION), expected, "{name}");
        }
    });
}

#[test]
fn keyword_arguments() {
    with(&mut Host::default(), || {
        execute(
            "def simple(a, b): return a, b\n\
             assert simple(b=2, a=1) == (1, 2)\n\
             def function(a, b=2, *c, d=4, **e): return a, b, c, d, e\n\
             assert function(1) == (1, 2, (), 4, {})\n\
             assert function(b=1, a=3) == (3, 1, (), 4, {})\n\
             assert function(1, 3, 5, f=6, d=7) == (1, 3, (5,), 7, {'f': 6})",
        )
        .unwrap();
        for call in ["function(b=1)", "function(1, a=1)"] {
            assert!(exception(call).starts_with("TypeError"), "{call}");
        }
    });
}

/// `map` puts the arguments in an array that only C code holds, and nothing else holds the items.
#[test]
fn calls_from_map() {
    with(&mut Host::default(), || {
        set_global("collect", &Handle::function(&COLLECT).unwrap()).unwrap();
        execute("def items(i): return ([str(n + i) * 9] for n in range(3))").unwrap();
        for function in [
            "collect",
            "lambda *a: a",
            "lambda *a: list(zip(*a))[0]",
            "zip",
        ] {
            let result = evaluate(&format!(
                "[[list(a) for a in b] for b in map({function}, *[items(i) for i in range(8)])]"
            ))
            .unwrap();
            let expected = match function {
                "collect" | "lambda *a: a" => "[[str(n + i) * 9] for i in range(8)]",
                "zip" => "[[str(n + i) * 9 for i in range(8)]]",
                _ => "[list(str(n + i) * 9) for i in range(8)]",
            };
            let expected = evaluate(&format!("[{expected} for n in range(3)]")).unwrap();
            assert_eq!(
                result.print(PRINT_REPRESENTATION),
                expected.print(PRINT_REPRESENTATION),
                "{function}"
            );
        }
    });
}

/// `print` holds the list during `write`, and only a C frame refers to it.
#[test]
fn host_refuses_calls() {
    let mut host = Host {
        entries: Some(Vec::new()),
        ..Host::default()
    };
    with(&mut host, || {
        execute(
            "class A:\n  def __str__(self): return [[str(i) * 9] for i in range(3)]\n\
             print(A())\nfor i in range(3): pass",
        )
        .unwrap();
    });
    assert_eq!(
        host.output,
        "[['000000000'], ['111111111'], ['222222222']]\n"
    );
    let entries = host.entries.unwrap();
    assert!(entries.len() > 3 && entries.iter().all(|&status| status == STACK));
}
