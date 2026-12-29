//! 3D stages: the RM Engine's own, separate from the 2D ones. A stage is a
//! folder `stages3d/<id>/` with `stage3d.json` ([`format`]) and the models it
//! uses. Blender's glTF files are read by [`model`], [`scene`] shows them with
//! the song's 2D characters as cutouts, and [`editor`] makes them. A spot can
//! show a 3D character instead (`characters3d/<id>/`, [`character`]), made in
//! [`char_editor`].
//!
//! Songs only play on one when a 3D stage's `songs` names them, or their
//! stage is written `3d:<id>`; everything else never comes near this code.


pub mod char_editor;
pub mod character;
pub mod editor;
pub mod format;
pub mod math;
pub mod model;
mod rows;
pub mod scene;
pub mod shapes;
mod view;

/// The 3D editor that's open. The game runs either the same way.
pub enum Editor3d {
    Stage(Box<editor::Stage3dEditor>),
    Character(Box<char_editor::Char3dEditor>),
}

macro_rules! either {
    ($s:expr, $e:ident => $x:expr) => {
        match $s {
            Editor3d::Stage($e) => $x,
            Editor3d::Character($e) => $x,
        }
    };
}

impl Editor3d {
    pub fn frame(&mut self, dt: f32, gfx: &mut crate::gfx::Gfx, assets: &crate::assets::Assets, audio: &crate::audio::Audio) -> Option<editor::Outcome> {
        either!(self, e => e.frame(dt, gfx, assets, audio))
    }
    pub fn window_title(&self) -> String {
        either!(self, e => e.window_title())
    }
    pub fn cursor_icon(&self) -> winit::window::CursorIcon {
        either!(self, e => e.cursor_icon())
    }
    pub fn on_key(&mut self, code: winit::keyboard::KeyCode, pressed: bool, repeat: bool, text: Option<&str>) {
        either!(self, e => e.on_key(code, pressed, repeat, text))
    }
    pub fn on_mouse_move(&mut self, x: f32, y: f32) {
        either!(self, e => e.on_mouse_move(x, y))
    }
    pub fn on_mouse_button(&mut self, b: usize, pressed: bool) {
        either!(self, e => e.on_mouse_button(b, pressed))
    }
    pub fn on_wheel(&mut self, notches: f32) {
        either!(self, e => e.on_wheel(notches))
    }
    pub fn on_file_drop(&mut self, p: std::path::PathBuf) {
        either!(self, e => e.on_file_drop(p))
    }
    pub fn focus_lost(&mut self) {
        either!(self, e => e.focus_lost())
    }
    pub fn resume(&mut self) {
        either!(self, e => e.resume())
    }
    pub fn close(&mut self, gfx: &mut crate::gfx::Gfx, audio: &crate::audio::Audio) {
        either!(self, e => e.close(gfx, audio))
    }
}
