//! Python modules as bytecode.

/// A Python module that `mpy-cross` compiled to bytecode, for
/// [`ModuleSource::Bytecode`](crate::ModuleSource::Bytecode).
///
/// The code, the names and the strings stay in this data, for example in flash. The heap gets the
/// tables of the module and the objects that its code makes.
///
/// The import raises `ValueError` if the header of the data is wrong: for a file of a release with
/// another format, and for a file with native code.
#[derive(Clone, Copy, Debug)]
pub struct Bytecode(pub(crate) &'static [u8]);

impl Bytecode {
    /// Trust `data` as bytecode.
    ///
    /// # Safety
    ///
    /// `data` is the complete and unchanged output of `mpy-cross` of MicroPython 1.29. MicroPython
    /// checks only the header. Other data, such as a damaged file or a file that an attacker made,
    /// can corrupt memory. For data that the program receives, check a signature first.
    pub const unsafe fn new(data: &'static [u8]) -> Self {
        Self(data)
    }
}
