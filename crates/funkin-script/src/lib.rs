//! The script runtime: the object model (Polymod-style script classes,
//! instances, values) that Mixtape (`.tape`) classes run on, and the [`Host`]
//! API the engine serves them through. A class's methods are Mixtape
//! functions, called straight on Mixtape's VM. There is no HScript here:
//! `.hxc` files are translated to Mixtape by `hx2tape` (on the game's files
//! at setup, and when a V-Slice mod is converted into an RM Engine mod).
//!
//! The engine provides a [`Host`] that resolves the Haxe classes and objects
//! scripts use (`FlxG`, `PlayState.instance`, a stage's props, ...).

mod builtins;
pub mod interp;
pub mod tape;
pub mod value;

use std::rc::Rc;

pub use builtins::random;
pub use tape::{running_files, ModuleScript};
pub use interp::{FieldInfo, Instance, Interp, ScriptClass};
pub use value::{HostRef, Value};

/// The engine side: everything a script reaches that isn't script code.
///
/// `get` and `call` return `Ok(None)` for a name the object doesn't have,
/// so the interpreter can fall back (or report it); `Err` is a real failure.
pub trait Host {
    /// A global or imported class (`FlxG`, `Paths`, `PlayState`, `FlxTween`, ...).
    /// `path` is the full import path when the file imported it.
    fn global(&mut self, interp: &mut Interp, name: &str, path: Option<&str>) -> Option<Value>;
    fn get(&mut self, interp: &mut Interp, obj: HostRef, field: &str) -> Result<Option<Value>, String>;
    /// Returns false if the object has no such (settable) field.
    fn set(&mut self, interp: &mut Interp, obj: HostRef, field: &str, v: Value) -> Result<bool, String>;
    fn call(&mut self, interp: &mut Interp, obj: HostRef, method: &str, args: Vec<Value>) -> Result<Option<Value>, String>;
    /// `new T(args)` for an engine class.
    fn construct(&mut self, interp: &mut Interp, class: &str, args: Vec<Value>) -> Result<Value, String>;
    /// `super(args)` in a script class whose nearest engine ancestor is `base`:
    /// make the engine object behind `this` (or return null if there is none).
    fn construct_base(&mut self, interp: &mut Interp, base: &str, this: &Rc<Instance>, args: Vec<Value>) -> Result<Value, String>;
    /// The items of an iterable engine object (a group's members).
    fn iterate(&mut self, _interp: &mut Interp, _obj: HostRef) -> Option<Vec<Value>> {
        None
    }
    /// `v is T` for engine objects (and script instances' engine bases).
    fn is_type(&mut self, _interp: &mut Interp, _v: &Value, _ty: &str) -> bool {
        false
    }
    /// The class name of an engine class value (for `Std.isOfType(x, FlxSprite)`).
    fn type_name(&mut self, _interp: &mut Interp, _v: &Value) -> Option<String> {
        None
    }
    /// Calling an engine value as a function (`stub()`); `None` means it isn't callable.
    fn call_self(&mut self, _interp: &mut Interp, _obj: HostRef, _args: Vec<Value>) -> Result<Option<Value>, String> {
        Ok(None)
    }
    /// An inert stand-in for an unbound engine API: it acts as null in arithmetic.
    fn is_stub(&self, _obj: HostRef) -> bool {
        false
    }
    /// For error messages.
    fn describe(&self, obj: HostRef) -> String {
        format!("engine object {}:{}", obj.kind, obj.id)
    }
}

/// A host with no engine behind it (pure-script tests, tools).
pub struct NoHost;

impl Host for NoHost {
    fn global(&mut self, _: &mut Interp, _: &str, _: Option<&str>) -> Option<Value> {
        None
    }
    fn get(&mut self, _: &mut Interp, _: HostRef, _: &str) -> Result<Option<Value>, String> {
        Ok(None)
    }
    fn set(&mut self, _: &mut Interp, _: HostRef, _: &str, _: Value) -> Result<bool, String> {
        Ok(false)
    }
    fn call(&mut self, _: &mut Interp, _: HostRef, _: &str, _: Vec<Value>) -> Result<Option<Value>, String> {
        Ok(None)
    }
    fn construct(&mut self, _: &mut Interp, class: &str, _: Vec<Value>) -> Result<Value, String> {
        Err(format!("unknown class {class}"))
    }
    fn construct_base(&mut self, _: &mut Interp, _: &str, _: &Rc<Instance>, _: Vec<Value>) -> Result<Value, String> {
        Ok(Value::Null)
    }
}
