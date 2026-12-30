# How to choose the heap and the stack

You give the interpreter two amounts of memory: the heap for Python objects, and a part of the stack for calls. The
[measured sizes](../reference/features.md) give a first value.

## Choose the stack limit

`Limits::stack` is the number of bytes of the stack that the interpreter can use, from the call of `run`. The crate
cannot check it. A value that is too large permits a stack overflow.

1. Find the free stack at the place where your program calls `run`. On a microcontroller, subtract the static
   variables from the RAM of the stack in the linker script. Or write a pattern to the free stack, run the program,
   and find the last word that changed.
2. Subtract the stack that your `Host` functions and module functions use, and the stack of interrupts that use the
   same stack.
3. Set `Limits::stack` to the result, or to a smaller value.
4. Run a script with a deep recursion, such as `def f(): f()` and then `f()`. It must end with
   `RuntimeError: maximum recursion depth exceeded`, not with a fault.
5. Run your scripts. If a script raises this `RuntimeError` too early, give the interpreter more stack.

The interpreter keeps a margin of the limit for itself: see [the limits](../reference/limits.md). The default of 8 KB
permits about 28 nested calls on Cortex-M4F, and a debug build uses much more stack than a release build: see
[the depth of calls](../reference/limits.md#depth-of-calls).

## Choose the heap

The heap holds the compiled script, its objects, the names, and one small block for each `Object` that your program
holds.

1. Take your largest script, with its largest data.
2. Run it with a large heap. Then make the heap smaller until you get `SetupError::OutOfMemory` or `Error::Memory`.
3. Add a reserve. The collector cannot move objects, so free memory can be in parts that are too small.

A 64-bit computer needs more heap than a 32-bit microcontroller for the same script. Measure on your target.

This function tells if a script runs with a heap of a given size:

```rust
use core::mem::MaybeUninit;

use micropython::{Error, Host, Interpreter, Limits};

struct Silent;

impl Host for Silent {
    fn write(&mut self, _: &[u8]) {}
}

fn fits(heap: &mut [MaybeUninit<u8>], script: &str) -> bool {
    let Ok(mut interpreter) = Interpreter::new(heap, Limits::default()) else {
        return false;
    };
    interpreter.run(&mut Silent, |python| {
        !matches!(python.execute(script), Err(Error::Memory))
    })
}

fn main() {
    let mut heap = [MaybeUninit::uninit(); 16 * 1024];
    assert!(fits(&mut heap, "print(sum([1, 2, 3]))"));
    assert!(!fits(&mut heap, "a = [0] * 100000"));
}
```
