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
