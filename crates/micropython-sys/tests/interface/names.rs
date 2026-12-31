//! More names than a table of names can have. Only `collect-always` has a limit that is small enough for a
//! test: see `LARGEST_NAME` in `interface/bytecode.c`.

use micropython_sys::PRINT_EXCEPTION;

use crate::common::*;

/// The error of a script, or nothing.
fn error(source: &str) -> String {
    execute(source).err().map_or_else(String::new, |failure| {
        failure.exception.unwrap().print(PRINT_EXCEPTION)
    })
}

#[test]
fn too_many() {
    let mut host = Host {
        bytecode: Some((
            "counter",
            include_bytes!("../../../micropython/tests/api/bytecode/counter.mpy"),
        )),
        ..Host::default()
    };
    host.files.insert("helper.py", b"fill = 1".to_vec());
    with(&mut host, || {
        // The interpreter has the names `counter` and `helper` before the limit, but not `helper.py`.
        let fill = "counter = helper = 0\ndef fill(count):\n    \
                    for i in range(count): hasattr(i, 'x' * (i % 40) + str(i))";
        assert_eq!(error(fill), "");
        assert_eq!(error("fill(4000)\nnew_name = 1"), "");
        assert_eq!(error("fill(5001)"), "");
        // The compiler, the loader of bytecode, and the name of a file.
        for source in ["another_name = 1", "import counter", "import helper"] {
            assert_eq!(error(source), "RuntimeError: too many names", "{source}");
        }
        // The names before the limit stay correct.
        assert_eq!(error("assert new_name == 1 and counter == 0"), "");
    });
}
