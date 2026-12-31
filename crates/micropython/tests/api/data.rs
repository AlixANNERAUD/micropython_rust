//! The module `struct`.

use crate::common::*;

/// Run a script with a new interpreter. The result is its output. The error is the line of the
/// type and the message.
fn run(script: &str) -> Result<String, String> {
    let mut host = TestHost::default();
    with(&mut host, |python| {
        python.execute(script).map_err(|error| error.to_string())
    })?;
    Ok(host.text().to_owned())
}

/// Each of these calls raises an exception of this type.
fn raises(start: &str, exception: &str, calls: &[&str]) {
    for call in calls {
        let error = run(&format!("{start}\n{call}")).expect_err(call);
        assert!(error.starts_with(exception), "{call}: {error}");
    }
}

#[cfg(feature = "struct")]
mod structure {
    use super::*;

    const START: &str = "import struct";

    #[test]
    fn pack_and_unpack() {
        let output = run(r"
import struct
for order in '<>!':
    data = struct.pack(order + 'IhB', 1, -2, 3)
    print(data, struct.unpack(order + 'IhB', data), struct.calcsize(order + 'IhB'))
data = struct.pack('<2sx2B', b'abc', 4, 5)
print(data, struct.unpack_from('<2s', data), struct.unpack_from('<B', data, -2))
print(struct.calcsize('bi'), struct.calcsize('<bi'), struct.calcsize(''))
")
        .unwrap();
        assert_eq!(
            output,
            "b'\\x01\\x00\\x00\\x00\\xfe\\xff\\x03' (1, -2, 3) 7\n\
             b'\\x00\\x00\\x00\\x01\\xff\\xfe\\x03' (1, -2, 3) 7\n\
             b'\\x00\\x00\\x00\\x01\\xff\\xfe\\x03' (1, -2, 3) 7\n\
             b'ab\\x00\\x04\\x05' (b'ab',) (4,)\n\
             8 5 0\n"
        );
    }

    #[test]
    fn integer_letters() {
        let output = run(r"
import struct
for letter, value in zip('bBhHiIlLqQ', (-128, 255, -32768, 65535, -5, 7, -9, 11, -13, 15)):
    data = struct.pack('<' + letter, value)
    print(len(data), struct.unpack('<' + letter, data)[0] == value, end=';')
")
        .unwrap();
        assert_eq!(
            output,
            "1 True;1 True;2 True;2 True;4 True;4 True;4 True;4 True;8 True;8 True;"
        );
    }

    #[cfg(feature = "float")]
    #[test]
    fn float_letters() {
        let output = run(r"
import struct
for letter in 'efd':
    data = struct.pack('<' + letter, 1.5)
    print(data, struct.unpack('<' + letter, data))
")
        .unwrap();
        assert_eq!(
            output,
            "b'\\x00>' (1.5,)\n\
             b'\\x00\\x00\\xc0?' (1.5,)\n\
             b'\\x00\\x00\\x00\\x00\\x00\\x00\\xf8?' (1.5,)\n"
        );
    }

    #[cfg(not(feature = "float"))]
    #[test]
    fn no_float_letters() {
        raises(
            START,
            "ValueError",
            &[
                "struct.calcsize('e')",
                "struct.pack('<f', 1)",
                "struct.unpack('>d', b'12345678')",
            ],
        );
    }

    /// `O` and `S` make a pointer from a number. `P` gives an address.
    #[test]
    fn no_pointer_letters() {
        raises(
            START,
            "ValueError",
            &[
                "struct.unpack('O', bytes(16))",
                "struct.unpack('S', bytes(16))",
                "struct.unpack('<P', bytes(16))",
                "struct.pack('O', 1)",
                "struct.calcsize('P')",
            ],
        );
    }

    /// Sizes and numbers of items that do not fit in the heap. Some of the sums are a small number in
    /// 32 or 64 bits.
    #[test]
    fn large_counts() {
        let wrap_32 = "1073741823x".repeat(4) + "8x";
        let wrap_64 = "4611686018427387903x".repeat(4) + "8x";
        let items_32 = "1073741823B".repeat(4) + "8B";
        let formats = [
            "2000000000s",
            "1000000000B",
            "99999999999999999999999999x",
            "0000000000000000000000000000002000000000x",
            "200000x200000x",
            "300000s",
            "100000i",
            &wrap_32,
            &wrap_64,
            &items_32,
        ];
        for format in formats {
            for call in [
                "struct.calcsize(f)",
                "struct.pack(f)",
                "struct.unpack(f, b'1234')",
                "struct.unpack_from(f, b'1234', 1)",
            ] {
                let script = format!("import struct\nf = '{format}'\n{call}");
                let error = run(&script).expect_err(&script);
                assert!(error.starts_with("ValueError"), "{script}: {error}");
            }
        }
        // The largest sizes that fit are not refused.
        assert_eq!(
            run("import struct\nprint(struct.calcsize('100000x'), len(struct.pack('4000B')))")
                .unwrap(),
            "100000 4000\n"
        );
    }

    #[test]
    fn outside_the_buffer() {
        raises(
            START,
            "ValueError",
            &[
                "struct.unpack('<I', b'123')",
                "struct.unpack_from('<I', b'1234', 1)",
                "struct.unpack_from('<I', b'1234', -5)",
                "struct.unpack_from('B', b'1234', 4)",
                "struct.unpack_from('', b'1234', 5)",
                "struct.unpack_from('B', b'1234', 536870912)",
                "struct.unpack_from('B', b'1234', -536870912)",
            ],
        );
        #[cfg(feature = "big-integers")]
        raises(
            START,
            "ValueError",
            &[
                "struct.unpack_from('B', b'1234', 2147483647)",
                "struct.unpack_from('B', b'1234', -2147483647)",
            ],
        );
        #[cfg(feature = "big-integers")]
        raises(
            START,
            "Overflow",
            &["struct.unpack_from('B', b'1234', 1 << 80)"],
        );
    }

    #[cfg(feature = "extended-language")]
    #[test]
    fn pack_into() {
        let output = run(r"
import struct
b = bytearray(b'abcdefgh')
struct.pack_into('<H', b, 1, 0x3031)
struct.pack_into('<xB', b, -2, 65)
print(b)
struct.pack_into('4s', b, 1, b)
print(b)
")
        .unwrap();
        assert_eq!(
            output,
            "bytearray(b'a10def\\x00A')\nbytearray(b'aa10df\\x00A')\n"
        );
        raises(
            "import struct\nb = bytearray(4)",
            "ValueError",
            &[
                "struct.pack_into('<I', b, 1, 1)",
                "struct.pack_into('<I', b, -5, 1)",
                "struct.pack_into('B', b, 4, 1)",
                "struct.pack_into('B', b, 536870912, 1)",
                "struct.pack_into('B', b, -536870912, 1)",
                "struct.pack_into('2000000000x', b, 0)",
                "struct.pack_into('1073741823x1073741823x1073741823x1073741823x8x', b, 0)",
            ],
        );
        raises(
            START,
            "TypeError",
            &["struct.pack_into('B', b'1234', 0, 1)"],
        );
    }

    /// A method of the script could move the buffer while `struct` holds its address.
    #[cfg(feature = "extended-language")]
    #[test]
    fn no_method_of_the_script() {
        let start = "
import struct
b = bytearray(4)
class Number:
    def __int__(self):
        b.extend(bytes(1000))
        return 1
    __float__ = __int__
class Integer(int):
    pass
";
        raises(
            start,
            "TypeError",
            &[
                "struct.pack_into('B', b, 0, Number())",
                "struct.pack_into('B', b, Number(), 1)",
                "struct.unpack_from('B', b, Number())",
                "struct.pack('B', Number())",
                "struct.pack('B', Integer(1))",
            ],
        );
        #[cfg(feature = "float")]
        raises(start, "TypeError", &["struct.pack('<f', Number())"]);
        let output = run(&format!(
            "{start}try:\n    struct.pack_into('2B', b, 0, 7, Number())\nexcept TypeError:\n    print(len(b))"
        ))
        .unwrap();
        assert_eq!(output, "4\n");
    }

    /// `pack` of MicroPython fills with zeros and ignores values that are too many.
    #[test]
    fn number_of_values() {
        assert_eq!(
            run("import struct\nprint(struct.pack('<2B', 1), struct.pack('<B', 1, 2))").unwrap(),
            "b'\\x01\\x00' b'\\x01'\n"
        );
    }
}
