# How to offer a Python prompt

A prompt reads the lines of a user, runs each statement and shows each value, as `python` does in a terminal. It can be
on a serial port, in a terminal window or on a web page. Your program owns the terminal: the keys, the history, the echo
and the text of the prompt. The crate gives the two parts that need the interpreter.

Turn on the feature `interactive`:

```sh
cargo add micropython --features interactive
```

## Write the loop

1. Read one line, without its end. Remove `\n` and `\r`.
2. Add the line to the text of the statement.
3. Call `Python::needs_more_lines` with the text.
4. If the result is `true`, add `\n` to the text, show `...` and go to step 1.
5. If the result is `false`, call `Python::execute_interactive` with the text. Write the error, if there is one.
6. Clear the text, show `>>>` and go to step 1.

In this program, an array stands for the lines of the user. Give `prompt` the lines of your terminal instead. The
program writes to the output of the script, so `Host::write` gets the prompt, the values and the errors in order.

```rust
use core::fmt::Write;
use core::mem::MaybeUninit;

use micropython::{Host, Interpreter, Limits, Python};

struct Terminal(String);

impl Host for Terminal {
    fn write(&mut self, text: &[u8]) {
        self.0.push_str(&String::from_utf8_lossy(text));
    }
}

fn prompt(mut python: Python<'_>, lines: impl IntoIterator<Item = &'static str>) {
    let mut statement = String::new();
    let _ = python.write_str(">>> ");
    for line in lines {
        statement.push_str(line);
        let result = match python.needs_more_lines(&statement) {
            Ok(true) => {
                statement.push('\n');
                let _ = python.write_str("... ");
                continue;
            }
            Ok(false) => python.execute_interactive(&statement),
            Err(error) => Err(error),
        };
        statement.clear();
        if let Err(error) = result {
            // The user asks for the end with `raise SystemExit`.
            if error.exit_code().is_some() {
                return;
            }
            let _ = error.write_traceback(&mut python);
        }
        let _ = python.write_str(">>> ");
    }
}

fn main() -> Result<(), micropython::SetupError> {
    let mut heap = [MaybeUninit::uninit(); 16 * 1024];
    let mut interpreter = Interpreter::new(&mut heap, Limits::default())?;
    let mut terminal = Terminal(String::new());
    let lines = [
        "x = 20",
        "x + 1",
        "for i in range(2):",
        "    i",
        "",
        "x // 0",
        "raise SystemExit",
        "print('this line does not run')",
    ];
    interpreter.run(&mut terminal, |python| prompt(python, lines));
    assert_eq!(
        terminal.0,
        ">>> >>> 21
>>> ... ... 0
1
>>> Traceback (most recent call last):
  File \"<string>\", line 1, in <module>
ZeroDivisionError: divide by zero
>>> "
    );
    Ok(())
}
```

The names that a statement makes stay for the next one, also after the end of `run`.

## Know when a statement ends

- A block, such as `if`, `for` or `def`, ends with an empty line. A line with only spaces does not end it: give an
  empty string for such a line.
- An open bracket or a text with three quotes ends when the user closes it.
- The check does not parse the text, and it does not know comments. A comment with `(` or `"""` can thus make the
  prompt ask for more lines. Give the user a key that clears the text, such as Control+C.

## Let the user stop a statement

A statement such as `while True: pass` does not end. See [how to stop or interrupt a script](stop-a-script.md).
