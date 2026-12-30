# How to recover a lost interpreter

An interpreter is lost if its `Drop` did not run and cannot run. The mark "an interpreter is active" then stays set,
and `Interpreter::new` gives `SetupError::AlreadyActive`. This occurs if your program:

- frees the stack of a coroutine that holds the interpreter and is suspended in `run`, without a `Drop`;
- forgets the interpreter, for example with `core::mem::forget`.

## Steps

1. Make sure that no code of the lost interpreter can run again. Read the conditions of `Interpreter::recover` in
   rustdoc: Rust cannot check them.
2. Call `Interpreter::recover`.
3. Make a new interpreter with `Interpreter::new`. It knows nothing of the lost one.

```rust
use core::mem::MaybeUninit;

use micropython::{Interpreter, Limits, SetupError};

fn main() -> Result<(), SetupError> {
    let mut first = [MaybeUninit::uninit(); 16 * 1024];
    let mut second = [MaybeUninit::uninit(); 16 * 1024];

    core::mem::forget(Interpreter::new(&mut first, Limits::default())?);
    let refused = Interpreter::new(&mut second, Limits::default());
    assert_eq!(refused.err(), Some(SetupError::AlreadyActive));

    // SAFETY: The program forgot the interpreter. No `run` of it is in progress, and no other
    // thread uses the crate.
    unsafe { Interpreter::recover() };

    Interpreter::new(&mut second, Limits::default())?;
    Ok(())
}
```

## If you still have the interpreter

If your program forgets a suspended coroutine that only borrows the interpreter, the interpreter value stays. Do not
call `run` on it again. Drop it, and make a new interpreter.

## To avoid this

Let each script come to its end: see [how to stop a script](stop-a-script.md).
