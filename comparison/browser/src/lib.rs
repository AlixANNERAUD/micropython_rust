//! A module for WebAssembly that runs a script with one engine. `run.mjs` calls it.

#[link(wasm_import_module = "host")]
unsafe extern "C" {
    safe fn report(value: i32);
}

/// Give a buffer for the script.
#[unsafe(no_mangle)]
extern "C" fn space(length: usize) -> *mut u8 {
    vec![0; length].leak().as_mut_ptr()
}

/// # Safety
///
/// `text` comes from [`space`], and the caller wrote `length` bytes of UTF-8.
#[unsafe(no_mangle)]
unsafe extern "C" fn run(text: *const u8, length: usize) {
    // SAFETY: The caller obeys the condition of this function.
    let source = unsafe { core::slice::from_raw_parts(text, length) };
    execute(core::str::from_utf8(source).expect("UTF-8"));
}

#[cfg(feature = "micropython")]
fn execute(source: &str) {
    use micropython::{
        Arguments, Error, Function, Host, Interpreter, Limits, Module, Object, Python, Value,
    };

    struct Silent;
    impl Host for Silent {
        fn write(&mut self, _text: &[u8]) {}
    }
    fn call<'python>(
        python: Python<'python>,
        arguments: Arguments<'_, 'python>,
    ) -> Result<Object<'python>, Error<'python>> {
        report(arguments.get(0)?.extract()?);
        python.none()
    }
    const HOST: Module = Module {
        name: "host",
        entries: &[("report", Value::Function(Function(&call)))],
    };

    let source = format!("from host import report\n{source}");
    let mut heap = vec![std::mem::MaybeUninit::uninit(); 1024 * 1024];
    let limits = Limits {
        stack: 48 * 1024,
        ..Limits::default()
    };
    let mut interpreter = Interpreter::new(&mut heap, limits).expect("the only interpreter");
    interpreter.register(&HOST).expect("a large heap");
    interpreter.run(&mut Silent, |python| {
        assert!(python.execute(&source).is_ok());
    });
}

#[cfg(feature = "rhai")]
fn execute(source: &str) {
    #[cfg(not(feature = "rhai-core"))]
    let mut engine = rhai::Engine::new();
    #[cfg(feature = "rhai-core")]
    let mut engine = {
        use rhai::packages::Package;
        let mut engine = rhai::Engine::new_raw();
        engine.register_global_module(rhai::packages::CorePackage::new().as_shared_module());
        engine
    };
    engine.register_fn("report", |value: i32| report(value));
    assert!(engine.run(source).is_ok());
}

#[cfg(feature = "rustpython")]
fn execute(source: &str) {
    rustpython_vm::Interpreter::without_stdlib(Default::default()).enter(|vm| {
        let scope = vm.new_scope_with_builtins();
        let function = vm.new_function("report", |value: i32| report(value));
        let set = scope.globals.set_item("report", function.into(), vm);
        assert!(set.is_ok());
        assert!(vm.run_string(scope, source, "script".into()).is_ok());
    });
}

#[cfg(feature = "monty")]
fn execute(source: &str) {
    use monty_types::{CompileOptions, PrintWriter, ResourceTracker};

    let source = source.replace("report(", "print(");
    let mut text = String::new();
    monty::MontyRun::new(source, "script.py", vec![], CompileOptions::default())
        .expect("a correct script")
        .run(
            vec![],
            ResourceTracker::default(),
            PrintWriter::CollectString(&mut text, None),
        )
        .expect("a correct script");
    report(text.trim().parse().expect("one number"));
}
