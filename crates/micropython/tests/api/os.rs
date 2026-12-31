//! The functions of the module `os` for paths and directories.

use std::collections::{BTreeMap, HashMap};
use std::ops::ControlFlow;

use micropython::*;

use crate::common::{LIMITS, TestHost, heap, lock, with};

/// A tree of files in memory. The path of its root is `.`.
#[derive(Default)]
struct Tree {
    /// The content of each file, and `None` for a directory.
    entries: BTreeMap<String, Option<Vec<u8>>>,
    /// The entries that each open directory did not give yet. An open file has one item: its content.
    open: HashMap<u32, Vec<(Vec<u8>, PathKind)>>,
    opened: u32,
    calls: Vec<&'static str>,
    output: String,
    size: Option<u64>,
    modified: Option<u64>,
    /// This function always gives `NOT_READY`.
    waits: Option<&'static str>,
    /// This function gives the error 13.
    fails: Option<&'static str>,
    /// Each call gives `NOT_READY` one time first.
    late: bool,
    was_late: bool,
    polls: usize,
    polls_before_stop: Option<usize>,
}

impl Tree {
    /// `a.txt`, `m.py`, the directory `d` with `b` and `e`, and the empty directory `d/e`.
    fn new() -> Self {
        let file = |text: &str| Some(text.as_bytes().to_vec());
        Self {
            entries: [
                ("a.txt", file("text")),
                ("d", None),
                ("d/b", file("")),
                ("d/e", None),
                ("m.py", file("")),
            ]
            .map(|(path, content)| (path.to_owned(), content))
            .into(),
            ..Self::default()
        }
    }

    fn call(&mut self, name: &'static str) -> Result<(), ErrorNumber> {
        self.calls.push(name);
        self.was_late = self.late && !self.was_late;
        if self.was_late || self.waits == Some(name) {
            return Err(ErrorNumber::NOT_READY);
        }
        if self.fails == Some(name) {
            return Err(ErrorNumber(13));
        }
        Ok(())
    }

    fn number(&mut self, items: Vec<(Vec<u8>, PathKind)>) -> FileNumber {
        self.opened += 1;
        self.open.insert(self.opened, items);
        FileNumber(self.opened)
    }

    fn kind(&self, path: &str) -> Result<PathKind, ErrorNumber> {
        match self.entries.get(path) {
            _ if path == "." => Ok(PathKind::Directory),
            Some(None) => Ok(PathKind::Directory),
            Some(Some(_)) => Ok(PathKind::File),
            None => Err(ErrorNumber::NOT_FOUND),
        }
    }
}

impl Host for Tree {
    fn write(&mut self, text: &[u8]) {
        self.output.push_str(std::str::from_utf8(text).unwrap());
    }
    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }
    fn poll(&mut self) -> ControlFlow<()> {
        self.polls += 1;
        match self.polls_before_stop {
            Some(count) if self.polls > count => ControlFlow::Break(()),
            _ => ControlFlow::Continue(()),
        }
    }
}

impl Files for Tree {
    fn status(&mut self, path: &str) -> Result<Status, ErrorNumber> {
        // `import os` looks for a file of the host first.
        if !path.starts_with("os") {
            self.call("status")?;
        }
        let kind = self.kind(path)?;
        let content = self.entries.get(path).and_then(Option::as_ref);
        Ok(Status {
            kind,
            size: self
                .size
                .unwrap_or(content.map_or(0, |data| data.len() as u64)),
            modified: self.modified.filter(|_| kind == PathKind::File),
        })
    }
    fn open(&mut self, path: &str, _: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.call("open")?;
        let content = self.entries.get(path).cloned().flatten();
        let content = content.ok_or(ErrorNumber::NOT_FOUND)?;
        Ok(self.number(vec![(content, PathKind::File)]))
    }
    fn read(&mut self, file: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        let content = &mut self.open.get_mut(&file.0).expect("not open")[0].0;
        let count = content.len().min(buffer.len());
        for (to, from) in buffer.iter_mut().zip(content.drain(..count)) {
            *to = from;
        }
        Ok(count)
    }
    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.call("close")?;
        self.open.remove(&file.0).expect("not open");
        Ok(())
    }
    fn create_directory(&mut self, path: &str) -> Result<(), ErrorNumber> {
        self.call("create_directory")?;
        if self.entries.contains_key(path) {
            return Err(ErrorNumber(17));
        }
        self.entries.insert(path.to_owned(), None);
        Ok(())
    }
    fn remove_file(&mut self, path: &str) -> Result<(), ErrorNumber> {
        self.call("remove_file")?;
        self.entries.remove(path).ok_or(ErrorNumber::NOT_FOUND)?;
        Ok(())
    }
    fn remove_directory(&mut self, path: &str) -> Result<(), ErrorNumber> {
        self.call("remove_directory")?;
        self.entries.remove(path).ok_or(ErrorNumber::NOT_FOUND)?;
        Ok(())
    }
    fn rename(&mut self, from: &str, to: &str) -> Result<(), ErrorNumber> {
        self.call("rename")?;
        let content = self.entries.remove(from).ok_or(ErrorNumber::NOT_FOUND)?;
        self.entries.insert(to.to_owned(), content);
        Ok(())
    }
}

/// The error of the script, or an empty text.
fn run(host: &mut Tree, script: &str) -> String {
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(host, |python| {
        match python.execute(&format!("import os\n{script}")) {
            Ok(()) => String::new(),
            Err(error) => error.to_string(),
        }
    })
}

/// The output of a script that raises no exception.
#[track_caller]
fn output(host: &mut Tree, script: &str) -> String {
    assert_eq!(run(host, script), "");
    assert!(host.open.is_empty(), "a directory stays open");
    std::mem::take(&mut host.output)
}

#[test]
fn status() {
    let host = &mut Tree {
        modified: Some(100),
        late: true,
        ..Tree::new()
    };
    assert_eq!(
        output(host, "print(os.stat('a.txt'), os.stat('d'))"),
        "(32768, 0, 0, 0, 0, 0, 4, 100, 100, 100) (16384, 0, 0, 0, 0, 0, 0, 0, 0, 0)\n"
    );
}

/// The size and the time do not fit in a small integer.
#[test]
fn large_numbers() {
    let big = cfg!(feature = "big-integers");
    let script = "s = os.stat('a.txt')\nprint(s[6], s[7], s[9])";
    let host = &mut Tree {
        modified: Some(i64::MAX as u64),
        ..Tree::new()
    };
    let time = if big { i64::MAX } else { 0 };
    assert_eq!(output(host, script), format!("4 {time} {time}\n"));
    // A time that the C interface cannot carry is not known.
    host.modified = Some(u64::MAX);
    assert_eq!(output(host, script), "4 0 0\n");
    host.size = Some(u64::MAX);
    if big {
        assert_eq!(output(host, script), format!("{} 0 0\n", u64::MAX));
    } else {
        assert!(run(host, script).starts_with("OverflowError"));
    }
}

#[test]
fn change() {
    for late in [false, true] {
        let host = &mut Tree {
            late,
            ..Tree::new()
        };
        let script = "print(os.mkdir('new'), os.rename('a.txt', 'new/c'), os.stat('new/c')[6])\n\
                      print(os.remove('new/c'), os.rmdir('new'))";
        assert_eq!(output(host, script), "None None 4\nNone None\n");
        assert!(host.entries.keys().eq(["d", "d/b", "d/e", "m.py"]));
    }
}

#[test]
fn errors() {
    let host = &mut Tree::new();
    for (call, expected) in [
        ("stat('no')", "OSError: 2"),
        ("stat('\\ud800')", "OSError: 2"),
        ("remove('no')", "OSError: 2"),
        ("rmdir('no')", "OSError: 2"),
        ("rename('no', 'x')", "OSError: 2"),
        ("rename('a.txt', '\\ud800')", "OSError: 2"),
        ("mkdir('d')", "OSError: 17"),
        ("stat()", "TypeError"),
        ("rename('a.txt')", "TypeError"),
    ] {
        let error = run(host, &format!("os.{call}"));
        assert!(error.starts_with(expected), "{call}: {error}");
        assert!(host.open.is_empty());
    }
}

/// `TestHost` has the four required functions.
#[test]
fn default_functions() {
    with(&mut TestHost::default(), |python| {
        python.execute("import os").unwrap();
        for (call, expected) in [
            ("mkdir('a')", "OSError: 30"),
            ("remove('a')", "OSError: 30"),
            ("rmdir('a')", "OSError: 30"),
            ("rename('a', 'b')", "OSError: 30"),
        ] {
            let error = python.execute(&format!("os.{call}")).unwrap_err();
            assert_eq!(error.to_string(), expected, "{call}");
        }
    });
}

#[test]
fn stop_while_a_path_waits() {
    for (name, call) in [
        ("status", "stat('a.txt')"),
        ("create_directory", "mkdir('a')"),
        ("remove_file", "remove('a')"),
        ("remove_directory", "rmdir('a')"),
        ("rename", "rename('a', 'b')"),
    ] {
        let mut host = Tree {
            waits: Some(name),
            polls_before_stop: Some(20),
            ..Tree::new()
        };
        // The script cannot catch the stop.
        let script = format!("try: os.{call}\nexcept: print('caught')");
        assert_eq!(run(&mut host, &script), Error::Abort.to_string(), "{name}");
        assert_eq!((host.polls, host.output.as_str()), (21, ""), "{name}");
        assert_eq!(host.calls.last(), Some(&name));
    }
}
