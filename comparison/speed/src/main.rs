//! Runs a script file with one engine. Prints the result of the script and the time in milliseconds.

use std::time::Instant;

fn main() {
    let path = std::env::args().nth(1).expect("the path of a script");
    let source = std::fs::read_to_string(path).expect("a readable script");
    let start = Instant::now();
    run(&source);
    println!("{:.1}", start.elapsed().as_secs_f64() * 1000.0);
}

#[cfg(feature = "micropython")]
fn run(source: &str) {
    use micropython::{
        Arguments, Error, Function, Host, Interpreter, Limits, Module, Object, Python, Value,
    };

    struct Console;
    impl Host for Console {
        fn write(&mut self, text: &[u8]) {
            print!("{}", String::from_utf8_lossy(text));
        }
    }
    fn report<'python>(
        python: Python<'python>,
        arguments: Arguments<'_, 'python>,
    ) -> Result<Object<'python>, Error<'python>> {
        print!("{} ", arguments.get(0)?.extract::<i32>()?);
        python.none()
    }
    const HOST: Module = Module {
        name: "host",
        entries: &[("report", Value::Function(Function(&report)))],
    };

    let source = format!("from host import report\n{source}");
    let mut heap = vec![std::mem::MaybeUninit::uninit(); 16 * 1024 * 1024];
    let limits = Limits {
        stack: 256 * 1024,
        ..Limits::default()
    };
    let mut interpreter = Interpreter::new(&mut heap, limits).expect("the only interpreter");
    interpreter.register(&HOST).expect("a large heap");
    interpreter.run(&mut Console, |mut python| {
        if let Err(error) = python.execute(&source) {
            let _ = error.write_traceback(&mut python);
        }
    });
}

#[cfg(feature = "rhai")]
fn run(source: &str) {
    let mut engine = rhai::Engine::new();
    engine.register_fn("report", |value: i64| print!("{value} "));
    #[cfg(not(feature = "rhai-grain"))]
    engine.run(source).expect("a correct script");
    #[cfg(feature = "rhai-grain")]
    {
        let script = engine.compile(source).expect("a correct script");
        let program = rhai::grain::Compiler::new().compile(&script);
        assert_eq!(program.residual_count(), 0);
        let mut machine = rhai::grain::Vm::new(&engine);
        machine.run(&program).expect("a correct script");
    }
}

#[cfg(feature = "mlua")]
fn run(source: &str) {
    let lua = mlua::Lua::new();
    let report = lua.create_function(|_, value: i64| {
        print!("{value} ");
        Ok(())
    });
    let report = report.expect("sufficient memory");
    lua.globals()
        .set("report", report)
        .expect("sufficient memory");
    lua.load(source).exec().expect("a correct script");
}

#[cfg(feature = "rustpython")]
fn run(source: &str) {
    rustpython_vm::Interpreter::without_stdlib(Default::default()).enter(|vm| {
        let scope = vm.new_scope_with_builtins();
        let report = vm.new_function("report", |value: i64| print!("{value} "));
        let set = scope.globals.set_item("report", report.into(), vm);
        assert!(set.is_ok());
        if let Err(error) = vm.run_string(scope, source, "script".into()) {
            vm.print_exception(&error);
        }
    });
}

#[cfg(feature = "monty")]
fn run(source: &str) {
    use monty_types::{CompileOptions, PrintWriter, ResourceTracker};

    let source = source.replace("report(", "print(");
    monty::MontyRun::new(source, "script.py", vec![], CompileOptions::default())
        .expect("a correct script")
        .run(vec![], ResourceTracker::default(), PrintWriter::Stdout)
        .expect("a correct script");
}
