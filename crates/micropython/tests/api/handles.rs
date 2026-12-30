//! Objects stay alive wherever Rust stores them. `mise run test-stress` runs these tests with a
//! collection at each allocation.

use std::cell::RefCell;
use std::collections::HashMap;

use micropython::*;

use crate::common::*;

/// Allocate memory, so that the collector runs and the script uses free memory again.
fn allocate(python: Python) {
    python
        .execute("for i in range(3000): [i, str(i) * 3]")
        .unwrap();
}

fn text(python: Python, number: i32) -> Object {
    let text = format!("the text with the number {number}");
    python.list([text.as_str()]).unwrap()
}

fn check(object: &Object, number: i32) {
    assert_eq!(
        object.to_string(),
        format!("['the text with the number {number}']")
    );
}

#[test]
fn in_rust_memory() {
    struct Node<'python> {
        object: Object<'python>,
        next: Option<Box<Node<'python>>>,
    }
    with(&mut TestHost::default(), |python| {
        let on_the_stack = text(python, 0);
        let boxed = Box::new(text(python, 1));
        let vector: Vec<_> = (2..50).map(|number| text(python, number)).collect();
        let map = HashMap::from([("key", RefCell::new(Some(text(python, 50))))]);
        let node = Node {
            object: text(python, 51),
            next: Some(Box::new(Node {
                object: text(python, 52),
                next: None,
            })),
        };
        let captured = text(python, 53);
        let closure: Box<dyn Fn()> = Box::new(move || check(&captured, 53));
        let results: [Result<Object, Error>; 1] = [Ok(text(python, 54))];
        let error = Error::Exception(text(python, 55));
        let items = python.list([text(python, 56)]).unwrap().iterate().unwrap();

        allocate(python);

        check(&on_the_stack, 0);
        check(&boxed, 1);
        for (object, number) in vector.iter().zip(2..) {
            check(object, number);
        }
        check(map["key"].borrow().as_ref().unwrap(), 50);
        check(&node.object, 51);
        check(&node.next.unwrap().object, 52);
        closure();
        check(results[0].as_ref().unwrap(), 54);
        let Error::Exception(object) = &error else {
            unreachable!()
        };
        check(object, 55);
        for item in items {
            check(&item.unwrap(), 56);
        }
    });
}

/// The data of a string stays valid while Rust borrows it.
#[test]
fn borrowed_text() {
    with(&mut TestHost::default(), |python| {
        python
            .execute("text = 'a' * 100\ndata = b'b' * 100")
            .unwrap();
        let text = python.global("text").unwrap().unwrap();
        let data = python.global("data").unwrap().unwrap();
        let (text, data) = (text.as_str().unwrap(), data.as_bytes().unwrap());
        python.execute("text = data = None").unwrap();
        allocate(python);
        assert_eq!(text, "a".repeat(100));
        assert_eq!(data, [b'b'; 100]);
    });
}

/// `forget` keeps an object until the end of `run`, and not longer.
#[test]
fn forgotten() {
    let _lock = lock();
    let mut heap = heap(65536);
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    for _ in 0..50 {
        interpreter.run(&mut TestHost::default(), |python| {
            let first = text(python, 1);
            // All objects together do not fit in the heap.
            std::mem::forget(python.object(&[0u8; 8192][..]).unwrap());
            let second = text(python, 2);
            drop(first);
            allocate(python);
            check(&second, 2);
        });
    }
}

#[test]
fn copies() {
    with(&mut TestHost::default(), |python| {
        let object = text(python, 1);
        let copy = python.object(&object).unwrap();
        drop(object);
        allocate(python);
        check(&copy, 1);
        copy.set_item(0, 5).unwrap();
        // Both are the same object.
        let other = python.object(&copy).unwrap();
        assert_eq!(other.to_string(), "[5]");
    });
}

/// Objects live in a function of Rust while it calls Python, and Python calls Rust again.
#[test]
fn nested_calls() {
    fn nest<'python>(
        python: Python<'python>,
        arguments: Arguments<'_, 'python>,
    ) -> Result<Object<'python>, Error<'python>> {
        let (function, depth) = (arguments.get(0)?, arguments.get(1)?.extract::<i32>()?);
        let before = text(python, depth);
        let result = if depth == 0 {
            python.list([0; 0])?
        } else {
            function.call(&[&function, &(depth - 1)])?
        };
        allocate(python);
        check(&before, depth);
        result.attribute("append")?.call(&[&before])?;
        Ok(result)
    }
    const MODULE: Module = Module {
        name: "host",
        entries: &[("nest", Value::Function(Function(&nest)))],
    };
    with_module(&mut TestHost::default(), &MODULE, |python| {
        let result = python
            .evaluate("__import__('host').nest(lambda f, n: __import__('host').nest(f, n), 5)")
            .unwrap();
        for (item, number) in result.iterate().unwrap().zip(0..) {
            check(&item.unwrap(), number);
        }
        assert_eq!(result.length().unwrap(), 6);
    });
}
