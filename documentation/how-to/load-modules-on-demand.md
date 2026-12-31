# How to load Rust modules on demand

`Interpreter::register` adds a module before a script runs. `Host::module` gives a module when a script imports
its name for the first time. Use it when a script uses only some of your modules: a module takes no heap before
its import.

To write the modules, see [how to write a Python module in Rust](write-a-module.md). For a module in Python, see
[how to run a module as bytecode](run-bytecode.md).

## 1. Turn on the feature

```sh
cargo add micropython --features dynamic-modules
```

Without `dynamic-modules`, the interpreter does not call `Host::module`.

## 2. Give the modules to the interpreter

Put the modules in a constant table, which stays in flash. Implement `Host::module`:

```rust
use core::mem::MaybeUninit;

use micropython::{
    Arguments, Error, Function, Host, Interpreter, Limits, Module, ModuleSource, Object, Python,
    Value,
};

/// `arithmetic.double(number)`
fn double<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.object(arguments.get(0)?.extract::<i32>()? * 2)
}

const MODULES: &[Module] = &[
    Module {
        name: "sensor",
        entries: &[("LIMIT", Value::Integer(30))],
    },
    Module {
        name: "arithmetic",
        entries: &[("double", Value::Function(Function(&double)))],
    },
];

struct Console;

impl Host for Console {
    fn write(&mut self, text: &[u8]) {
        print!("{}", String::from_utf8_lossy(text));
    }

    fn module(&mut self, name: &str) -> Option<ModuleSource> {
        let module = MODULES.iter().find(|module| module.name == name)?;
        Some(ModuleSource::Rust(module))
    }
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 16 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    interpreter.run(&mut Console, |python| {
        let script = "import arithmetic, sensor\nprint(arithmetic.double(sensor.LIMIT))";
        python.execute(script).unwrap();
    });
    Ok(())
}
```

The table and its functions must be `'static`. A function of `Host::module` therefore cannot borrow a local variable
of your program. If it must, use `Interpreter::register`.

## Order of a search

At an `import`, the interpreter looks for the name in this order:

1. The modules that are loaded.
2. The built-in modules, such as `math`.
3. `Host::module`.
4. The files of `Host::files`, with the feature `import`.

Thus a module of your program replaces a file with the same name. It cannot replace a built-in module. MicroPython
lets a file replace some built-in modules, for example `json` and `time`, but `Host::module` never gets their names.

## Rules

- The module gets the name that the script asks for. `Module::name` has no effect. The example above uses it only to
  find the module in its table.
- A module stays loaded until the interpreter stops, also for later calls of `run`. The interpreter calls
  `Host::module` once for each module that it loads. For a name without a module, it calls it at each `import`.
  With an empty `sys.path`, it also calls it for a name that a file already loaded.
- `Host::module` gets no name with a dot. For `import a.b` with your module `a`, the script gets `ImportError`: a
  module of your program has no submodules. Exception: with the feature `import`, a table with the entry `__path__`
  (the name of a directory) loads its submodules from the files of that directory.
- `from plugin import missing` raises `AttributeError`, but `import plugin.missing` raises `ImportError`.
- A script chooses the name, also with `__import__`. The name can hold `/` or other characters. Check it before you
  use it in a path or a command.
