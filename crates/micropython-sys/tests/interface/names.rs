//! More names than an interpreter can have. Only `collect-always` has a limit that is small enough for a
//! test: see `LARGEST_NAME` in `interface/port.c`.

use micropython_sys::PRINT_EXCEPTION;

use crate::common::*;

const TOO_MANY: &str = "RuntimeError: too many names";

/// The error of a script, or nothing.
fn error(source: &str) -> String {
    execute(source).err().map_or_else(String::new, |failure| {
        failure.exception.unwrap().print(PRINT_EXCEPTION)
    })
}

#[test]
fn too_many() {
    #[allow(unused_mut, reason = "only some features change it")]
    let mut host = Host::default();
    #[allow(unused_mut, reason = "only some features change it")]
    let mut sources = vec![
        "new_variable = 1",
        "def new_function(): pass",
        "class NewClass: pass",
        "type('new_type', (), {})",
        "hasattr(1, 'new_attribute')",
    ];
    #[cfg(feature = "import")]
    {
        host.files.insert("helper.py", b"fill = 1".to_vec());
        sources.push("import helper");
    }
    #[cfg(feature = "bytecode")]
    {
        let counter = include_bytes!("../../../micropython/tests/api/bytecode/counter.mpy");
        host.bytecode = Some(("counter", counter));
        sources.push("import counter");
    }
    with(&mut host, || {
        // The interpreter has the names `counter` and `helper` before the limit, but not `helper.py`.
        let fill = "counter = helper = 0\ndef old_function(count):\n    \
                    for i in range(count): hasattr(i, 'x' * (i % 40) + str(i))";
        assert_eq!(error(fill), "");
        assert_eq!(error("old_function(4000)\nold_variable = 1"), "");
        assert_eq!(error("old_function(5001)"), TOO_MANY);
        // Two times: the first error must not leave the name.
        for source in sources.iter().chain(&sources) {
            assert_eq!(error(source), TOO_MANY, "{source}");
        }
        // The names before the limit stay correct.
        assert_eq!(error("old_function(4000)\nassert old_variable == 1"), "");
    });
}
