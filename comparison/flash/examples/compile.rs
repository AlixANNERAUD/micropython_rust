//! Compiles the script for the feature `compiled`: compile <output>

fn main() {
    let path = std::env::args().nth(1).expect("the path of the output");
    let engine = rhai::Engine::new_raw();
    let script = engine.compile(include_str!("../src/script.rhai"));
    let program = rhai::grain::Compiler::new().compile(&script.expect("a correct script"));
    assert_eq!(program.residual_count(), 0);
    let bytecode = program.write().expect("sufficient memory");
    std::fs::write(path, bytecode).expect("a writable output");
}
