//! Use of the C stack that MicroPython does not check. `interface/recursion.h` and `alloca` in
//! `interface/mpconfigport.h` add the checks.

use std::mem::{MaybeUninit, size_of};

use micropython_sys::*;

use crate::common::*;

/// The stack limit of these tests.
const STACK: usize = 64 * 1024;

/// More levels than the limit permits, with the smallest frame. A test with a collection at each
/// allocation needs a time that grows with the square of this number.
const LEVELS: usize = if cfg!(target_family = "wasm") {
    3500
} else {
    2500
};

/// Each source must raise `RuntimeError`. The interpreter must work after it.
fn raises(sources: impl IntoIterator<Item = String>) {
    raises_with_heap(1024 * 1024, sources);
}

fn raises_with_heap(size: usize, sources: impl IntoIterator<Item = String>) {
    let _lock = lock();
    for source in sources {
        let mut heap = vec![MaybeUninit::uninit(); size];
        assert_eq!(start(&mut heap), OK);
        run(&mut Host::default(), STACK, || {
            let start = &source[..source.len().min(80)];
            let failure = execute(&source).expect_err(start);
            assert_eq!(failure.status, EXCEPTION, "{start}");
            let exception = failure.exception.unwrap();
            assert_eq!(
                exception.print(PRINT_EXCEPTION),
                "RuntimeError: maximum recursion depth exceeded",
                "{start}"
            );
            execute("assert [1, (2, {3: 4})] == [1, (2, {3: 4})]").unwrap();
        });
        stop();
    }
}

#[test]
fn comparisons() {
    let nested = |inner: &str, outer: &str, operation: &str| {
        format!(
            "def nested():\n  a = {inner}\n  for i in range({LEVELS}): a = {outer}\n  return a\n\
             a = nested()\nb = nested()\n{operation}"
        )
    };
    raises([
        nested("1", "[a]", "a == b"),
        nested("1", "[a]", "a < b"),
        nested("1", "(a,)", "a >= b"),
        nested("1", "[a]", "a in [b]"),
        nested("1", "{1: a}", "a == b"),
        nested("1", "{1: a}", "a in {1: b}.values()"),
        "a = []\na.append(a)\nb = []\nb.append(b)\na == b".into(),
    ]);
}

#[test]
fn hashes() {
    let nested =
        |operation: &str| format!("a = ()\nfor i in range({LEVELS}): a = (a,)\n{operation}");
    raises([nested("hash(a)"), nested("{a: 1}"), nested("a in {1, 2}")]);
}

#[test]
fn calls() {
    let class = |statements: &str| format!("class C: pass\nc = C()\n{statements}");
    raises([
        class("C.__call__ = c\nc()"),
        class("C.__call__ = c\nc(1, 2, 3, 4, 5, 6)"),
        class("C.__init__ = C\nC()"),
        class("C.__new__ = C\nC()"),
        class("C.__len__ = len\nlen(c)"),
        class("C.__hash__ = hash\nhash(c)"),
        class("C.__call__ = c\nC.__getitem__ = c\nc[1]"),
    ]);
}

#[test]
fn compilation() {
    let nested = |before: &str, open: &str, middle: &str, close: &str, after: &str| {
        let (open, close) = (open.repeat(LEVELS), close.repeat(LEVELS));
        format!("{before}{open}{middle}{close}{after}")
    };
    raises([
        nested("a = ", "(", "1", ",)", ""),
        nested("a = ", "[", "", "]", ""),
        nested("a = 1\na = ", "-", "a", "", ""),
        nested("a = ", "1 if a else ", "1", "", ""),
        nested("if ", "(a and ", "a", ")", ": pass"),
        // The compiler makes a loop of a recursion in the last item, which uses no stack.
        nested("", "[", "a", ", b]", " = 1"),
        nested("", "(", "a", ", b)", " = 1"),
        nested("for ", "[", "a", ", b]", " in b: pass"),
        nested("del ", "(", "a", ", b)", ""),
        nested("with ", "a, ", "a", "", ": pass"),
        nested("[1 ", "for a in b ", "", "", "]"),
    ]);
}

#[cfg(feature = "extended-language")]
#[test]
fn compilation_of_extended_language() {
    let names = "a, ".repeat(LEVELS);
    let (open, close) = ("(b := ".repeat(LEVELS), ")".repeat(LEVELS));
    let slices = "a[1:".repeat(LEVELS) + "1" + &"]".repeat(LEVELS);
    // The parser needs a large heap for the slices.
    let sources = [
        format!("async def f():\n  async with {names}a: pass"),
        format!("a = {open}1{close}"),
        format!("a = {slices}"),
    ];
    raises_with_heap(4 * 1024 * 1024, sources);
}

/// With a full heap, MicroPython puts the arguments or the state of a function on the stack.
#[test]
fn large_frames() {
    // The heap has space for the list and for one copy of the arguments, but not for two.
    let count = STACK / 2;
    raises_with_heap(
        count * size_of::<usize>() * 5 / 2,
        [format!("a = [0] * {count}\nmethod = ''.format\nmethod(*a)")],
    );
    // The name of a module. The parser needs a large heap for it.
    raises_with_heap(4 * 1024 * 1024, [format!("import a{}", ".a".repeat(STACK))]);
    let zeros = "0,".repeat(STACK / 4);
    raises([format!(
        "def large(): return max({zeros})\ndef full():\n  held = []\n  size = 500000\n  \
         while size > 100:\n    try: held.append(bytes(size))\n    \
         except MemoryError: size //= 2\n  \
         try: large()\n  finally: held.clear()\nfull()"
    )]);
}

/// `__call__` has no `self` when it is a class or a static method.
#[test]
fn call_without_self() {
    with(&mut Host::default(), || {
        execute(
            "class C: pass\nc = C()\nC.__call__ = list\nassert c() == []\n\
             C.__call__ = staticmethod(lambda *arguments: arguments)\nassert c(1, 2) == (1, 2)",
        )
        .unwrap();
    });
}
