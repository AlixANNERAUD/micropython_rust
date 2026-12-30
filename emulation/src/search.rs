//! The binary search of the measurements.

/// The sizes are multiples of this.
const STEP: usize = 64;

/// The smallest size up to `end` with which `works` succeeds. A larger size must succeed too.
pub fn smallest(end: usize, mut works: impl FnMut(usize) -> bool) -> usize {
    assert!(works(end), "the largest size is too small");
    let (mut low, mut high) = (0, end / STEP);
    while low + 1 < high {
        let middle = (low + high) / 2;
        if works(middle * STEP) {
            high = middle;
        } else {
            low = middle;
        }
    }
    high * STEP
}
