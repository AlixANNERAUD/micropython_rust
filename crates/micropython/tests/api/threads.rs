//! The interpreter and all that belongs to it stay on one thread.

use micropython::*;

/// A type that is neither `Send` nor `Sync` has one implementation of this trait. Another type
/// has more than one. The compiler then cannot select one, and this file does not compile. This is
/// not a program in `compile_fail`, because the text of that error quotes the standard library.
trait OneThread<Marker> {
    fn check() {}
}

struct IsSend;
struct IsSync;

impl<T> OneThread<()> for T {}
impl<T: Send> OneThread<IsSend> for T {}
impl<T: Sync> OneThread<IsSync> for T {}

#[test]
fn stays_on_its_thread() {
    <Interpreter as OneThread<_>>::check();
    <Python as OneThread<_>>::check();
    <Object as OneThread<_>>::check();
    <Error as OneThread<_>>::check();
    <MemoryPlace as OneThread<_>>::check();
    <Items as OneThread<_>>::check();
    <Arguments as OneThread<_>>::check();
}
