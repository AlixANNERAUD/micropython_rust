//! The text of objects, and formatters that try to use the interpreter.

use std::fmt::{self, Write};

use micropython::*;

use crate::common::*;

#[test]
fn text() {
    with(&mut TestHost::default(), |python| {
        let object = python.evaluate("['a', 1, None, 'é€𝄞']").unwrap();
        assert_eq!(object.to_string(), "['a', 1, None, 'é€𝄞']");
        let object = python.evaluate("'é€𝄞'").unwrap();
        assert_eq!(format!("{object} {object:?}"), "é€𝄞 'é€𝄞'");
        // Text that is not UTF-8.
        for (source, text) in [
            (r"'\ud800'", "\u{fffd}\u{fffd}\u{fffd}"),
            (
                r"'a\ud800b\udfff'",
                "a\u{fffd}\u{fffd}\u{fffd}b\u{fffd}\u{fffd}\u{fffd}",
            ),
        ] {
            assert_eq!(python.evaluate(source).unwrap().to_string(), text);
        }
    });
}

#[test]
fn exception_in_str() {
    with(&mut TestHost::default(), |python| {
        python
            .execute("class C:\n  def __str__(self): raise ValueError\n  __repr__ = __str__")
            .unwrap();
        let object = python.evaluate("C()").unwrap();
        assert_eq!(object.to_string(), "<unprintable object>");
        let list = python.evaluate("[1, C()]").unwrap();
        assert_eq!(list.to_string(), "[1, <unprintable object>");
    });
}

/// A formatter that uses the interpreter while it receives the text.
struct Hostile<'object, 'python> {
    python: Python<'python>,
    object: &'object Object<'python>,
    unused: Option<Object<'python>>,
    text: String,
    refused: usize,
}

impl Write for Hostile<'_, '_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        // This is permitted, and it must not permit the operations after it.
        self.python.write_str(".")?;
        // Each of these could free the text.
        for result in [
            self.object.set_item(0, 0),
            self.python.execute("keep = None\n[0] * 1000"),
            self.object.attribute("clear").map(drop),
            self.python.set_global("keep", 1),
        ] {
            assert!(matches!(result, Err(Error::Stack)), "{result:?}");
            self.refused += 1;
        }
        // Another object can go away, because no collection runs.
        self.unused = None;
        assert_eq!(self.object.to_string(), "<unprintable object>");
        self.text.push_str(text);
        Ok(())
    }
}

#[test]
fn formatter_cannot_use_the_interpreter() {
    with(&mut TestHost::default(), |python| {
        let object = python.evaluate("['a' * 50, 'b' * 50]").unwrap();
        let mut formatter = Hostile {
            python,
            object: &object,
            unused: Some(python.object("unused").unwrap()),
            text: String::new(),
            refused: 0,
        };
        write!(formatter, "{object}").unwrap();
        assert_eq!(
            formatter.text,
            format!("['{}', '{}']", "a".repeat(50), "b".repeat(50))
        );
        assert!(formatter.refused > 0);

        formatter.text.clear();
        let error = python.execute("missing").unwrap_err();
        error.write_traceback(&mut formatter).unwrap();
        assert!(
            formatter
                .text
                .ends_with("NameError: name 'missing' isn't defined\n")
        );
        // After the call, the interpreter is usable.
        python.execute("1 + 1").unwrap();
    });
}

struct Full(usize);

impl Write for Full {
    fn write_str(&mut self, _: &str) -> fmt::Result {
        self.0 = self.0.checked_sub(1).ok_or(fmt::Error)?;
        Ok(())
    }
}

/// The error of the formatter stops the output, and nothing writes to it again.
#[test]
fn formatter_that_fails() {
    with(&mut TestHost::default(), |python| {
        let object = python.evaluate("[1, 2, 3]").unwrap();
        for count in 0..5 {
            write!(Full(count), "{object}").unwrap_err();
        }
        write!(Full(100), "{object}").unwrap();
        assert!(
            Error::Memory(MemoryPlace::default())
                .write_traceback(&mut Full(0))
                .is_err()
        );
        python.execute("1 + 1").unwrap();
    });
}
