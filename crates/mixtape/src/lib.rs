//! **Mixtape** (`.tape`): RM Engine's own scripting language.
//!
//! Rust-like syntax (`fn`, `let mut`, `struct`, `enum`, `impl`, `match`,
//! closures) with dynamic values, compiled to bytecode and run on a small
//! stack machine. Errors are written for beginners: what went wrong, where,
//! and what to do about it.
//!
//! ```
//! use mixtape::{Vm, NoHost, Value};
//! let mut vm = Vm::new();
//! let script = vm.load(&mut NoHost, "song.tape", "fn double(x) { x * 2 }").unwrap();
//! let r = vm.call(&mut NoHost, script, "double", &[Value::Int(21)]).unwrap();
//! assert!(r.unwrap().equals(&Value::Int(42)));
//! ```
//!
//! The engine talks to scripts through a [`Host`]: engine objects are
//! [`HostRef`] handles that scripts read, change and call like any value.

pub mod ast;
mod builtins;
pub mod compiler;
pub mod error;
pub mod lexer;
pub mod textpat;
pub mod parser;
pub mod value;
pub mod vm;

pub use builtins::{list_method, next_random, seed_random};
pub use error::{Error, Span};
pub use value::{HostRef, Map, MapKey, Value};
pub use vm::{Ctx, Host, NoHost, ScriptId, Vm};

#[cfg(test)]
mod tests;
