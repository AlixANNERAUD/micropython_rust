//! Objects of the program with methods.

use std::sync::atomic::{AtomicUsize, Ordering};

use micropython::*;

use crate::common::*;

/// The number of a `Counter` is an index in this array.
static COUNTS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];

static COUNTER: Class = Class {
    name: "Counter",
    entries: &[
        ("add", Member::method(&add)),
        ("add_later", Member::method(&add_later)),
        ("__enter__", Member::method(&enter)),
        ("__exit__", Member::method(&exit)),
        ("__next__", Member::method(&next)),
        (
            "close",
            Member::method(&|python, _| python.evaluate("print('close')")),
        ),
        ("__aenter__", SHOW),
        ("__aexit__", SHOW),
        ("LIMIT", Member::Integer(30)),
        ("UNIT", Member::Text("turns")),
        ("LIMIT", Member::Integer(1)),
    ],
};

/// The special names of `async with` return a coroutine of the script.
const SHOW: Member = Member::method(&|python, _| python.evaluate("show()"));

static OTHER: Class = Class {
    name: "Other",
    entries: &[],
};

fn count<'python>(object: &Object<'python>) -> Result<&'static AtomicUsize, Error<'python>> {
    Ok(&COUNTS[object.number(&COUNTER)?])
}

/// `counter.add(*values)`
fn add<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let count = count(&arguments.get(0)?)?;
    for index in 1..arguments.count() {
        count.fetch_add(arguments.get(index)?.extract()?, Ordering::Relaxed);
    }
    python.object(count.load(Ordering::Relaxed))
}

/// As `add`, after much garbage. Only the C code holds the object during the collections.
fn add_later<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.execute(CHURN)?;
    add(python, arguments)
}

/// Much garbage. The heap of a test does not hold it, so the collector runs.
const CHURN: &str = "for i in range(8000):
    garbage = [str(i) * 16, [i] * 8]";

fn enter<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    python.execute("print('enter')")?;
    python.object(&arguments.get(0)?)
}

/// It suppresses a `KeyError`.
fn exit<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let kind = arguments.get(1)?;
    python.set_global("kind", &kind)?;
    python.execute("print('exit', kind)")?;
    let suppress = python.evaluate("kind is KeyError")?;
    python.object((arguments.count() == 4) && suppress.extract::<bool>()?)
}

fn next<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let count = count(&arguments.get(0)?)?;
    let turn = count.fetch_add(1, Ordering::Relaxed);
    if turn >= 3 {
        return Err(python.error(ExceptionKind::StopIteration, ""));
    }
    python.object(turn)
}

/// `board.Counter(number)`
fn counter<'python>(
    python: Python<'python>,
    arguments: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    let number = arguments.get(0)?.extract()?;
    python.instance(&COUNTER, number)
}

const BOARD: Module = Module {
    name: "board",
    entries: &[
        ("Counter", Value::Function(Function(&counter))),
        // The method as a function of a module: a script can give it each argument.
        ("add", Value::Function(Function(&add))),
    ],
};

/// Run a program that has `Counter`, with all counts at 0.
fn with_counter<R>(
    host: &mut TestHost,
    program: impl for<'python> FnOnce(Python<'python>) -> R,
) -> R {
    with_module(host, &BOARD, |python| {
        for count in &COUNTS {
            count.store(0, Ordering::Relaxed);
        }
        python.execute("from board import Counter, add").unwrap();
        program(python)
    })
}

/// The output of a script, which must succeed.
fn output(script: &str) -> String {
    let mut host = TestHost::default();
    with_counter(&mut host, |python| {
        if let Err(error) = python.execute(script) {
            panic!("{error}");
        }
    });
    host.text().to_owned()
}

#[test]
fn methods_and_constants() {
    let text = output(
        "c = Counter(1)\n\
         c.add(4)\n\
         print(c.add(5), c.LIMIT, c.UNIT, getattr(c, 'add')(), hasattr(c, 'missing'))",
    );
    assert_eq!(text, "9 30 turns 9 False\n");
}

/// The bound method keeps its object alive. More than 3 arguments use another call path.
#[test]
fn bound_method() {
    let text = output(
        "add = Counter(1).add\n\
         add_later = Counter(2).add_later\n\
         for i in range(8000):\n    \
             garbage = [str(i) * 16, [i] * 8]\n\
         print(add(1), add(1, 1, 1, 1, 1, 1))\n\
         print(add_later(1, 1, 1, 1, 1, 1), Counter(3).add_later(5))",
    );
    assert_eq!(text, "1 7\n6 5\n");
}

#[test]
fn with_statement() {
    let text = output(
        "c = Counter(0)\n\
         with c as same:\n    \
             print('body', same is c)\n\
         try:\n    \
             with c:\n        \
                 raise ValueError\n\
         except ValueError:\n    \
             print('raised')\n\
         with c:\n    \
             raise KeyError\n\
         print('after')",
    );
    assert_eq!(
        text,
        "enter\nbody True\nexit None\n\
         enter\nexit <class 'ValueError'>\nraised\n\
         enter\nexit <class 'KeyError'>\nafter\n"
    );
}

#[test]
fn iteration() {
    let text = output(
        "for x in Counter(0):\n    \
             print(x)\n\
         def turns(counter):\n    \
             yield from counter\n\
         print(list(Counter(1)), 5 in Counter(2))\n\
         waiting = turns(Counter(3))\n\
         next(waiting)\n\
         waiting.close()\n\
         counter = Counter(3)\n\
         print(next(counter), list(turns(counter)))",
    );
    // `yield from` gives the `close` of the generator to the object.
    assert_eq!(text, "0\n1\n2\n[0, 1, 2] False\nclose\n1 [2]\n");

    with_counter(&mut TestHost::default(), |python| {
        let counter = python.evaluate("Counter(0)").unwrap();
        let items: Vec<usize> = counter
            .iterate()
            .unwrap()
            .map(|item| item.unwrap().extract().unwrap())
            .collect();
        assert_eq!(items, [0, 1, 2]);
    });
}

/// `sum` calls `__next__` from C, with no jump of the bytecode. `__next__` ends after many turns, so
/// that without a `poll` this test fails and does not hang.
#[test]
fn stop_and_interrupt_in_sum() {
    static SENSOR: Class = Class {
        name: "Sensor",
        entries: &[("__next__", Member::method(&sample))],
    };
    let stop = TestHost {
        polls_before_stop: Some(20),
        ..TestHost::default()
    };
    let interrupt = TestHost {
        interrupts: 20..21,
        ..TestHost::default()
    };
    for (mut host, start) in [(stop, "the program stopped"), (interrupt, "Keyboard")] {
        with(&mut host, |python| {
            let sensor = python.instance(&SENSOR, 0).unwrap();
            python.set_global("sensor", sensor).unwrap();
            let error = python.execute("sum(sensor)").unwrap_err();
            assert!(format!("{error}").starts_with(start), "{error}");
        });
    }
}

fn sample<'python>(
    python: Python<'python>,
    _: Arguments<'_, 'python>,
) -> Result<Object<'python>, Error<'python>> {
    static TURNS: AtomicUsize = AtomicUsize::new(0);
    match TURNS.fetch_add(1, Ordering::Relaxed) {
        0..1000 => python.object(1),
        _ => Err(python.error(ExceptionKind::StopIteration, "")),
    }
}

/// `async with` calls `__aenter__` and `__aexit__`.
#[cfg(feature = "extended-language")]
#[test]
fn async_with() {
    let text = output(
        "async def show(): print('special')\n\
         async def main():\n  async with Counter(0): print('body')\n\
         try: main().send(None)\n\
         except StopIteration: pass",
    );
    assert_eq!(text, "special\nbody\nspecial\n");
}

/// Without `__next__`, an object is not an iterator, and a class has no special method that the
/// script can add.
#[test]
fn no_special_method() {
    with_counter(&mut TestHost::default(), |python| {
        let other = python.instance(&OTHER, 0).unwrap();
        python.set_global("other", &other).unwrap();
        for source in [
            "for x in other: pass",
            "list(other)",
            "len(other)",
            "other[0]",
            "other()",
            "other + 1",
        ] {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::TypeError), "{source}: {error}");
        }
        for source in ["with other: pass", "other.add"] {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::AttributeError), "{source}: {error}");
        }
    });
}

#[test]
fn equality_and_text() {
    let text = output(
        "c = Counter(1)\n\
         print(c, repr(c), c == c, c == Counter(1), c != Counter(1), bool(c))\n\
         print({c: 'key'}[c], isinstance(c, type(c)))",
    );
    assert_eq!(text, "<Counter> <Counter> True False True True\nkey True\n");
}

#[test]
fn wrong_object() {
    with_counter(&mut TestHost::default(), |python| {
        let counter = python.instance(&COUNTER, 7).unwrap();
        assert_eq!(counter.number(&COUNTER).unwrap(), 7);
        let other = python.instance(&OTHER, usize::MAX).unwrap();
        assert_eq!(other.number(&OTHER).unwrap(), usize::MAX);
        let objects = [
            python.evaluate("5").unwrap(),
            python.evaluate("10 ** 9").unwrap(),
            python.evaluate("'Counter'").unwrap(),
            python.none().unwrap(),
            python.evaluate("Counter").unwrap(),
            python.evaluate("type(Counter(0))").unwrap(),
            python.evaluate("Counter(0).add").unwrap(),
            other,
        ];
        for object in &objects {
            let error = object.number(&COUNTER).unwrap_err();
            assert!(error.is(ExceptionKind::TypeError), "{object:?}: {error}");
        }
        assert!(counter.number(&OTHER).is_err());
        // A script cannot give a method another object.
        python.set_global("other", &objects[7]).unwrap();
        for source in ["add(5)", "add(other)", "add(None)", "add()"] {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::TypeError), "{source}: {error}");
        }
    });
}

#[test]
fn no_change() {
    with_counter(&mut TestHost::default(), |python| {
        python.execute("c = Counter(0)").unwrap();
        for source in ["c.x = 1", "c.add = 1", "del c.add", "c.missing", "del c.x"] {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::AttributeError), "{source}: {error}");
        }
        for source in [
            "class C(type(c)): pass",
            "type('C', (type(c),), {})",
            "type(c)()",
        ] {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::TypeError), "{source}: {error}");
        }
        // With `object`, a script can make only an object of its own classes.
        #[cfg(feature = "extended-methods")]
        for source in [
            "object.__new__(type(c))",
            "object.__setattr__(c, 'x', 1)",
            "object.__delattr__(c, 'x')",
        ] {
            let error = python.execute(source).unwrap_err();
            assert!(error.is(ExceptionKind::TypeError), "{source}: {error}");
        }
    });
}

#[test]
fn next_run() {
    let _lock = lock();
    let mut heap = heap(64 * 1024);
    let mut host = TestHost::default();
    let mut interpreter = Interpreter::new(&mut heap, LIMITS).unwrap();
    interpreter.run(&mut host, |python| {
        let counter = python.instance(&COUNTER, 2).unwrap();
        python.set_global("c", counter).unwrap();
    });
    interpreter.run(&mut host, |python| {
        python.execute("add = c.add").unwrap();
        let counter = python.global("c").unwrap().unwrap();
        assert_eq!(counter.number(&COUNTER).unwrap(), 2);
    });
    interpreter.run(&mut host, |python| {
        COUNTS[2].store(0, Ordering::Relaxed);
        python.execute("print(c, add(3))").unwrap();
    });
    assert_eq!(host.text(), "<Counter> 3\n");
}

/// Fill each free block of the heap with an object, then bind a method. The list of the objects does
/// not grow, so it does not leave large free parts. The function compiles before the heap is full.
const FULL: &str = "c = Counter(0)
c.add(1)
def full():
    keep = [None] * 8000
    index = 0
    try:
        while True:
            keep[index] = []
            index += 1
    except MemoryError:
        pass
    try:
        while True:
            keep[index] = (index,)
            index += 1
    except MemoryError:
        pass
    try:
        c.add
    except MemoryError:
        return True
    return False";

#[test]
fn full_heap() {
    with_counter(&mut TestHost::default(), |python| {
        python.execute(FULL).unwrap();
        let full = python.evaluate("full()").unwrap();
        assert!(full.extract::<bool>().unwrap());
        // The function ended, so its list is garbage and the object still works.
        python.execute("assert c.add(1) == 2").unwrap();

        // The same from Rust. Each handle is one block.
        let counter = python.global("c").unwrap().unwrap();
        let mut blocks = Vec::new();
        while let Ok(block) = python.none() {
            blocks.push(block);
        }
        assert!(matches!(
            python.instance(&COUNTER, 1),
            Err(Error::Memory(_))
        ));
        assert!(matches!(counter.attribute("add"), Err(Error::Memory(_))));
        assert!(matches!(counter.number(&COUNTER), Err(Error::Memory(_))));
        drop(blocks);
        assert_eq!(counter.number(&COUNTER).unwrap(), 0);
        counter.attribute("add").unwrap().call(&[&1]).unwrap();
        assert_eq!(COUNTS[0].load(Ordering::Relaxed), 3);
    });
}

/// The name of a class is at most 255 bytes, as each name in Python.
#[test]
fn long_name() {
    static LONG: Class = Class {
        name: "nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn\
               nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn\
               nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn\
               nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn",
        entries: &[],
    };
    with(&mut TestHost::default(), |python| {
        let error = python.instance(&LONG, 0).unwrap_err();
        assert!(error.is(ExceptionKind::RuntimeError), "{error}");
    });
}

#[cfg(feature = "float")]
#[test]
fn float_member() {
    static RATE: Class = Class {
        name: "Rate",
        entries: &[("HALF", Member::Float(0.5))],
    };
    with(&mut TestHost::default(), |python| {
        let rate = python.instance(&RATE, 0).unwrap();
        let half = rate.attribute("HALF").unwrap().extract::<f32>();
        assert_eq!(half.unwrap(), 0.5);
    });
}

#[test]
fn debug_text() {
    let text = format!("{OTHER:?} {:?}", Member::method(&add));
    assert_eq!(
        text,
        r#"Class { name: "Other", entries: [] } Method(Method(Function))"#
    );
}
