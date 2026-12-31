//! The script of `emulation/src/script.rs`, in Rhai.

use rhai::Engine;
use rhai::packages::{BasicArrayPackage, Package};

use crate::platform;

pub fn run() {
    let mut engine = Engine::new_raw();
    #[cfg(not(feature = "smallest"))]
    engine.register_global_module(rhai::packages::CorePackage::new().as_shared_module());
    engine.register_global_module(BasicArrayPackage::new().as_shared_module());
    engine.register_fn("show", |mean: i32, highest: i32| {
        platform::println!("mean {mean} max {highest}");
    });
    #[cfg(not(feature = "compiled"))]
    assert!(engine.run(include_str!("script.rhai")).is_ok());
    #[cfg(feature = "compiled")]
    {
        use rhai::grain::{Program, Vm};
        let program = include_bytes!("../../target/programs/script.bytecode");
        let program = Program::read(program).expect("the output of the example `compile`");
        assert!(Vm::new(&engine).run(&program).is_ok());
    }
}
