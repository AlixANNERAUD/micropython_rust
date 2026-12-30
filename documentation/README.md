# Documentation

The API reference is on [docs.rs](https://docs.rs/micropython). These pages add what it does not hold.

## Tutorial

- [Run a Python script from a Rust program](tutorials/first-script.md)

## How-to guides

- [Run scripts on bare metal](how-to/run-on-bare-metal.md)
- [Run a script file and import other files](how-to/import-files.md)
- [Write a Python module in Rust](how-to/write-a-module.md)
- [Stop a script or run other tasks](how-to/stop-a-script.md)
- [Handle errors](how-to/handle-errors.md)
- [Choose the heap and the stack](how-to/choose-heap-and-stack.md)
- [Recover a lost interpreter](how-to/recover-a-lost-interpreter.md)

<!-- how-to/run-in-a-web-browser.md: add it when the WebAssembly target is complete. -->

## Reference

- [Features and sizes](reference/features.md)
- [Limits](reference/limits.md)
- [What Python a script can use](reference/language.md)
- [Targets](reference/targets.md)

## Explanation

- [Design](../DESIGN.md)
- [Threat model](explanation/threat-model.md)
- [Why a Python object is a rooted handle](explanation/handles.md)
- [Alternatives](explanation/alternatives.md)
