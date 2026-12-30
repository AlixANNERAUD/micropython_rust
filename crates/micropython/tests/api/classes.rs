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

/// In a class method, `super()` finds the methods of a built-in base type, but it has no instance
/// for them.
#[test]
fn super_in_a_class_method() {
    with(&mut TestHost::default(), |python| {
        for (base, operation, expected) in [
            ("list", "super().append(1)", "TypeError"),
            ("str", "super().upper()", "TypeError"),
            ("list", "super().missing", "AttributeError"),
            ("type", "super().missing", "AttributeError"),
            ("Exception", "super().args", "AttributeError"),
            // The object of an exception is not an instance of a class of the script.
            (
                "list",
                "super(ValueError, ValueError(1)).args",
                "AttributeError",
            ),
        ] {
            let source =
                format!("class C({base}):\n  @classmethod\n  def make(cls): {operation}\nC.make()");
            let Err(Error::Exception(exception)) = python.execute(&source) else {
                panic!("{base}: {operation}");
            };
            assert_eq!(exception.type_name(), expected, "{base}: {operation}");
        }
        let source = "class L(list):\n  @classmethod\n  def make(cls, items):\n    \
             super().append(items, 3)\n    return cls(items)\n\
             class M(L):\n  @classmethod\n  def make(cls): return super().make([1, 2])\n  \
             def append(self, item): super().append(item + 1)\n\
             m = M.make()\nm.append(3)\nassert type(m) is M and m == [1, 2, 3, 4]\n\
             class I(int):\n  @classmethod\n  def make(cls): return super().from_bytes(b'a', 'big')\n\
             assert I.make() == 97";
        python.execute(source).unwrap();
    });
}

/// The first value of `super` is a type, and the second one is an instance or a subclass of it.
#[test]
fn super_with_wrong_values() {
    with(&mut TestHost::default(), |python| {
        for call in [
            "L.append_one(5)",
            "L.append_one(Plain())",
            "L.append_one(Plain)",
            "L.append_one([])",
            "D.get_one(I(5))",
            "D.get_one(T((1, 2)))",
            "L.clear_text('text')",
            // The global `__class__` is not a type.
            "with_global(1)",
            "super((-1, object), []).x",
        ] {
            let source = format!(
                "class Plain: pass\nclass I(int): pass\nclass T(tuple): pass\n\
                 class L(list):\n  def append_one(self): super().append(1)\n  \
                 @staticmethod\n  def clear_text(text): super().clear()\n\
                 class D(dict):\n  def get_one(self): return super().get(1)\n\
                 __class__ = 5\ndef with_global(x): super().foo()\n{call}"
            );
            let Err(Error::Exception(exception)) = python.execute(&source) else {
                panic!("{call}");
            };
            assert_eq!(exception.type_name(), "TypeError", "{call}");
        }
        // Correct values: an instance, a class, and `object`, which has no base class.
        let source = "class A:\n  def name(self): return 'A'\n  \
             @classmethod\n  def make(cls): return cls()\n\
             class B(A):\n  def name(self): return super().name() + 'B'\n  \
             @classmethod\n  def make(cls): return super().make()\n\
             class C(B): pass\nassert C.make().name() == 'AB' and B.name(C()) == 'AB'\n\
             assert super(B, C()).name() == 'A'\n\
             try: super(object, 5).x\nexcept AttributeError: pass";
        python.execute(source).unwrap();
    });
}

/// A method that a script reads from a class accepts an instance of a subclass of the built-in type.
#[test]
fn method_of_a_class_with_an_instance() {
    with(&mut TestHost::default(), |python| {
        let source = "class L(list):\n  def append(self, item): list.append(self, item + 1)\n\
             class M(L): add = L.extend\n\
             for kind in L, M:\n  items = kind()\n  kind.append(items, 1)\n  \
             kind.extend(items, [3])\n  assert items == [2, 3]\n\
             items.add([4])\nassert items == [2, 3, 4]\n\
             items = [2, 1]\nL.sort(items, key=lambda item: item)\nassert items == [1, 2]\n\
             class S(str): pass\nassert S.upper(S('a')) == S.upper('a') == 'A'";
        python.execute(source).unwrap();
    });
}

/// It refuses all other objects.
#[test]
fn method_of_a_class_with_another_object() {
    with(&mut TestHost::default(), |python| {
        for (call, expected) in [
            ("L.append(5, 1)", "TypeError"),
            ("L.append((), 1)", "TypeError"),
            ("L.append(Plain(), 1)", "TypeError"),
            // The first call leaves a list where the second one has no argument.
            ("L.append([], 1); L.append()", "TypeError"),
            ("list.append(5, 1)", "TypeError"),
            // The object of the built-in type does not exist here.
            ("New()", "AttributeError"),
        ] {
            let source = format!(
                "class Plain: pass\nclass L(list): pass\n\
                 class New(list):\n  def __init__(self): L.append(self, 1)\n{call}"
            );
            let Err(Error::Exception(exception)) = python.execute(&source) else {
                panic!("{call}");
            };
            assert_eq!(exception.type_name(), expected, "{call}");
        }
    });
}

/// The methods in `__dict__` of a built-in type have no check, so this type has no `__dict__`.
#[cfg(feature = "extended-methods")]
#[test]
fn dictionary_of_a_built_in_type() {
    with(&mut TestHost::default(), |python| {
        for call in [
            "list.__dict__['append'](5, 1)",
            "str.__dict__['upper'](5)",
            "getattr(L.__bases__[0], '__dict__')",
            "type(L.append).__dict__",
            "type.__dict__",
        ] {
            let source = format!("class L(list): pass\n{call}");
            let Err(Error::Exception(exception)) = python.execute(&source) else {
                panic!("{call}");
            };
            assert_eq!(exception.type_name(), "AttributeError", "{call}");
        }
        // A class of the script, an instance and a module have it. The class shows its own names.
        let source = "import builtins\n\
             class L(list):\n  x = 1\n  def __init__(self): self.y = 2\n\
             assert L.__dict__['x'] == 1 and 'append' not in L.__dict__\n\
             assert L().__dict__ == {'y': 2} and 'len' in builtins.__dict__";
        python.execute(source).unwrap();
    });
}

/// `json` uses the text in an object of a subclass of `io.StringIO`.
#[cfg(feature = "json")]
#[test]
fn json_in_a_subclass_of_a_stream() {
    with(&mut TestHost::default(), |python| {
        let source = "import io, json\n\
             class S(io.StringIO): pass\nclass T(S): pass\nclass B(io.BytesIO): pass\n\
             for stream in S(), T(), B(), io.StringIO():\n  \
             json.dump({'a': [1, None]}, stream)\n  stream.seek(0)\n  \
             assert json.load(stream) == {'a': [1, None]}\n\
             s = S()\njson.dump([1, 2], s)\nassert s.getvalue() == '[1, 2]'";
        python.execute(source).unwrap();
        for operation in ["json.dump(1, self)", "json.load(self)"] {
            let source = format!("class U(io.StringIO):\n  def __init__(self): {operation}\nU()");
            let Err(Error::Exception(exception)) = python.execute(&source) else {
                panic!("{operation}");
            };
            assert_eq!(exception.type_name(), "AttributeError", "{operation}");
        }
    });
}
