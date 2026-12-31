//! The functions of the module `os` for paths and directories.

use std::collections::{BTreeMap, HashMap};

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
    /// `next_entry` always gives this name and this length.
    entry: Option<(&'static [u8], usize)>,
    /// This function always gives `NOT_READY`.
    waits: Option<&'static str>,
    /// This function gives the error 13.
    fails: Option<&'static str>,
    /// Each call gives `NOT_READY` one time first.
    late: bool,
    was_late: bool,
    polls: usize,
    polls_before_stop: Option<usize>,
    /// This call of `poll` asks for an interrupt.
    interrupt: Option<usize>,
    /// The number of open files and directories at the last output.
    open_at_output: usize,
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

    fn count(&self, name: &str) -> usize {
        self.calls.iter().filter(|call| **call == name).count()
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
        self.open_at_output = self.open.len();
    }
    fn files(&mut self) -> Option<&mut dyn Files> {
        Some(self)
    }
    fn poll(&mut self) -> Control {
        self.polls += 1;
        match self.polls_before_stop {
            Some(count) if self.polls > count => Control::Stop,
            _ if self.interrupt == Some(self.polls) => Control::Interrupt,
            _ => Control::Continue,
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
    fn open_directory(&mut self, path: &str) -> Result<FileNumber, ErrorNumber> {
        self.call("open_directory")?;
        if self.kind(path)? == PathKind::File {
            return Err(ErrorNumber(20));
        }
        let prefix = if path == "." {
            String::new()
        } else {
            format!("{path}/")
        };
        // `pop` gives the entries in the order of the names.
        let items = self.entries.iter().rev().filter_map(|(path, content)| {
            let name = path.strip_prefix(&prefix)?;
            let kind = content
                .as_ref()
                .map_or(PathKind::Directory, |_| PathKind::File);
            (!name.contains('/')).then(|| (name.as_bytes().to_vec(), kind))
        });
        let items = items.collect();
        Ok(self.number(items))
    }
    fn next_entry(
        &mut self,
        directory: FileNumber,
        name: &mut [u8],
    ) -> Result<Option<(usize, PathKind)>, ErrorNumber> {
        self.call("next_entry")?;
        assert_eq!(name.len(), 256);
        if let Some((entry, length)) = self.entry {
            name[..entry.len()].copy_from_slice(entry);
            return Ok(Some((length, PathKind::File)));
        }
        let entry = self.open.get_mut(&directory.0).expect("not open").pop();
        Ok(entry.map(|(entry, kind)| {
            name[..entry.len()].copy_from_slice(&entry);
            (entry.len(), kind)
        }))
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
fn list() {
    for late in [false, true] {
        let host = &mut Tree {
            late,
            ..Tree::new()
        };
        let script = "print(os.listdir(), os.listdir('d'), os.listdir(b'd/e'))\n\
                      print(list(os.ilistdir('d')), next(os.ilistdir())[0])";
        assert_eq!(
            output(host, script),
            "['a.txt', 'd', 'm.py'] ['b', 'e'] []\n[('b', 32768, 0), ('e', 16384, 0)] a.txt\n"
        );
    }
    // The listing does not use the file that the script opened.
    let host = &mut Tree::new();
    let script = "with open('a.txt') as f: print(os.listdir('d'), f.read())";
    assert_eq!(output(host, script), "['b', 'e'] text\n");
    host.entries
        .insert(format!("d/e/{}", "n".repeat(256)), None);
    assert_eq!(output(host, "print(len(os.listdir('d/e')[0]))"), "256\n");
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
        ("listdir('no')", "OSError: 2"),
        ("ilistdir('a.txt')", "OSError: 20"),
        ("stat('no')", "OSError: 2"),
        ("stat('\\ud800')", "OSError: 2"),
        ("remove('no')", "OSError: 2"),
        ("rmdir('no')", "OSError: 2"),
        ("rename('no', 'x')", "OSError: 2"),
        ("rename('a.txt', '\\ud800')", "OSError: 2"),
        ("mkdir('d')", "OSError: 17"),
        ("listdir(1)", "TypeError"),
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
            ("listdir()", "OSError: 95"),
            ("ilistdir()", "OSError: 95"),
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

/// A directory that opens, on a host without `next_entry`.
#[test]
fn default_next_entry() {
    #[derive(Default)]
    struct Closed(usize);
    impl Host for Closed {
        fn write(&mut self, _: &[u8]) {}
        fn files(&mut self) -> Option<&mut dyn Files> {
            Some(self)
        }
    }
    impl Files for Closed {
        fn status(&mut self, _: &str) -> Result<Status, ErrorNumber> {
            Err(ErrorNumber::NOT_FOUND)
        }
        fn open(&mut self, _: &str, _: OpenMode) -> Result<FileNumber, ErrorNumber> {
            Err(ErrorNumber::NOT_FOUND)
        }
        fn read(&mut self, _: FileNumber, _: &mut [u8]) -> Result<usize, ErrorNumber> {
            Ok(0)
        }
        fn close(&mut self, _: FileNumber) -> Result<(), ErrorNumber> {
            self.0 += 1;
            Ok(())
        }
        fn open_directory(&mut self, _: &str) -> Result<FileNumber, ErrorNumber> {
            Ok(FileNumber(1))
        }
    }
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut host = Closed::default();
    let error = interpreter.run(&mut host, |python| {
        let result = python.execute("import os\nos.listdir()");
        result.unwrap_err().to_string()
    });
    assert_eq!((error.as_str(), host.0), ("OSError: 95", 1));
}

#[test]
fn directory_is_closed_after_an_error() {
    let entry = |name, length| Tree {
        entry: Some((name, length)),
        ..Tree::new()
    };
    let fails = |name| Tree {
        fails: Some(name),
        ..Tree::new()
    };
    for (mut host, expected, closes) in [
        (entry(b"\xff", 1), "UnicodeError(", 1),
        (entry(b"", 0), "OSError(5,", 1),
        (entry(b"", 257), "OSError(5,", 1),
        (entry(b"", usize::MAX), "OSError(5,", 1),
        // The directory has no end.
        (entry(b"x", 1), "MemoryError(", 1),
        (fails("open_directory"), "OSError(13,", 0),
        (fails("next_entry"), "OSError(13,", 1),
        (fails("close"), "OSError(13,", 1),
    ] {
        // The directory is closed before the script gets the exception.
        let script =
            "try: os.listdir()\nexcept Exception as error:\n  os.stat('d')\n  print(repr(error))";
        assert_eq!(run(&mut host, script), "", "{expected}");
        assert!(host.output.starts_with(expected), "{}", host.output);
        assert_eq!(host.count("close"), closes, "{expected}");
        assert_eq!(host.calls[host.calls.len() - 2] == "close", closes == 1);
        assert_eq!(host.open.len(), usize::from(host.fails == Some("close")));
    }
}

/// The clean-up after an error also waits for `close`, and a stop ends this wait.
#[test]
fn close_that_waits_after_an_error() {
    let mut host = Tree {
        fails: Some("next_entry"),
        late: true,
        ..Tree::new()
    };
    let script = "for i in range(10):\n  try: os.listdir()\n  except OSError as error: print(error, end=' ')";
    assert_eq!(run(&mut host, script), "");
    assert_eq!(host.output, "13 ".repeat(10));
    assert!(host.open.is_empty(), "{} stay open", host.open.len());

    let mut host = Tree {
        fails: Some("next_entry"),
        waits: Some("close"),
        polls_before_stop: Some(20),
        ..Tree::new()
    };
    let script = "try: os.listdir()\nexcept: print('caught')";
    assert_eq!(run(&mut host, script), Error::Abort.to_string());
    assert_eq!((host.polls, host.output.as_str()), (21, ""));
}

/// A directory with no end does not prevent a stop.
#[test]
fn stop_in_a_long_directory() {
    let mut host = Tree {
        entry: Some((b"x", 1)),
        polls_before_stop: Some(30),
        ..Tree::new()
    };
    assert_eq!(run(&mut host, "os.listdir()"), Error::Abort.to_string());
    assert_eq!((host.polls, host.count("close")), (31, 1));
    assert!(host.open.is_empty());
}

#[test]
fn stop_while_a_path_waits() {
    for (name, call) in [
        ("status", "stat('a.txt')"),
        ("open_directory", "listdir()"),
        ("next_entry", "listdir()"),
        ("close", "listdir()"),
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
        assert_eq!(
            host.calls.last() == Some(&"close"),
            matches!(name, "next_entry" | "close")
        );
        assert_eq!(host.open.len(), usize::from(name == "close"), "{name}");
        // The loop of the function, and one call of the outermost entry.
        let closes = match name {
            "close" => 17,
            "next_entry" => 1,
            _ => 0,
        };
        assert_eq!(host.count("close"), closes, "{name}");
    }
}

#[test]
fn interrupt_while_a_path_waits() {
    for (name, call) in [
        ("status", "stat('a.txt')"),
        ("open_directory", "listdir()"),
        ("next_entry", "listdir()"),
        ("create_directory", "mkdir('a')"),
        ("remove_file", "remove('a')"),
        ("remove_directory", "rmdir('a')"),
        ("rename", "rename('a', 'b')"),
    ] {
        let mut host = Tree {
            waits: Some(name),
            interrupt: Some(10),
            polls_before_stop: Some(40),
            ..Tree::new()
        };
        let script = format!("try: os.{call}\nexcept KeyboardInterrupt: print('caught')");
        assert_eq!(run(&mut host, &script), "", "{name}");
        assert_eq!(host.output, "caught\n", "{name}");
        assert_eq!(
            host.count("close"),
            usize::from(name == "next_entry"),
            "{name}"
        );
        assert!(host.open.is_empty(), "{name}");
    }
}

/// A directory with no end, and a host that is always ready.
#[test]
fn interrupt_in_a_long_directory() {
    let mut host = Tree {
        entry: Some((b"x", 1)),
        interrupt: Some(10),
        polls_before_stop: Some(40),
        ..Tree::new()
    };
    let script = "try: os.listdir()\nexcept KeyboardInterrupt: print('caught')";
    assert_eq!(run(&mut host, script), "");
    assert_eq!((host.output.as_str(), host.count("close")), ("caught\n", 1));
    assert!(host.open.is_empty());
}

/// The interpreter closes the directory before the script continues, also if `close` waits when the
/// interrupt comes.
#[test]
fn interrupt_at_each_poll() {
    for (fails, expected) in [(None, 10), (Some("next_entry"), 3)] {
        let host = |interrupt| Tree {
            late: true,
            fails,
            interrupt,
            ..Tree::new()
        };
        let script = "try: os.listdir()\nexcept OSError: print('error')\n\
                      except KeyboardInterrupt: print('caught')";
        let mut first = host(None);
        assert_eq!(run(&mut first, script), "");
        let mut caught = 0;
        for poll in 1..=first.polls {
            let mut host = host(Some(poll));
            run(&mut host, script);
            caught += usize::from(host.output == "caught\n");
            assert_eq!((host.open.len(), host.open_at_output), (0, 0), "{poll}");
        }
        assert_eq!(caught, expected, "{fails:?}");
    }
}

/// The host gets no directory that the interpreter does not close, and no file of an `import`.
#[test]
fn full_heap() {
    let mut host = Tree::new();
    // Each error releases one object, so the function fails at each of its allocations. No object
    // refers to another one: an old address in the stack can then keep only one object.
    // A failed `import` must not lose its file when `listdir` opens a directory.
    let import = if cfg!(feature = "import") {
        "import m"
    } else {
        "pass"
    };
    let script = format!(
        "held = [None] * 2000\ncount = lists = turns = 0\n\
         try:\n  while True:\n    held[count] = [count]\n    count += 1\nexcept MemoryError: pass\n\
         while turns < 60:\n  turns += 1\n  try: {import}\n  except MemoryError:\n    count -= 1\n    held[count] = None\n  \
         try:\n    os.listdir('d')\n    lists += 1\n  except MemoryError:\n    count -= 1\n    held[count] = None\n\
         held = None\nprint(lists > 0)"
    );
    assert_eq!(output(&mut host, &script), "True\n");
    assert!(
        host.count("open_directory") < 60 * 2 && host.count("close") > 0,
        "the heap was never full"
    );
    assert!(host.count("open_directory") > 0);
}
