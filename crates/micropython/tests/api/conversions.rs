//! Conversions between Rust and Python.

use micropython::*;

use crate::common::*;

#[test]
fn integers() {
    with(&mut TestHost::default(), |python| {
        macro_rules! check {
            ($($integer:ty)*) => {$(
                for value in [<$integer>::MIN, 0, 1, 100] {
                    // Without big integers, a large value does not fit.
                    match python.object(value) {
                        Ok(object) => {
                            assert_eq!(object.type_name(), "int");
                            assert_eq!(object.to_string(), value.to_string());
                            assert_eq!(object.extract::<$integer>().unwrap(), value);
                        }
                        Err(error) => assert!(error.is(ExceptionKind::OverflowError)),
                    }
                }
            )*};
        }
        check!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);

        let object = python.object(300).unwrap();
        let error = object.extract::<u8>().unwrap_err();
        assert_eq!(error.to_string(), "OverflowError: integer does not fit");
        assert!(object.extract::<i8>().is_err());
        let error = python.object(-1).unwrap().extract::<u32>().unwrap_err();
        assert!(error.is(ExceptionKind::OverflowError));
        let error = python.object(u64::MAX).unwrap_err();
        assert!(error.is(ExceptionKind::OverflowError));
        let error = python.object("1").unwrap().extract::<i32>().unwrap_err();
        assert!(error.is(ExceptionKind::TypeError));
    });
}

#[cfg(feature = "big-integers")]
#[test]
fn big_integers() {
    with(&mut TestHost::default(), |python| {
        for value in [i64::MIN, i64::MAX] {
            let object = python.object(value).unwrap();
            assert_eq!(object.to_string(), value.to_string());
            assert_eq!(object.extract::<i64>().unwrap(), value);
        }
        let error = python.evaluate("1 << 63").unwrap().extract::<i64>();
        assert!(error.unwrap_err().is(ExceptionKind::OverflowError));
    });
}

#[cfg(feature = "float")]
#[test]
fn floats() {
    with(&mut TestHost::default(), |python| {
        let object = python.object(1.5f32).unwrap();
        assert_eq!(object.type_name(), "float");
        assert_eq!(object.extract::<f32>().unwrap(), 1.5);
        assert_eq!(python.object(2).unwrap().extract::<f32>().unwrap(), 2.0);
        let error = python.object(true).unwrap().extract::<f32>().unwrap_err();
        assert!(error.is(ExceptionKind::TypeError));
        let error = python.object("1").unwrap().extract::<f32>().unwrap_err();
        assert!(error.is(ExceptionKind::TypeError));
    });
}

#[test]
fn constants() {
    with(&mut TestHost::default(), |python| {
        for value in [true, false] {
            assert_eq!(
                python.object(value).unwrap().extract::<bool>().unwrap(),
                value
            );
        }
        let none = python.none().unwrap();
        assert_eq!(none.type_name(), "NoneType");
        assert_eq!(none.extract::<Option<i32>>().unwrap(), None);
        assert!(none.extract::<bool>().is_err());
        assert_eq!(python.object(None::<i32>).unwrap().to_string(), "None");
        let some = python.object(Some(5)).unwrap();
        assert_eq!(some.extract::<Option<i32>>().unwrap(), Some(5));
        // An integer is not a `bool`.
        assert!(python.object(1).unwrap().extract::<bool>().is_err());
    });
}

#[test]
fn strings() {
    with(&mut TestHost::default(), |python| {
        for text in ["", "a", "é€𝄞", "with\0zero", &"long ".repeat(100)] {
            let object = python.object(text).unwrap();
            assert_eq!(object.as_str(), Some(text));
            assert_eq!(object.extract::<&str>().unwrap(), text);
            assert_eq!(object.as_bytes(), None);
        }
        let data = b"\x00\xff data".as_slice();
        let object = python.object(data).unwrap();
        assert_eq!(object.type_name(), "bytes");
        assert_eq!(object.as_bytes(), Some(data));
        assert_eq!(object.extract::<&[u8]>().unwrap(), data);
        assert_eq!(object.as_str(), None);
        assert!(object.extract::<&str>().is_err());
        assert_eq!(
            python.object(b"".as_slice()).unwrap().as_bytes(),
            Some(&[][..])
        );

        // Half of a character is not a Rust `str`.
        let surrogate = python.evaluate(r"'\ud800'").unwrap();
        assert_eq!(surrogate.type_name(), "str");
        assert_eq!(surrogate.as_str(), None);
    });
}

#[test]
fn collections() {
    with(&mut TestHost::default(), |python| {
        let list = python.list([1, 2, 3]).unwrap();
        assert_eq!(list.to_string(), "[1, 2, 3]");
        list.set_item(0, "text").unwrap();
        assert_eq!(list.item(0).unwrap().as_str(), Some("text"));
        assert_eq!(list.length().unwrap(), 3);

        let items: [&dyn ToObject; 3] = [&1, &"two", &list];
        let tuple = python.tuple(items).unwrap();
        assert_eq!(tuple.to_string(), "(1, 'two', ['text', 2, 3])");
        assert!(
            tuple
                .set_item(0, 0)
                .unwrap_err()
                .is(ExceptionKind::TypeError)
        );

        let dictionary = python.dictionary([("a", 1), ("b", 2)]).unwrap();
        dictionary.set_item("c", tuple).unwrap();
        assert_eq!(dictionary.length().unwrap(), 3);
        assert_eq!(dictionary.item("b").unwrap().extract::<i32>().unwrap(), 2);
        let error = dictionary.item("missing").unwrap_err();
        assert!(error.is(ExceptionKind::KeyError));
        let mut keys: Vec<_> = dictionary
            .iterate()
            .unwrap()
            .map(|key| key.unwrap().to_string())
            .collect();
        keys.sort();
        assert_eq!(keys, ["a", "b", "c"]);

        // A list has no hash.
        assert!(python.dictionary([(&list, 1)]).is_err());
        assert_eq!(python.list([0; 0]).unwrap().length().unwrap(), 0);
        let error = python.object(1).unwrap().length().unwrap_err();
        assert!(error.is(ExceptionKind::TypeError));
    });
}

#[test]
fn iteration() {
    with(&mut TestHost::default(), |python| {
        python
            .execute(
                "def numbers():\n  yield 1\n  yield 2\n  raise ValueError('three')\n\
                 class Wrong:\n  def __iter__(self): return 1",
            )
            .unwrap();
        let mut items = python.evaluate("numbers()").unwrap().iterate().unwrap();
        assert_eq!(items.next().unwrap().unwrap().extract::<i32>().unwrap(), 1);
        assert_eq!(items.next().unwrap().unwrap().extract::<i32>().unwrap(), 2);
        let error = items.next().unwrap().unwrap_err();
        assert_eq!(error.to_string(), "ValueError: three");
        assert!(items.next().is_none());

        assert!(python.object(1).unwrap().iterate().is_err());
        let mut items = python.evaluate("Wrong()").unwrap().iterate().unwrap();
        assert!(items.next().unwrap().is_err());
        assert!(items.next().is_none());
    });
}

#[test]
fn attributes_and_calls() {
    with(&mut TestHost::default(), |python| {
        python
            .execute("class C:\n  value = 5\n  def add(self, a, b): return self.value + a + b")
            .unwrap();
        let instance = python.global("C").unwrap().unwrap().call(&[]).unwrap();
        assert_eq!(instance.type_name(), "C");
        let value: i32 = instance.attribute("value").unwrap().extract().unwrap();
        assert_eq!(value, 5);
        let sum = instance.attribute("add").unwrap().call(&[&1, &2]).unwrap();
        assert_eq!(sum.extract::<i32>().unwrap(), 8);
        let error = instance.attribute("missing").unwrap_err();
        assert!(error.is(ExceptionKind::AttributeError));
        let error = instance.call(&[]).unwrap_err();
        assert!(error.is(ExceptionKind::TypeError));
    });
}

/// A script can give a type any name.
#[test]
fn name_of_a_type() {
    with(&mut TestHost::default(), |python| {
        let object = python.evaluate(r"type('\ud800', (), {})()").unwrap();
        assert_eq!(object.type_name(), "?");
    });
}
