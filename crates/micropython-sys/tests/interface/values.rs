//! Conversions, collections and cells.

use micropython_sys::*;

use crate::common::*;

#[test]
fn integers() {
    with(&mut Host::default(), || {
        // The last two are the limits of an integer without an allocation on a 32-bit target.
        for value in [0, -1, (1 << 30) - 1, -(1 << 30)] {
            assert_eq!(Handle::integer(value).unwrap().as_integer().unwrap(), value);
        }
        for value in [i64::MIN, i64::MAX] {
            let result = Handle::integer(value).and_then(|object| object.as_integer());
            if cfg!(feature = "big-integers") {
                assert_eq!(result.unwrap(), value);
            } else {
                assert!(
                    result
                        .unwrap_err()
                        .exception
                        .unwrap()
                        .is_kind(OVERFLOW_ERROR)
                );
            }
        }
        if cfg!(feature = "big-integers") {
            for source in ["1 << 63", "-(1 << 63) - 1", "1 << 200"] {
                let failure = evaluate(source).unwrap().as_integer().unwrap_err();
                assert!(
                    failure.exception.unwrap().is_kind(OVERFLOW_ERROR),
                    "{source}"
                );
            }
        }
        let failure = Handle::string("1").unwrap().as_integer().unwrap_err();
        assert!(failure.exception.unwrap().is_kind(TYPE_ERROR));
    });
}

#[cfg(feature = "float")]
#[test]
#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the cells and the places are valid"
)]
fn floats() {
    with(&mut Host::default(), || {
        let number = object(|result| unsafe { micropython_new_float(1.5, result) }).unwrap();
        assert_eq!(number.print(PRINT_STRING), "1.5");
        let mut value = 0.0;
        for (source, expected) in [("3", 3.0), ("-0.25", -0.25)] {
            let object = evaluate(source).unwrap();
            outcome(|result| unsafe { micropython_get_float(object.0, &mut value, result) })
                .unwrap();
            assert_eq!(value, expected);
        }
    });
}

#[test]
fn strings() {
    with(&mut Host::default(), || {
        for text in ["", "print", "é\0ù", &"long ".repeat(100)] {
            let object = Handle::string(text).unwrap();
            assert_eq!(object.data(false).unwrap(), text.as_bytes());
            assert!(object.data(true).is_none());
            let object = Handle::bytes(text.as_bytes()).unwrap();
            assert_eq!(object.data(true).unwrap(), text.as_bytes());
            assert!(object.data(false).is_none());
        }
        // The caller must check the text: a surrogate is not valid UTF-8.
        let object = evaluate("'\\ud800'").unwrap();
        assert!(std::str::from_utf8(object.data(false).unwrap()).is_err());
        // The name of a global can contain any character, but its length has a limit.
        set_global("a\0b", &object).unwrap();
        assert!(global("a\0b").is_some());
        set_global(&"n".repeat(300), &object).unwrap_err();
    });
}

#[test]
fn collections() {
    with(&mut Host::default(), || {
        let dictionary = Handle::collection(DICTIONARY).unwrap();
        let key = Handle::string("key").unwrap();
        dictionary
            .set_item(&key, &Handle::constant(TRUE).unwrap())
            .unwrap();
        assert_eq!(dictionary.item(&key).unwrap().as_constant(), TRUE);
        assert_eq!(dictionary.length().unwrap(), 1);
        assert_eq!(dictionary.print(PRINT_REPRESENTATION), "{'key': True}");
        let missing = dictionary.item(&Handle::integer(1).unwrap()).unwrap_err();
        assert!(missing.exception.unwrap().is_kind(KEY_ERROR));

        let list = Handle::collection(LIST).unwrap();
        for value in 0..3 {
            list.append(&Handle::integer(value).unwrap()).unwrap();
        }
        let iterator = list.tuple().unwrap().iterate().unwrap();
        for value in 0..3 {
            assert_eq!(
                iterator.next().unwrap().unwrap().as_integer().unwrap(),
                value
            );
        }
        assert!(iterator.next().unwrap().is_none());
        assert_eq!(Handle::constant(NONE).unwrap().as_constant(), NONE);
        assert_eq!(Handle::constant(FALSE).unwrap().as_constant(), FALSE);
        assert_eq!(list.as_constant(), -1);
        assert_eq!(list.type_name(), "list");
    });
}

/// The collector finds objects that only a cell holds, and `release` accepts any order.
#[test]
fn cells_keep_objects() {
    with(&mut Host::default(), || {
        // The vector is in the Rust heap, which the collector does not scan.
        let mut handles: Vec<_> = (0..200)
            .map(|number| {
                (
                    number,
                    evaluate(&format!("[{number}, 'item {number}']")).unwrap(),
                )
            })
            .collect();
        for round in 0..4 {
            handles.retain(|(number, _)| number % 4 != round / 2 || number % 3 == 0);
            execute("garbage = [[number] * 9 for number in range(300)]\ngarbage = None").unwrap();
            for (number, handle) in &handles {
                assert_eq!(
                    handle.print(PRINT_REPRESENTATION),
                    format!("[{number}, 'item {number}']")
                );
            }
        }
    });
}

/// `__len__` can return any object.
#[test]
fn lengths() {
    with(&mut Host::default(), || {
        execute(
            "class C:\n  def __init__(self, n): self.n = n\n  def __len__(self): return self.n",
        )
        .unwrap();
        let length = |source: &str| evaluate(source).unwrap().length();
        assert_eq!(length("C(945)").unwrap(), 945);
        for (source, kind) in [
            ("C('text')", TYPE_ERROR),
            ("C(None)", TYPE_ERROR),
            ("C(-1)", VALUE_ERROR),
            ("5", TYPE_ERROR),
        ] {
            let failure = length(source).unwrap_err();
            assert!(failure.exception.unwrap().is_kind(kind), "{source}");
        }
    });
}

#[cfg(feature = "big-integers")]
#[test]
#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the cell and the place are valid"
)]
fn failure_writes_no_integer() {
    with(&mut Host::default(), || {
        let object = evaluate("(1 << 63) + 5").unwrap();
        let mut value = 7;
        outcome(|result| unsafe { micropython_get_integer(object.0, &mut value, result) })
            .unwrap_err();
        assert_eq!(value, 7);
    });
}

extern "C" fn refuse(calls: *mut std::ffi::c_void, _: *const u8, _: usize) -> bool {
    // SAFETY: `print_stops` gives a pointer to a number.
    unsafe { *calls.cast::<usize>() += 1 };
    false
}

#[test]
#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the cell, the function and the number are valid"
)]
fn print_stops() {
    with(&mut Host::default(), || {
        let object = evaluate("[1, 2, 3]").unwrap();
        for kind in [PRINT_STRING, PRINT_REPRESENTATION] {
            let mut calls = 0usize;
            let context = (&raw mut calls).cast();
            let failure = outcome(|result| unsafe {
                micropython_print(object.0, kind, refuse, context, result)
            })
            .unwrap_err();
            assert!(failure.exception.unwrap().is_kind(OS_ERROR));
            assert_eq!(calls, 1);
        }
        assert_eq!(object.print(PRINT_STRING), "[1, 2, 3]");
    });
}

extern "C" fn call_again(status: *mut std::ffi::c_void, _: *const u8, _: usize) -> bool {
    let failure = evaluate("[0] * 100").unwrap_err();
    // SAFETY: `print_refuses_calls` gives a pointer to a number.
    unsafe { *status.cast::<i32>() = failure.status };
    true
}

/// A script that runs during `write` could free the text.
#[test]
#[allow(
    clippy::undocumented_unsafe_blocks,
    reason = "the cell, the function and the number are valid"
)]
fn print_refuses_calls() {
    with(&mut Host::default(), || {
        let object = evaluate("[1, 2, 3]").unwrap();
        let mut status = OK;
        let context = (&raw mut status).cast();
        outcome(|result| unsafe {
            micropython_print(object.0, PRINT_STRING, call_again, context, result)
        })
        .unwrap();
        assert_eq!(status, STACK);
        assert_eq!(evaluate("1 + 1").unwrap().as_integer().unwrap(), 2);
    });
}
