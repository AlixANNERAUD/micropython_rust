#![no_std]
#![no_main]

mod platform;

use platform::println;

fn program() -> i32 {
    println!("start");
    0
}
