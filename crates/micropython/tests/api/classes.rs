//! Classes that MicroPython does not check completely.

use micropython::*;

use crate::common::*;

/// `return` in the body of a class does not change the object that it returns.
#[test]
fn return_in_a_class_body() {
    with(&mut TestHost::default(), |python| {
        let result = python.execute("class C: return 5");
        if cfg!(feature = "extended-methods") {
            assert!(
                matches!(result, Err(Error::Exception(error)) if error.type_name() == "SyntaxError")
            );
        } else {
            result.unwrap();
        }
        let source = "values = (1, 2)\n\
             for value in values, 5, 'text', None, ..., values:\n  \
             assert type(__build_class__(lambda: value, 'C')) is type\n\
             assert values == (1, 2) and str(...) == 'Ellipsis'";
        python.execute(source).unwrap();
        // The cell of `__class__` still gets the class.
        let source = "class A:\n  def name(self): return 'A'\n\
             class B(A):\n  def name(self): return super().name() + 'B'\n  \
             def type(self): return __class__\n\
             assert B().name() == 'AB' and B().type() is B";
        python.execute(source).unwrap();
    });
}

/// The object of the built-in type does not exist before `super().__init__()`.
#[test]
fn built_in_base_without_its_object() {
    with(&mut TestHost::default(), |python| {
        for (base, operation, expected) in [
            ("list", "for item in self: pass", "AttributeError"),
            ("dict", "a, b = self", "AttributeError"),
            ("map", "[].extend(self)", "AttributeError"),
            ("bytes", "bytes(self)", "AttributeError"),
            ("tuple", "(1,) < self", "AttributeError"),
            ("tuple", "(1,) + self", "AttributeError"),
            ("list", "self.append(1)", "AttributeError"),
            ("Exception", "raise self", "TypeError"),
            // These call the function in the place of the object, with wrong arguments.
            ("type", "self(5)", "TypeError"),
            ("type", "self([])", "TypeError"),
            ("type", "self(object())", "TypeError"),
            ("type", "self(Plain(), 'X')", "TypeError"),
            ("list", "self == Spy()\n    Spy.other(5)", "TypeError"),
            ("list", "super(C, C).__init__()", "TypeError"),
        ] {
            let source = format!(
                "class Plain: pass\n\
                 class Spy:\n  def __eq__(self, other): Spy.other = other\n\
                 class C({base}):\n  def __init__(self):\n    {operation}\nC()"
            );
            let Err(Error::Exception(exception)) = python.execute(&source) else {
                panic!("{base}: {operation}");
            };
            assert_eq!(exception.type_name(), expected, "{base}: {operation}");
        }
        // After it, all these operations work.
        let source = "class L(list):\n  def __init__(self, items):\n    \
             super().__init__(items)\n    assert [i for i in self] == items\n\
             assert L([1, 2]) == [1, 2]\n\
             class T(tuple): pass\n\
             assert (1,) + T([2]) == (1, 2) and (1,) < T([2])\n\
             class B(bytes): pass\nassert bytes(B(b'a')) == b'a'\n\
             class M(type): pass\nassert M('X', (), {'a': 5})().a == 5";
        python.execute(source).unwrap();
    });
}
