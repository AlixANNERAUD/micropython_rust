//! Tests of the safe API, one module for each topic.

#[cfg(feature = "asyncio")]
mod asyncio;
#[cfg(all(feature = "asyncio", feature = "socket"))]
mod asyncio_streams;
#[cfg(feature = "bytecode")]
mod bytecode;
mod class;
mod classes;
mod common;
mod compiler;
mod conversions;
#[cfg(unix)]
mod coroutines;
#[cfg(any(
    feature = "struct",
    feature = "collections",
    feature = "array",
    feature = "binascii",
    feature = "hashlib",
    feature = "heapq",
    feature = "extended-language"
))]
mod data;
#[cfg(feature = "environment")]
mod environment;
mod errors;
#[cfg(feature = "import")]
mod files;
mod handles;
mod host;
#[cfg(feature = "interactive")]
mod interactive;
mod interrupt;
#[cfg(feature = "extended-language")]
mod language;
mod lifecycle;
mod memory;
mod memory_place;
#[cfg(feature = "extended-methods")]
mod methods;
#[cfg(feature = "dynamic-modules")]
mod module_source;
mod modules;
#[cfg(feature = "files")]
mod open;
#[cfg(feature = "files")]
mod os;
#[cfg(unix)]
mod panics;
mod printing;
#[cfg(feature = "random")]
mod random;
mod recursion;
#[cfg(feature = "re")]
mod regular_expressions;
#[cfg(feature = "socket")]
mod socket_safety;
#[cfg(feature = "socket")]
mod socket_server;
#[cfg(feature = "socket")]
mod sockets;
mod stop;
mod threads;
