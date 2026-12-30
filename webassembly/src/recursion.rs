//! Recursion without end. The stack limit must stop it before the stack of the engine is full.

use crate::common::*;
use crate::{describe, set_call, succeed, with_heap};
use micropython_sys::*;

/// This is too slow with a collection at each safe point.
const REPETITIONS: usize = if cfg!(feature = "collect-always") {
    1
} else {
    15
};
const DEPTH: usize = if cfg!(feature = "collect-always") {
    4_000
} else {
    100_000
};

/// Each one goes through other C functions. `DEPTH` is the number of objects that the script nests.
const KINDS: &[(&str, &str)] = &[
    ("function", "def f(): return f() + 1\nf()"),
    (
        "closure",
        "def g():\n  def f(): return f() + 1\n  return f\ng()()",
    ),
    ("rust", "def f(): return call(f)\nf()"),
    ("sorted", "def f(x): return sorted([1, 2], key=f)\nf(1)"),
    ("min", "def f(x): return min([1, 2], key=f)\nf(1)"),
    ("map", "def f(x): return list(map(f, [1]))\nf(1)"),
    (
        "operator",
        "class A:\n  def __add__(self, o): return self + o\nA() + 1",
    ),
    (
        "attribute",
        "class A:\n  def __getattr__(self, n): return self.x\nA().y",
    ),
    ("constructor", "class A:\n  def __init__(self): A()\nA()"),
    ("generator", "def f(): yield from f()\nlist(f())"),
    ("iterator", "def f():\n  for x in f(): yield x\nlist(f())"),
    (
        "property",
        "class A:\n  @property\n  def x(self): return self.x\nA().x",
    ),
    (
        "str",
        "class A:\n  def __str__(self): return str(self)\nstr(A())",
    ),
    ("call", "class A: pass\na = A()\nA.__call__ = a\na()"),
    ("equal", "a = []; a.append(a); b = []; b.append(b)\na == b"),
    ("repr", "a = []\nfor i in range(DEPTH): a = [a]\nrepr(a)"),
    ("hash", "a = ()\nfor i in range(DEPTH): a = (a,)\nhash(a)"),
    (
        "next",
        "a = iter([1])\nfor i in range(DEPTH): a = map(int, a)\nnext(a)",
    ),
    (
        "json",
        "import json\na = []\nfor i in range(DEPTH): a = [a]\njson.dumps(a)",
    ),
    ("compile", "x = NESTED"),
    // Each level uses 16 bytes in linear memory, which is the least that is possible.
    ("condition", "if CONDITION: pass"),
    ("with", "async def f():\n  async with NAMES: pass"),
];

pub fn each_kind() {
    let nested = format!("{}1{}", "(-".repeat(5000), ")".repeat(5000));
    let condition = format!("{}a{}", "(a and ".repeat(5000), ")".repeat(5000));
    let names = "a, ".repeat(5000) + "a";
    for (name, source) in KINDS {
        let source = source
            .replace("DEPTH", &DEPTH.to_string())
            .replace("NESTED", &nested)
            .replace("CONDITION", &condition)
            .replace("NAMES", &names);
        let mut host = Host::default();
        with_heap(4 << 20, &mut host, || {
            set_call();
            // The engine compiles a function again when it runs often. The frames then change.
            for _ in 0..REPETITIONS {
                let failure = execute(&source).unwrap_err();
                let is_limit = match &failure.exception {
                    Some(exception) => {
                        exception.print(PRINT_EXCEPTION)
                            == "RuntimeError: maximum recursion depth exceeded"
                    }
                    None => failure.status == MEMORY,
                };
                assert!(is_limit, "{name}: {}", describe(&failure));
            }
            succeed("print(1)");
        });
        assert_eq!(host.output, "1\n", "{name}");
    }
}
