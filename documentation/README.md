# Documentation

The API reference is on [docs.rs](https://docs.rs/micropython). These pages add what it does not hold.

## Tutorial

- [Run a Python script from a Rust program](tutorials/first-script.md)

## How-to guides

- [Run scripts on bare metal](how-to/run-on-bare-metal.md)
- [Run scripts in a web browser](how-to/run-in-a-web-browser.md)
- [Run a script file and import other files](how-to/import-files.md)
- [Let a script open files](how-to/give-files-to-scripts.md)
- [Give a script network access](how-to/give-network-access.md)
- [Write a Python module in Rust](how-to/write-a-module.md)
- [Give objects with methods to scripts](how-to/give-objects-to-scripts.md)
- [Load Rust modules on demand](how-to/load-modules-on-demand.md)
- [Run a module as bytecode](how-to/run-bytecode.md)
- [Stop or interrupt a script, or run other tasks](how-to/stop-a-script.md)
- [Run several tasks in a script](how-to/run-several-tasks.md)
- [Use network connections in tasks](how-to/use-connections-in-tasks.md)
- [Offer a Python prompt](how-to/offer-a-prompt.md)
- [Handle errors](how-to/handle-errors.md)
- [Choose the heap and the stack](how-to/choose-heap-and-stack.md)
- [Recover a lost interpreter](how-to/recover-a-lost-interpreter.md)
- [Move from version 0.1 to version 0.2](how-to/move-from-0.1-to-0.2.md)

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
