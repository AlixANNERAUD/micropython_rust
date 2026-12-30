//! Start, stop and small heaps.

use std::mem::MaybeUninit;

use micropython_sys::*;

use crate::common::*;

#[test]
fn starts_again() {
    let _lock = lock();
    let mut heap = vec![MaybeUninit::uninit(); 64 * 1024];
    for _ in 0..3 {
        assert_eq!(start(&mut heap), OK);
        let mut host = Host::default();
        run(&mut host, STACK_LIMIT, || {
            assert!(global("value").is_none());
            execute("value = [1, 2]\nprint(value)").unwrap();
        });
        // A second program sees the state of the first one.
        run(&mut host, STACK_LIMIT, || {
            execute("print(len(value))").unwrap();
        });
        assert_eq!(host.output, "[1, 2]\n2\n");
        stop();
    }
}

const SCRIPT: &str = "
class Counter:
    def __init__(self):
        self.items = []
    def add(self, item):
        self.items.append(item)
        return sum(self.items)

counter = Counter()
for number in range(40):
    total = counter.add(number)
print('total', total, {'key': (1, 2)})
";

/// Each heap size gives a result or `MEMORY`, never a crash, and the interpreter works after it.
#[test]
fn small_heaps() {
    let _lock = lock();
    let (mut started, mut completed) = (0, 0);
    // A guard at both ends finds a write outside the heap.
    let mut memory = vec![MaybeUninit::new(0xA5u8); 16 * 1024 + 64];
    for size in (0..=16 * 1024).step_by(24) {
        // The addresses have different alignments.
        let first = 16 + size / 24 % 16;
        let status = start(&mut memory[first..first + size]);
        assert!(matches!(status, OK | MEMORY), "{status}");
        if status == OK {
            started += 1;
            let mut host = Host::default();
            let status = run(&mut host, STACK_LIMIT, || {
                let status = execute(SCRIPT).err().map_or(OK, |failure| failure.status);
                // Also after a failure.
                if let Err(failure) = evaluate("1 + 1") {
                    assert_eq!(failure.status, MEMORY);
                }
                status
            });
            match status {
                OK => {
                    completed += 1;
                    assert!(host.output.starts_with("total 780 "));
                }
                status => assert_eq!(status, MEMORY),
            }
        }
        stop();
        // SAFETY: The test initialised this memory, and MicroPython writes only bytes.
        let is_guard = |byte: &MaybeUninit<u8>| unsafe { byte.assume_init() } == 0xA5;
        assert!(memory[..first].iter().all(is_guard));
        assert!(memory[first + size..].iter().all(is_guard));
        memory.fill(MaybeUninit::new(0xA5));
    }
    assert!(started > completed && completed > 0);
}

/// The stack limit is smaller than the margin.
#[test]
fn small_stack() {
    let _lock = lock();
    let mut heap = vec![MaybeUninit::uninit(); 64 * 1024];
    assert_eq!(start(&mut heap), OK);
    run(&mut Host::default(), 16, || {
        assert_eq!(execute("1").unwrap_err().status, STACK);
    });
    stop();
}
