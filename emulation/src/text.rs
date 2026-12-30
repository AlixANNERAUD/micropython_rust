//! Text without an allocator.

use core::fmt::{self, Write};

/// At most 256 bytes of text. It drops what does not fit.
pub struct Text {
    bytes: [u8; 256],
    length: usize,
}

impl Text {
    pub fn new() -> Self {
        Self {
            bytes: [0; 256],
            length: 0,
        }
    }

    pub fn format(arguments: fmt::Arguments) -> Self {
        let mut text = Self::new();
        // `push` gives no error.
        let _ = text.write_fmt(arguments);
        text
    }

    pub fn push(&mut self, bytes: &[u8]) {
        let free = &mut self.bytes[self.length..];
        let count = bytes.len().min(free.len());
        free[..count].copy_from_slice(&bytes[..count]);
        self.length += count;
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    /// The text of bytes that are UTF-8.
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(self.bytes()).unwrap_or_default()
    }
}

impl Write for Text {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.push(text.as_bytes());
        Ok(())
    }
}
