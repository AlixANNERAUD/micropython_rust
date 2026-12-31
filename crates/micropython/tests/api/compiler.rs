//! Counts that the compiler cannot keep in their fields.
//!
//! UPSTREAM(compiler-counts): each script here wrote outside its frame, or read a wrong value. One
//! more test is in `micropython-sys`: `tests/interface/counts.rs`.

use micropython::*;

use crate::common::*;

/// Run a script in a new interpreter with a heap of `megabytes`.
fn run(megabytes: usize, script: &str) -> Result<(), String> {
    let _lock = lock();
    let mut heap = heap(megabytes * 1024 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut TestHost::default(), |python| {
        python.execute(script).map_err(|error| {
            assert!(error.is(ExceptionKind::SyntaxError), "{error}");
            error.to_string()
        })
    })
}

fn accepts(megabytes: usize, script: &str) {
    assert_eq!(run(megabytes, script), Ok(()));
}

fn refuses(megabytes: usize, script: &str) {
    assert_eq!(
        run(megabytes, script),
        Err("SyntaxError: too complex to compile".to_owned())
    );
}

/// `count` items with commas between them.
fn items(count: usize, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect::<Vec<_>>().join(",")
}

#[test]
fn arguments_of_a_call() {
    let define = "def f(*a, **k): return len(a) + len(k)\n\
                  class C:\n def m(self, *a, **k): return len(a) + len(k)\n";
    let positional = |count| items(count, |_| "0".to_owned());
    let keywords = |count| items(count, |i| format!("k{i}=0"));
    for function in ["f", "C().m"] {
        for arguments in [positional(255), keywords(255)] {
            accepts(1, &format!("{define}assert {function}({arguments}) == 255"));
        }
        for arguments in [
            positional(256),
            keywords(256),
            format!("*(),{}", positional(255)),
            // The virtual machine saw no argument here, and one keyword.
            format!("{},k=0", positional(256)),
        ] {
            refuses(1, &format!("{define}{function}({arguments})"));
        }
    }
}

#[test]
fn targets_around_a_starred_target() {
    let names = |count| items(count, |i| format!("a{i}"));
    for (count, accepted) in [(255, true), (256, false)] {
        for targets in [
            format!("{},*b", names(count)),
            format!("*b,{}", names(count)),
        ] {
            let script = format!(
                "def f():\n for i in range(40):\n  {targets} = range(300)\n  assert len(b) == 300 - {count}\nf()"
            );
            if accepted {
                accepts(1, &script);
            } else {
                refuses(1, &script);
            }
        }
    }
}

#[test]
fn variables_of_a_closure() {
    let script = |count| {
        format!(
            "def outer():\n {} = range({count})\n def inner(): return ({})\n return inner\nassert len(outer()()) == {count}",
            items(count, |i| format!("a{i}")),
            items(count, |i| format!("a{i}")),
        )
    };
    accepts(1, &script(255));
    refuses(1, &script(256));
}

/// A variable of a closure is a cell. The bytecode has the number of its local in one byte.
#[test]
fn place_of_a_variable_of_a_closure() {
    let after_locals = |count| {
        let locals: String = (0..count).map(|i| format!(" v{i} = {i}\n")).collect();
        format!("def f():\n{locals} x = 5\n def g(): return x\n return g()\nassert f() == 5")
    };
    // `g` is a local too.
    accepts(1, &after_locals(254));
    refuses(1, &after_locals(255));
    let parameter = |count| {
        format!(
            "def f({}):\n def g(): return p{}\n return g()\nassert f(*range({count})) == {}",
            items(count, |i| format!("p{i}")),
            count - 1,
            count - 1,
        )
    };
    accepts(1, &parameter(256));
    refuses(1, &parameter(257));
}

/// `break` and `continue` have the number of their target in 15 bits.
#[test]
fn jumps_of_a_function() {
    // `if 0: pass` takes a number and gives no code.
    let script = |count, body: &str| {
        format!(
            "def f():\n{} n = 0\n while n < 100:\n  n += 1\n  {body}\n return n\nassert f() >= 1",
            " if 0: pass\n".repeat(count)
        )
    };
    for body in ["break", "continue"] {
        accepts(8, &script(32_000, body));
        refuses(8, &script(33_000, body));
    }
    // Here the number has more than 16 bits.
    refuses(16, &script(66_000, "continue"));
}

/// `break` and `continue` have the number of blocks that they leave in 7 bits.
#[test]
fn blocks_that_a_jump_leaves() {
    for jump in ["break", "continue"] {
        let script = |count| {
            format!(
                "class C:\n def __enter__(self): pass\n def __exit__(self, *a): pass\nc = C()\n\
                 def f():\n for i in range(100):\n  for j in (1,):\n   with {}:\n    {jump}\n return i\nassert f() == 99",
                items(count, |_| "c".to_owned())
            )
        };
        accepts(1, &script(127));
        refuses(1, &script(128));
        refuses(1, &script(256));
    }
}

/// The value stack and the local variables of a frame have 16 bits together.
#[test]
fn size_of_a_frame() {
    let list = |count| items(count, |_| "x".to_owned());
    let module = |count| format!("x = 1\na = [{}]\nassert len(a) == {count}", list(count));
    accepts(8, &module(65_535));
    refuses(8, &module(65_536));
    // The number of the stack alone did not fit.
    refuses(8, &module(70_000));
    // Each number fits, the sum does not.
    let locals: String = (0..300).map(|i| format!(" v{i} = 0\n")).collect();
    let function = format!(
        "x = 1\ndef f():\n{locals} return len([{}])\nf()",
        list(65_300)
    );
    refuses(8, &function);
}
