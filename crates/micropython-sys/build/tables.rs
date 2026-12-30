//! Generates the headers that `py/makeqstrdefs.py`, `py/makeqstrdata.py`,
//! `py/makemoduledefs.py`, `py/make_root_pointers.py` and `py/makeversionhdr.py` of MicroPython
//! generate. The input is the output of the C preprocessor with `NO_QSTR` defined.

mod names;

use std::collections::{BTreeSet, HashSet};
use std::fmt::Write;

/// The date in `mpversion.h`. It is fixed, so that two builds give the same result.
const BUILD_DATE: &str = "1970-01-01";

/// The registrations that the source files make.
#[derive(Default)]
pub struct Collected {
    /// Each `name` of `MP_QSTR_name`.
    names: BTreeSet<String>,
    /// The macro, the name of the module and the module object.
    modules: BTreeSet<(&'static str, String, String)>,
    /// The module object and the function that finds its other attributes.
    delegations: BTreeSet<(String, String)>,
    /// The declarations of the root pointers.
    root_pointers: BTreeSet<String>,
}

/// The arguments of each `macro_name(arguments);` in `line`.
fn invocations<'a>(line: &'a str, macro_name: &'a str) -> impl Iterator<Item = &'a str> {
    line.match_indices(macro_name)
        .filter_map(move |(start, _)| {
            let arguments = line[start + macro_name.len()..].strip_prefix('(')?;
            Some(&arguments[..arguments.find(");")?])
        })
}

fn pair(arguments: &str) -> Option<(String, String)> {
    let (first, second) = arguments.split_once(',')?;
    Some((first.to_owned(), second.trim_start().to_owned()))
}

fn is_line_marker(line: &str) -> bool {
    line.strip_prefix('#')
        .map(|rest| rest.strip_prefix("line").unwrap_or(rest).trim_start())
        .is_some_and(|rest| rest.starts_with(|character: char| character.is_ascii_digit()))
}

impl Collected {
    /// Adds the registrations of one preprocessed file.
    pub fn scan(&mut self, preprocessed: &str) {
        for line in preprocessed.lines().filter(|line| !is_line_marker(line)) {
            for (start, prefix) in line.match_indices("MP_QSTR_") {
                let rest = &line[start + prefix.len()..];
                let end = rest
                    .find(|character: char| !character.is_ascii_alphanumeric() && character != '_')
                    .unwrap_or(rest.len());
                if end > 0 && !self.names.contains(&rest[..end]) {
                    self.names.insert(rest[..end].to_owned());
                }
            }
            let registrations = line.matches("MP_REGISTER_").count();
            if registrations == 0 {
                continue;
            }
            let mut read = 0;
            for macro_name in ["MP_REGISTER_MODULE", "MP_REGISTER_EXTENSIBLE_MODULE"] {
                for (name, object) in invocations(line, macro_name).filter_map(pair) {
                    if let Some(name) = name.strip_prefix("MP_QSTR_") {
                        self.modules.insert((macro_name, name.to_owned(), object));
                        read += 1;
                    }
                }
            }
            for delegation in invocations(line, "MP_REGISTER_MODULE_DELEGATION").filter_map(pair) {
                self.delegations.insert(delegation);
                read += 1;
            }
            for root_pointer in invocations(line, "MP_REGISTER_ROOT_POINTER") {
                self.root_pointers.insert(root_pointer.to_owned());
                read += 1;
            }
            // A registration that is lost gives an interpreter that fails later.
            assert!(
                read == registrations,
                "a registration that the generator cannot read: {line}"
            );
        }
    }
}

/// Appends the lines that [`Collected::scan`] reads, and the line markers that
/// `py/makeqstrdefs.py` needs to split them.
pub fn keep_relevant_lines(preprocessed: &str, output: &mut String) {
    let mut marker = None;
    for line in preprocessed.lines() {
        if is_line_marker(line) {
            marker = Some(line);
        } else if line.contains("MP_QSTR") || line.contains("MP_REGI") {
            for line in marker.take().into_iter().chain([line]) {
                output.push_str(line);
                output.push('\n');
            }
        }
    }
}

/// Puts each `Q(...)` line of `py/qstrdefs.h` in quotes, so that the preprocessor does not change
/// the text in the parentheses.
pub fn quote_qstr_definitions(source: &str) -> String {
    let mut output = String::new();
    for line in source.lines() {
        match line.rfind(')') {
            Some(end) if line.starts_with("Q(") => {
                writeln!(output, "\"{}\"{}", &line[..=end], &line[end + 1..])
            }
            _ => writeln!(output, "{line}"),
        }
        .expect("write to a string");
    }
    output
}

/// Removes the quotes of [`quote_qstr_definitions`].
pub fn unquote_qstr_definitions(preprocessed: &str) -> String {
    let mut output = String::new();
    for line in preprocessed.lines() {
        let unquoted = line
            .strip_prefix('"')
            .filter(|rest| rest.starts_with("Q("))
            .and_then(|rest| {
                rest.rfind(")\"")
                    .map(|end| (&rest[..=end], &rest[end + 2..]))
            });
        match unquoted {
            Some((definition, rest)) => writeln!(output, "{definition}{rest}"),
            None => writeln!(output, "{line}"),
        }
        .expect("write to a string");
    }
    output
}

/// The C identifier of a string, without the `MP_QSTR_` prefix.
fn identifier(value: &str) -> String {
    let mut output = String::new();
    for character in value.chars() {
        if character.is_ascii_alphanumeric() || character == '_' {
            output.push(character);
            continue;
        }
        let name = match character {
            '&' => "amp",
            '>' => "gt",
            '<' => "lt",
            '"' => "quot",
            '-' => "hyphen",
            ' ' => "space",
            '\'' => "squot",
            ',' => "comma",
            '.' => "dot",
            ':' => "colon",
            ';' => "semicolon",
            '/' => "slash",
            '%' => "percent",
            '#' => "hash",
            '(' => "paren_open",
            ')' => "paren_close",
            '[' => "bracket_open",
            ']' => "bracket_close",
            '{' => "brace_open",
            '}' => "brace_close",
            '*' => "star",
            '!' => "bang",
            '\\' => "backslash",
            '+' => "plus",
            '$' => "dollar",
            '=' => "equals",
            '?' => "question",
            '@' => "at_sign",
            '^' => "caret",
            '|' => "pipe",
            '~' => "tilde",
            _ => {
                // The script has names for many other characters. No source file uses one.
                assert!(
                    character.is_ascii(),
                    "character that is not ASCII in {value:?}"
                );
                write!(output, "_0x{:02x}_", u32::from(character)).expect("write to a string");
                continue;
            }
        };
        write!(output, "_{name}_").expect("write to a string");
    }
    output
}

/// The hash of `qstr.c`. Zero means "not computed", so a hash of zero becomes one.
fn hash(value: &str, bytes: u32) -> u32 {
    let hash = value.bytes().fold(5381u32, |hash, byte| {
        hash.wrapping_mul(33) ^ u32::from(byte)
    });
    // Without a stored hash, `qstr.c` uses 16 bits.
    let mask = (1u64 << (8 * if bytes == 0 { 2 } else { bytes })) - 1;
    (hash & mask as u32).max(1)
}

/// The value of `QCFG(key, value)`.
fn setting(definitions: &str, key: &str) -> u32 {
    definitions
        .lines()
        .find_map(|line| {
            let arguments = line.trim().strip_prefix("QCFG(")?.strip_suffix(')')?;
            let value = arguments.strip_prefix(key)?.strip_prefix(", ")?;
            value
                .trim_start_matches('(')
                .trim_end_matches(')')
                .parse()
                .ok()
        })
        .unwrap_or_else(|| panic!("no QCFG({key}) in the preprocessed qstrdefs.h"))
}

fn write_definition(output: &mut String, pool: u8, value: &str, lengths: (u32, u32)) {
    let (length_bytes, hash_bytes) = lengths;
    assert!(
        (value.len() as u64) < 1 << (8 * length_bytes),
        "string is too long: {value:?}"
    );
    let printable = value
        .bytes()
        .all(|byte| (32..=126).contains(&byte) && byte != b'\\' && byte != b'"');
    let text = if printable {
        value.to_owned()
    } else {
        value.bytes().map(|byte| format!("\\x{byte:02x}")).collect()
    };
    writeln!(
        output,
        "QDEF{pool}(MP_QSTR_{}, {}, {}, \"{text}\")",
        identifier(value),
        hash(value, hash_bytes),
        value.len()
    )
    .expect("write to a string");
}

/// `qstrdefs.generated.h`. `definitions` is the preprocessed `py/qstrdefs.h`.
pub fn qstr_header(definitions: &str, collected: &Collected) -> String {
    let lengths = (
        setting(definitions, "BYTES_IN_LEN"),
        setting(definitions, "BYTES_IN_HASH"),
    );
    let mut known: HashSet<String> = names::STATIC_NAMES.into_iter().map(identifier).collect();

    let defined = definitions.lines().filter_map(|line| {
        match line.trim().strip_prefix("Q(")?.strip_suffix(')')? {
            "\\n" => Some("\n"),
            "\\r\\n" => Some("\r\n"),
            value => Some(value),
        }
    });
    let used = collected.names.iter().map(String::as_str);
    let mut values: Vec<&str> = defined
        .chain(used)
        .filter(|value| known.insert(identifier(value)))
        .collect();
    values.sort();

    let mut output = String::from("// This file was generated by build/tables.rs\n\n");
    output.push_str("QDEF0(MP_QSTRnull, 0, 0, \"\")\n");
    for value in names::STATIC_NAMES {
        write_definition(&mut output, 0, value, lengths);
    }
    for value in values {
        let pool = u8::from(!names::UNSORTED_NAMES.contains(&value));
        write_definition(&mut output, pool, value, lengths);
    }
    output
}

/// `moduledefs.h`.
pub fn module_header(collected: &Collected) -> String {
    let mut output = String::from("// This file was generated by build/tables.rs\n\n");
    let mut fixed = BTreeSet::new();
    let mut extensible = BTreeSet::new();
    for (macro_name, name, object) in &collected.modules {
        let definition = format!("MODULE_DEF_{}", name.to_ascii_uppercase());
        writeln!(
            output,
            "extern const struct _mp_obj_module_t {object};\n\
             #undef {definition}\n\
             #define {definition} {{ MP_ROM_QSTR(MP_QSTR_{name}), MP_ROM_PTR(&{object}) }},\n"
        )
        .expect("write to a string");
        if *macro_name == "MP_REGISTER_MODULE" {
            fixed.insert(definition);
        } else {
            extensible.insert(definition);
        }
    }
    let list = |output: &mut String, name: &str, definitions: &BTreeSet<String>| {
        writeln!(output, "\n#define {name} \\").expect("write to a string");
        for definition in definitions {
            writeln!(output, "    {definition} \\").expect("write to a string");
        }
        writeln!(output, "// {name}").expect("write to a string");
    };
    list(&mut output, "MICROPY_REGISTERED_MODULES", &fixed);
    writeln!(
        output,
        "\n#define MICROPY_HAVE_REGISTERED_EXTENSIBLE_MODULES  {}",
        extensible.len()
    )
    .expect("write to a string");
    if !extensible.is_empty() {
        list(
            &mut output,
            "MICROPY_REGISTERED_EXTENSIBLE_MODULES",
            &extensible,
        );
    }
    if !collected.delegations.is_empty() {
        output.push('\n');
        for (_, function) in &collected.delegations {
            writeln!(
                output,
                "extern void {function}(mp_obj_t self_in, qstr attr, mp_obj_t *dest);"
            )
            .expect("write to a string");
        }
        output.push_str("#define MICROPY_MODULE_DELEGATIONS \\\n");
        for (object, function) in &collected.delegations {
            writeln!(output, "    {{ MP_ROM_PTR(&{object}), {function} }}, \\")
                .expect("write to a string");
        }
        output.push_str("// MICROPY_MODULE_DELEGATIONS\n");
    }
    output
}

/// `root_pointers.h`.
pub fn root_pointer_header(collected: &Collected) -> String {
    let mut output = String::from("// This file was generated by build/tables.rs\n\n");
    for declaration in &collected.root_pointers {
        writeln!(output, "{declaration};").expect("write to a string");
    }
    output
}

/// `mpversion.h` for a release such as `1.29.0`. The commit is not in the header, so that the
/// version of the crate is the only source.
pub fn version_header(release: &str) -> String {
    format!(
        "// This file was generated by build/tables.rs\n\
         #define MICROPY_GIT_TAG \"v{release}\"\n\
         #define MICROPY_GIT_HASH \"<no hash>\"\n\
         #define MICROPY_BUILD_DATE \"{BUILD_DATE}\"\n"
    )
}
