# Why a Python object is a rooted handle with a lifetime

An `Object` of this crate has two unusual properties. It uses a block of the MicroPython heap, and it cannot leave the
closure of `run`. This page gives the reasons. [`DESIGN.md`](../../DESIGN.md) describes the mechanism.

## The problem

MicroPython frees an object when its garbage collector finds no address of it. The collector reads the C stack, the
registers and the root pointers of MicroPython. It does not read the memory of Rust.

A Rust program moves values freely: into a `Vec`, a `Box` or a `static`. An address of a Python object in such a place
is invisible to the collector. The object is then freed while Rust still uses it.

## The choices

**Keep handles on the stack only.** Then the collector finds them. But Rust has no way to forbid a move to the heap,
so a safe program could break the rule. This choice is not sound.

**Count references.** MicroPython does not count references, and cannot without changes to its source.

**Register each handle as a root.** This is the choice of the crate. Each handle owns a small block in the MicroPython
heap, and all these blocks are in a list that the collector reads. Rust can put the handle where it wants. The price is
one block of heap for each handle, and the time to link and unlink it.

## Why the lifetime

A root does not help after the interpreter stops: the heap is then free for other use. So each `Object` has a lifetime
that ends with the call of `run`. The compiler refuses a program that keeps the object longer. This check costs nothing
at run time.

The lifetime is new for each `run` and for each call of a module function. A program cannot mix two scopes, and a
function cannot keep its arguments. If data must live longer, convert it to a Rust value with `extract`. You can also
keep it in a global name of Python, and read it again in the next `run`.

The same lifetime explains a limit: an `Error` holds a Python object, so it cannot leave `run`. See
[how to handle errors](../how-to/handle-errors.md).

## Why Rust does not see the structures of MicroPython

The layout of a MicroPython structure depends on the configuration and on the release. If Rust copied it, a wrong copy
would corrupt memory with no error. Rust therefore sees only the address of a cell. All reads of a structure are in C,
which includes the headers of MicroPython.
