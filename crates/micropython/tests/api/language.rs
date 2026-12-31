//! The syntax of the feature `extended-language`.

use crate::common::*;

#[test]
fn slices() {
    with(&mut TestHost::default(), |python| {
        let source = "a = [0, 1, 2, 3]\nassert (a[1:3], a[::-1]) == ([1, 2], [3, 2, 1, 0])\n\
             a[1:3] = 'xyz'[:2],\nassert a == [0, 'xy', 3]\ndel a[1:]\nassert a == [0]\n\
             assert (1, 2, 3)[-2:] == (2, 3)\nassert b'abc'[:-1] == b'ab'\n\
             assert list(range(9)[2:4]) == [2, 3]";
        python.execute(source).unwrap();
    });
}

#[test]
fn text_formats() {
    with(&mut TestHost::default(), |python| {
        python.set_global("name", "é").unwrap();
        for source in ["f'{name}: {1 + 1:03}'", "'%s: %03d' % (name, 2)"] {
            let text = python.evaluate(source).unwrap();
            assert_eq!(text.as_str().unwrap(), "é: 002", "{source}");
        }
    });
}

#[test]
fn byte_arrays() {
    with(&mut TestHost::default(), |python| {
        let source = "a = bytearray(b'ab')\na.append(99)\na[0] = 65\na += b'd'";
        python.execute(source).unwrap();
        let bytes = python.global("a").unwrap().unwrap();
        // A script can change the memory of this object, so Rust does not get a reference to it.
        assert!(bytes.as_bytes().is_none());
        let copy = python.evaluate("bytes(a)").unwrap();
        assert_eq!(copy.as_bytes().unwrap(), b"Abcd");
    });
}

/// `__len__` is smaller or larger than the number of items.
#[test]
fn byte_array_of_wrong_length() {
    with(&mut TestHost::default(), |python| {
        let source = "class Wrong:\n  def __init__(self, length): self.length = length\n  \
             def __len__(self): return self.length\n  \
             def __iter__(self):\n    \
             for i in range(50): kept.append(b'Q' * (20 + i % 2))\n    \
             return iter([65] * 600)\n\
             kept = []\nfor length in 0, 1, 2000:\n  \
             assert bytearray(Wrong(length)) == b'A' * 600\n\
             for text in kept: assert text == b'Q' * len(text)";
        python.execute(source).unwrap();
    });
}

#[test]
fn asynchronous_functions() {
    with(&mut TestHost::default(), |python| {
        let source = "class Context:\n  async def __aenter__(self): return 1\n  \
             async def __aexit__(self, *error): log.append('exit')\n\
             class Numbers:\n  def __init__(self): self.value = 0\n  \
             def __aiter__(self): return self\n  async def __anext__(self):\n    \
             self.value += 1\n    if self.value > 2: raise StopAsyncIteration\n    \
             return self.value\n\
             log = []\nasync def add(a, b): return a + b\n\
             async def main():\n  async with Context() as one: log.append(await add(one, 1))\n  \
             async for number in Numbers(): log.append(number)\n\
             try: main().send(None)\nexcept StopIteration: log.append('end')";
        python.execute(source).unwrap();
        let log = python.global("log").unwrap().unwrap();
        assert_eq!(format!("{log:?}"), "[2, 'exit', 1, 2, 'end']");
    });
}

#[test]
fn named_expressions() {
    with(&mut TestHost::default(), |python| {
        let source = "assert (a := 2) + a == 4\nassert [b := i for i in (1, 2)] == [1, 2]\n\
             assert b == 2";
        python.execute(source).unwrap();
    });
}

/// UPSTREAM(#97): the compiler keeps the iterable on the value stack in the `else` block. A
/// jump to the loop around it left the iterable there, and the stack then left its frame.
#[test]
fn jump_in_the_else_of_async_for() {
    let class = "class Empty:\n def __aiter__(self): return self\n async def __anext__(self): raise StopAsyncIteration\n\
                 def run(task):\n try: task.send(None)\n except StopIteration as stop: return stop.value\n";
    for outer in ["for i in range(100)", "while True"] {
        for jump in ["break", "continue", "if i: break"] {
            let script = format!(
                "{class}async def f():\n i = 0\n {outer}:\n  async for v in Empty(): pass\n  else: {jump}\n return 1\nrun(f())"
            );
            with(&mut TestHost::default(), |python| {
                let error = python.execute(&script).unwrap_err();
                assert!(error.is(micropython::ExceptionKind::SyntaxError), "{error}");
            });
        }
    }
    // The loop around it still has its jumps before and after, and an inner loop has its own.
    let script = format!(
        "{class}async def f():\n total = 0\n for i in range(100):\n  if i == 1: continue\n  async for v in Empty(): break\n  \
         else:\n   for j in range(5):\n    if j == 2: break\n    total += 1\n  if i == 5: break\n return total\n\
         assert run(f()) == 10"
    );
    with(&mut TestHost::default(), |python| {
        python.execute(&script).unwrap()
    });
}
