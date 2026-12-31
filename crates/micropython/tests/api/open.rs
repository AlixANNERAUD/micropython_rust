//! `open` and the file object of a script.

use std::collections::HashMap;

use micropython::*;

use crate::common::{LIMITS, heap, lock};

/// Files in memory.
#[derive(Default)]
struct Disk {
    files: HashMap<String, Vec<u8>>,
    /// The path, the position and the mode of each open file.
    open: HashMap<u32, (String, usize, OpenMode)>,
    opened: u32,
    calls: Vec<&'static str>,
    modes: Vec<OpenMode>,
    output: String,
    /// This function always gives `NOT_READY`.
    waits: Option<&'static str>,
    /// Each call gives `NOT_READY` one time first.
    late: bool,
    was_late: bool,
    /// `read`, `write` and `seek` give this result.
    count: Option<usize>,
    /// `write` accepts at most this number of bytes.
    block: Option<usize>,
    polls: usize,
    polls_before_stop: Option<usize>,
    /// `poll` gives `Interrupt` at this call.
    interrupt: Option<usize>,
}

impl Disk {
    fn new(files: &[(&str, &str)]) -> Self {
        Self {
            files: files
                .iter()
                .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec()))
                .collect(),
            ..Self::default()
        }
    }

    fn call(&mut self, name: &'static str) -> Result<(), ErrorNumber> {
        self.calls.push(name);
        self.was_late = self.late && !self.was_late;
        if self.was_late || self.waits == Some(name) {
            return Err(ErrorNumber::NOT_READY);
        }
        Ok(())
    }

    fn file(&mut self, file: FileNumber) -> (&mut Vec<u8>, &mut usize, OpenMode) {
        let (path, position, mode) = self.open.get_mut(&file.0).expect("the file is not open");
        (self.files.get_mut(path).unwrap(), position, *mode)
    }
}

impl Host for Disk {
    fn write(&mut self, text: &[u8]) {
        self.output.push_str(std::str::from_utf8(text).unwrap());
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

impl Files for Disk {
    fn status(&mut self, _: &str) -> Result<Status, ErrorNumber> {
        Err(ErrorNumber::NOT_FOUND)
    }
    fn open(&mut self, path: &str, mode: OpenMode) -> Result<FileNumber, ErrorNumber> {
        self.call("open")?;
        self.modes.push(mode);
        match self.files.get_mut(path) {
            Some(_) if mode.create_new() => return Err(ErrorNumber(17)),
            Some(data) if mode.truncate() => data.clear(),
            None if mode.create() => drop(self.files.insert(path.to_owned(), Vec::new())),
            None => return Err(ErrorNumber::NOT_FOUND),
            Some(_) => {}
        }
        let position = if mode.append() {
            self.files[path].len()
        } else {
            0
        };
        self.opened += 1;
        self.open
            .insert(self.opened, (path.to_owned(), position, mode));
        Ok(FileNumber(self.opened))
    }
    fn read(&mut self, file: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
        self.call("read")?;
        if let Some(count) = self.count {
            return Ok(count);
        }
        let (data, position, mode) = self.file(file);
        assert!(mode.read(), "the mode does not permit this");
        let rest = data.get(*position..).unwrap_or_default();
        let count = rest.len().min(buffer.len());
        buffer[..count].copy_from_slice(&rest[..count]);
        *position += count;
        Ok(count)
    }
    fn close(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.call("close")?;
        self.open.remove(&file.0).expect("the file is not open");
        Ok(())
    }
    fn write(&mut self, file: FileNumber, data: &[u8]) -> Result<usize, ErrorNumber> {
        self.call("write")?;
        if let Some(count) = self.count {
            return Ok(count);
        }
        let data = &data[..data.len().min(self.block.unwrap_or(usize::MAX))];
        let (content, position, mode) = self.file(file);
        assert!(mode.write(), "the mode does not permit this");
        if mode.append() {
            *position = content.len();
        }
        let end = *position + data.len();
        content.resize(content.len().max(end), 0);
        content[*position..end].copy_from_slice(data);
        *position = end;
        Ok(data.len())
    }
    fn seek(&mut self, file: FileNumber, target: SeekFrom) -> Result<u64, ErrorNumber> {
        self.call("seek")?;
        if let Some(count) = self.count {
            return Ok(count as u64);
        }
        let (data, position, _) = self.file(file);
        let reached = match target {
            SeekFrom::Start(offset) => i64::try_from(offset).ok(),
            SeekFrom::End(offset) => (data.len() as i64).checked_add(offset),
            SeekFrom::Current(offset) => (*position as i64).checked_add(offset),
        };
        let reached = reached.and_then(|reached| u64::try_from(reached).ok());
        let reached = reached.ok_or(ErrorNumber(22))?;
        *position = reached as usize;
        Ok(reached)
    }
    fn flush(&mut self, file: FileNumber) -> Result<(), ErrorNumber> {
        self.call("flush")?;
        self.file(file);
        Ok(())
    }
}

/// The error of the script, or an empty text.
fn run(host: &mut Disk, script: &str) -> String {
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(host, |python| match python.execute(script) {
        Ok(()) => String::new(),
        Err(error) => error.to_string(),
    })
}

/// The output of a script that raises no exception and closes its files.
#[track_caller]
fn output(host: &mut Disk, script: &str) -> String {
    assert_eq!(run(host, script), "");
    assert!(host.open.is_empty(), "a file stays open");
    std::mem::take(&mut host.output)
}

/// Each script also works in Python 3, with the exception of the result of `write`: a number of bytes.
#[test]
fn read_and_write() {
    for late in [false, true] {
        let host = &mut Disk {
            late,
            ..Disk::default()
        };
        let script = "with open('a.txt', 'w') as f:\n  print(f.write('h\u{e9}llo\\n'), f.write(''))\n  f.write('two\\nend')";
        assert_eq!(output(host, script), "7 0\n");
        assert_eq!(host.files["a.txt"], "h\u{e9}llo\ntwo\nend".as_bytes());
        let script = "with open('a.txt') as f: print([f.read(2), f.read(3), f.read(), f.read()])";
        assert_eq!(
            output(host, script),
            "['h\u{e9}', 'llo', '\\ntwo\\nend', '']\n"
        );
        let script = "with open('a.txt') as f: print([f.readline(), f.readline(2), f.readlines(), f.readline()])";
        assert_eq!(
            output(host, script),
            "['h\u{e9}llo\\n', 'tw', ['o\\n', 'end'], '']\n"
        );
        let script = "with open('a.txt') as f:\n  for line in f: print(line, end='|')";
        assert_eq!(output(host, script), "h\u{e9}llo\n|two\n|end|");
        let script = "with open('a.txt', 'rb') as f: print(f.read(3), f.readline())";
        assert_eq!(output(host, script), "b'h\\xc3\\xa9' b'llo\\n'\n");
    }
}

#[cfg(feature = "extended-language")]
#[test]
fn read_into_a_buffer() {
    let host = &mut Disk::new(&[("a", "12345")]);
    let script = "data = bytearray(3)\nwith open('a', 'rb') as f: print(f.readinto(data), bytes(data), f.readinto(data), bytes(data))";
    assert_eq!(output(host, script), "3 b'123' 2 b'453'\n");
}

#[test]
fn modes() {
    let functions = |mode: OpenMode| {
        [
            (mode.read(), 'r'),
            (mode.write(), 'w'),
            (mode.append(), 'a'),
            (mode.create(), 'c'),
            (mode.create_new(), 'n'),
            (mode.truncate(), 't'),
        ]
        .iter()
        .filter_map(|(set, name)| set.then_some(*name))
        .collect::<String>()
    };
    for (mode, expected) in [
        ("r", "r"),
        ("w", "wct"),
        ("a", "wac"),
        ("x", "wcn"),
        ("r+", "rw"),
        ("w+", "rwct"),
        ("a+", "rwac"),
        ("x+", "rwcn"),
        ("rb", "r"),
        ("bw", "wct"),
        ("+rt", "rw"),
        ("rb+", "rw"),
    ] {
        let mut host = Disk::new(&[("old", "")]);
        let path = if mode.contains('x') { "new" } else { "old" };
        output(&mut host, &format!("open('{path}', '{mode}').close()"));
        assert_eq!(functions(host.modes[0]), expected, "{mode}");
    }
    assert_eq!(OpenMode::READ.read(), !OpenMode::READ.write());
    for mode in ["", "b", "+", "q", "rw", "rr", "rbb", "rbt", "r++", "r\\0"] {
        let mut host = Disk::new(&[("old", "")]);
        let error = run(&mut host, &format!("open('old', '{mode}')"));
        assert_eq!(error, "ValueError: invalid mode", "{mode}");
        assert!(host.calls.is_empty());
    }
}

#[test]
fn errors_of_open() {
    let host = &mut Disk::new(&[("old", "")]);
    for (script, expected) in [
        ("open('new')", "OSError: (2, \"can't open new\")"),
        ("open('old', 'x')", "OSError: (17, \"can't open old\")"),
        ("open('\\ud800')", "OSError: (2, \"can't open \\ud800\")"),
        (
            "open('old', encoding='latin-1')",
            "ValueError: encoding must be utf-8",
        ),
        ("open(5)", "TypeError"),
        ("open()", "TypeError"),
    ] {
        let error = run(host, script);
        assert!(error.starts_with(expected), "{script}: {error}");
    }
    let script = "for name in 'utf-8', 'UTF-8', None: open(file='old', encoding=name).close()";
    assert_eq!(output(host, script), "");
}

#[test]
fn seek_and_tell() {
    let host = &mut Disk::new(&[("a", "0123456789")]);
    let script = "f = open('a')\n\
                  print(f.seek(2), f.read(1), f.tell(), f.seek(-1, 2), f.read(), f.seek(0, 1), f.seek(20), f.read())\n\
                  for arguments in (-1,), (0, 3), (0, -1), (-30, 2):\n  \
                  try: f.seek(*arguments)\n  except OSError as error: print(error)\n\
                  f.flush()\nf.close()";
    assert_eq!(output(host, script), "2 2 3 9 9 10 20 \n22\n22\n22\n22\n");
    let script = "with open('a', 'a+') as f: print(f.tell(), f.read(), f.seek(0), f.write('x'), f.seek(8), f.read())";
    assert_eq!(output(host, script), "10  0 1 8 89x\n");
}

#[test]
fn closed_file() {
    let host = &mut Disk::new(&[("a", "text")]);
    let script = "f = open('a', 'r+')\nf.close()\nf.close()\n\
                  for name, arguments in ('read', ()), ('read', (1,)), ('readline', ()), ('write', ('x',)), ('seek', (0,)), ('tell', ()), ('flush', ()):\n  \
                  try: getattr(f, name)(*arguments)\n  except OSError as error: print(error, end=' ')";
    assert_eq!(output(host, script), "9 9 9 9 9 9 9 ");
    assert_eq!(host.calls, ["open", "close"]);
}

/// The host does not have to check the mode: `Disk` panics.
#[test]
fn mode_that_does_not_permit_the_operation() {
    let mut host = Disk::new(&[("a", "text")]);
    for (mode, call) in [
        ("r", "write('x')"),
        ("rb", "write(b'x')"),
        ("w", "read()"),
        ("a", "read(1)"),
        ("x", "readline()"),
        ("wb", "readlines()"),
    ] {
        let path = if mode == "x" { "new" } else { "a" };
        let script = format!("with open('{path}', '{mode}') as f: f.{call}");
        assert_eq!(run(&mut host, &script), "OSError: 9", "{mode} {call}");
    }
    assert!(host.open.is_empty());
}

#[test]
fn sizes() {
    let host = &mut Disk::new(&[("a", "h\u{e9}llo\nend")]);
    for size in ["", "None", "-1", "-2"] {
        let script = format!("with open('a') as f: print([f.readline({size}), f.read({size})])");
        assert_eq!(
            output(host, &script),
            "['h\u{e9}llo\\n', 'end']\n",
            "{size}"
        );
    }
    let script =
        "with open('a') as f: print([f.readline(True), f.read(True), f.readline(0), f.read(0)])";
    assert_eq!(output(host, script), "['h', '\u{e9}', '', '']\n");
    for function in ["read", "readline"] {
        let error = run(host, &format!("open('a').{function}('x')"));
        assert!(error.starts_with("TypeError"), "{function}: {error}");
    }
}

/// The next call of `run` can have another host, which does not know the file.
#[test]
fn file_of_another_run() {
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    let mut first = Disk::new(&[("a", "text")]);
    interpreter.run(&mut first, |python| {
        python
            .execute("f = open('a')\nassert f.read(1) == 't'")
            .unwrap();
    });
    assert_eq!(first.open.len(), 1);
    let mut second = Disk::new(&[("a", "text")]);
    interpreter.run(&mut second, |python| {
        for script in ["f.read()", "f.close()", "f.tell()", "for line in f: pass"] {
            let error = python.execute(script).unwrap_err();
            assert_eq!(error.to_string(), "OSError: 9", "{script}");
        }
    });
    assert!(second.calls.is_empty());
}

const OPERATIONS: [(&str, &str); 6] = [
    ("open", "open('a')"),
    ("read", "open('a').read()"),
    ("write", "open('a', 'w').write('x')"),
    ("seek", "open('a').tell()"),
    ("flush", "open('a').flush()"),
    ("close", "open('a').close()"),
];

#[test]
fn stop_while_a_file_waits() {
    for (name, script) in OPERATIONS {
        let mut host = Disk {
            waits: Some(name),
            polls_before_stop: Some(20),
            ..Disk::new(&[("a", "text")])
        };
        // The script cannot catch the stop, and the stop closes no file.
        let script = format!("try: {script}\nexcept: print('caught')");
        assert_eq!(run(&mut host, &script), Error::Abort.to_string(), "{name}");
        assert_eq!((host.polls, host.output.as_str()), (21, ""));
        assert_eq!(host.calls.last(), Some(&name));
        assert_eq!(host.open.len(), usize::from(name != "open"));
    }
}

#[test]
fn interrupt_while_a_file_waits() {
    for (name, script) in OPERATIONS {
        let mut host = Disk {
            waits: Some(name),
            interrupt: Some(20),
            polls_before_stop: Some(40),
            ..Disk::new(&[("a", "text")])
        };
        let script = format!("try: {script}\nexcept KeyboardInterrupt: print('caught')");
        let error = run(&mut host, &script);
        assert_eq!(host.calls.last(), Some(&name));
        assert_eq!(host.open.len(), usize::from(name != "open"));
        if name == "close" {
            // This host never closes the file. Only the stop ends the operation.
            assert_eq!(error, Error::Abort.to_string());
        } else {
            assert_eq!(
                (error.as_str(), host.output.as_str()),
                ("", "caught\n"),
                "{name}"
            );
        }
    }
}

/// An interrupt at each `poll` loses no file, and closes each file one time.
#[test]
fn interrupt_loses_no_file() {
    let mut caught = 0;
    for interrupt in 2..30 {
        let mut host = Disk {
            late: true,
            interrupt: Some(interrupt),
            ..Disk::default()
        };
        let script = "
try:
    with open('a', 'w+') as file:
        file.write('text')
        file.flush()
        file.seek(0)
        file.read()
    print('closed')
except KeyboardInterrupt: print('caught')";
        assert_eq!(run(&mut host, script), "");
        assert!(host.open.is_empty(), "{interrupt}: {:?}", host.calls);
        caught += usize::from(host.output == "caught\n");
    }
    // The last call of `poll` that can raise is the one during `close`.
    assert_eq!(caught, 10);
}

/// A result that is not correct raises an exception. It does not lose data in silence.
#[test]
fn results_of_the_host() {
    for (count, script, expected) in [
        (usize::MAX, "f.read()", "OSError: 5"),
        (5, "f.read(4)", "OSError: 5"),
        (2, "f.readline()", "OSError: 5"),
        (5, "f.write('1234')", "OSError: 5"),
        (usize::MAX, "f.write('1234')", "OSError: 5"),
        (0, "f.write('1234')", "OSError: 5"),
        // The position does not fit.
        (usize::MAX, "f.seek(0)", "OSError: 27"),
    ] {
        let mut host = Disk {
            count: Some(count),
            ..Disk::new(&[("a", "")])
        };
        let script = format!("with open('a', 'r+') as f: {script}");
        assert_eq!(run(&mut host, &script), expected, "{count} {script}");
        assert!(host.open.is_empty());
    }
    let mut host = Disk {
        block: Some(3),
        ..Disk::default()
    };
    let script = "with open('a', 'w') as f: print(f.write('1234567'))";
    assert_eq!(output(&mut host, script), "7\n");
    assert_eq!(host.files["a"], b"1234567");
    assert_eq!(host.calls, ["open", "write", "write", "write", "close"]);
}

/// The host gets no file that the script cannot close.
#[test]
fn full_heap() {
    let mut host = Disk::new(&[("a", "text")]);
    // Each error releases one object, so `open` fails at each of its allocations. No object refers to
    // another one: an old address in the stack can then keep only one object.
    let script = "held = [None] * 2000\nf = None\ncount = files = turns = 0\n\
                  try:\n  while True:\n    held[count] = [count]\n    count += 1\nexcept MemoryError: pass\n\
                  while turns < 60:\n  turns += 1\n  try:\n    with open('a') as f: files += 1\n  except MemoryError:\n    count -= 1\n    held[count] = None\n\
                  held = None\nprint(files > 0)";
    assert_eq!(output(&mut host, script), "True\n");
    assert!(host.calls.len() < 2 * 60, "the heap was never full");
}

/// A host with the four required functions.
#[test]
fn files_that_cannot_change() {
    struct Fixed(&'static [u8]);
    impl Host for Fixed {
        fn write(&mut self, _: &[u8]) {}
        fn files(&mut self) -> Option<&mut dyn Files> {
            Some(self)
        }
    }
    impl Files for Fixed {
        fn status(&mut self, _: &str) -> Result<Status, ErrorNumber> {
            Err(ErrorNumber::NOT_FOUND)
        }
        fn open(&mut self, _: &str, _: OpenMode) -> Result<FileNumber, ErrorNumber> {
            Ok(FileNumber(0))
        }
        fn read(&mut self, _: FileNumber, buffer: &mut [u8]) -> Result<usize, ErrorNumber> {
            let (part, rest) = self.0.split_at(self.0.len().min(buffer.len()));
            buffer[..part.len()].copy_from_slice(part);
            self.0 = rest;
            Ok(part.len())
        }
        fn close(&mut self, _: FileNumber) -> Result<(), ErrorNumber> {
            Ok(())
        }
    }
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut Fixed(b"text"), |python| {
        python
            .execute("f = open('a', 'r+')\nassert f.read() == 'text'\nf.flush()")
            .unwrap();
        let error = |script| python.execute(script).unwrap_err().to_string();
        assert_eq!(error("f.write('x')"), "OSError: 30");
        assert_eq!(error("f.tell()"), "OSError: 95");
    });
}

#[cfg(feature = "json")]
#[test]
fn json() {
    let host = &mut Disk::default();
    let script = "import io, json\nwith io.open('a', 'w') as f: json.dump([1, {'b': None}], f)\n\
                  with open('a') as f: print(json.load(f))";
    assert_eq!(output(host, script), "[1, {'b': None}]\n");
}
