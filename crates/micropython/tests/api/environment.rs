//! `os.getenv`.

use micropython::*;

use crate::common::*;

/// A host with the variables `NAME`, `EMPTY` and `CALLS`. The value of `CALLS` is the number of
/// calls, in a buffer that each call writes again.
#[derive(Default)]
struct Variables {
    /// The names that the interpreter asked for.
    names: Vec<String>,
    value: String,
    output: Vec<u8>,
}

impl Host for Variables {
    fn write(&mut self, text: &[u8]) {
        self.output.extend_from_slice(text);
    }
    fn environment_variable(&mut self, name: &str) -> Option<&str> {
        self.names.push(name.to_owned());
        match name {
            "NAME" => Some("h\u{e9}ll\u{f6}"),
            "EMPTY" => Some(""),
            "CALLS" => {
                self.value = self.names.len().to_string();
                Some(&self.value)
            }
            _ => None,
        }
    }
}

/// Run a script with a new interpreter. The error is the line of the type and the message.
fn execute(host: &mut dyn Host, script: &str) -> Result<(), String> {
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(host, |python| {
        python.execute(script).map_err(|error| error.to_string())
    })
}

#[test]
fn getenv() {
    let mut host = Variables::default();
    execute(
        &mut host,
        "import os\nfrom os import getenv\n\
         print(os.getenv('NAME'), getenv('X'), getenv('X', 'd'), getenv('X', 2))\n\
         print(repr(getenv('EMPTY', 'd')), getenv('NAME', 'd'), getenv(''))\n\
         first = getenv('CALLS')\nsecond = getenv('CALLS')\nprint(first, second)",
    )
    .unwrap();
    assert_eq!(
        std::str::from_utf8(&host.output).unwrap(),
        "h\u{e9}ll\u{f6} None d 2\n'' h\u{e9}ll\u{f6} None\n8 9\n"
    );
    assert_eq!(host.names[0..3], ["NAME", "X", "X"]);
}

#[test]
fn name_that_is_not_utf_8() {
    let mut host = Variables::default();
    execute(
        &mut host,
        "import os\nassert os.getenv('\\ud800') is None\nassert os.getenv('\\ud800', 'd') == 'd'",
    )
    .unwrap();
    assert!(host.names.is_empty());
}

#[test]
fn name_of_another_type() {
    for script in ["os.getenv(1)", "os.getenv(None)", "os.getenv()"] {
        let mut host = Variables::default();
        let error = execute(&mut host, &format!("import os\n{script}")).unwrap_err();
        assert!(error.starts_with("TypeError"), "{script}: {error}");
        assert!(host.names.is_empty());
    }
}

#[test]
fn host_without_variables() {
    struct Silent;
    impl Host for Silent {
        fn write(&mut self, _: &[u8]) {}
    }
    execute(
        &mut Silent,
        "import os\nassert os.getenv('HOME') is None\nassert os.getenv('HOME', '/') == '/'",
    )
    .unwrap();
}

/// The module `os` has only the functions of the features that are on.
#[test]
fn functions_of_os() {
    let script = format!(
        "import os\nassert hasattr(os, 'getenv')\nassert hasattr(os, 'urandom') == {}",
        if cfg!(feature = "random") {
            "True"
        } else {
            "False"
        }
    );
    execute(&mut Variables::default(), &script).unwrap();
}
