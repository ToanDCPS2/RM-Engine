//! Freeplay's backing card (`FreeplayState.backingCard`): the character's
//! `BackingCard` script (`assets/scripts/players/backcards/*.tape`, or a mod's)
//! run by the script runtime, its sprites kept in a world of their own and
//! drawn behind the DJ. The `BackingCard` class it extends is in
//! `backing_card.tape`.

use funkin_script::Value;

use crate::assets::Assets;
use crate::audio::Audio;
use crate::gfx::{Color, Gfx};
use crate::scripting::Scripts;
use crate::world::World;

pub struct BackingCard {
    scripts: Scripts,
    world: World,
    card: Value,
    /// `exitMovers` / `exitMoversCharSel` (the card's entries).
    movers: Option<Value>,
    movers_char_sel: Option<Value>,
    /// `instance.angleMaskShader`: the backing image's tint once the card takes it over.
    angle_mask: Option<Value>,
    /// The screen behind the card, as a sprite its scripts colour.
    backing: Option<usize>,
    tinted: bool,
}

fn int_color(v: i64) -> Color {
    let v = v as u32;
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0]
}

impl BackingCard {
    /// `FreeplayState.create`: make the card, `onCreate` it and hand it the exit movers.
    pub fn load(gfx: &mut Gfx, assets: &Assets, audio: &Audio, character: &str, from_char_select: bool) -> Option<Self> {
        let mut world = World::empty();
        let (mut scripts, card) = Scripts::load_card(gfx, assets, audio, &mut world, character);
        let card = card?;
        // `backingCard.instance = this`.
        let instance = scripts.new_instance(Some(&mut *gfx), Some(&mut world), audio, "FreeplayCardInstance", vec![]);
        let angle_mask = match &instance {
            Some(Value::Instance(i)) => i.fields.borrow().get("angleMaskShader").cloned(),
            _ => None,
        };
        let backing = match &instance {
            Some(Value::Instance(i)) => i.fields.borrow().get("backingImage").and_then(Scripts::prop_of),
            _ => None,
        };
        if let (Value::Instance(c), Some(inst)) = (&card, instance) {
            c.fields.borrow_mut().insert("instance".into(), inst);
        }
        let movers = scripts.new_instance(Some(&mut *gfx), Some(&mut world), audio, "ExitMoverData", vec![]);
        let movers_char_sel = scripts.new_instance(Some(&mut *gfx), Some(&mut world), audio, "ExitMoverData", vec![]);
        scripts.start_card(gfx, &mut world, audio, character, &card, [movers.clone(), movers_char_sel.clone()]);
        scripts.card_create(gfx, &mut world, audio, &card);
        let mut s = Self { scripts, world, card, movers, movers_char_sel, angle_mask, backing, tinted: false };
        if from_char_select {
            s.call(audio, "skipIntroTween");
            // `enterFromCharSel`: everything drops back in from where it went.
            if let Some(m) = s.movers_char_sel.clone() {
                s.scripts.call_in(None, Some(&mut s.world), audio, &m, "fromCharSel", vec![]);
            }
        }
        Some(s)
    }

    fn call(&mut self, audio: &Audio, method: &str) {
        let card = self.card.clone();
        let event = match method {
            "introDone" => "card_intro",
            "confirm" => "card_confirm",
            "disappear" => "card_close",
            "enterCharSel" => "card_char_select",
            _ => {
                self.scripts.call_in(None, Some(&mut self.world), audio, &card, method, vec![]);
                return;
            }
        };
        self.scripts.card_event(None, Some(&mut self.world), audio, event, |s, g, w| s.call_in(g, w, audio, &card, method, vec![]));
    }

    /// The menu music's tempo and step, for the card's scripts.
    pub fn set_clock(&mut self, bpm: f64, step: i64) {
        self.scripts.state.bpm = bpm;
        self.scripts.state.step = step;
        self.scripts.state.beat = step.div_euclid(4);
    }

    /// The DJ's intro finished.
    pub fn intro_done(&mut self, audio: &Audio) {
        self.call(audio, "introDone");
    }

    /// A song was picked: from here the card tints the backing image.
    pub fn confirm(&mut self, audio: &Audio) {
        self.tinted = true;
        self.call(audio, "confirm");
    }

    /// Leaving freeplay: `disappear()`, then the exit movers slide off.
    pub fn exit(&mut self, audio: &Audio) {
        self.call(audio, "disappear");
        if let Some(m) = self.movers.clone() {
            self.scripts.call_in(None, Some(&mut self.world), audio, &m, "exit", vec![]);
        }
    }

    /// Going to character select: everything rises out, and `enterCharSel()`.
    pub fn to_char_select(&mut self, audio: &Audio) {
        if let Some(m) = self.movers_char_sel.clone() {
            self.scripts.call_in(None, Some(&mut self.world), audio, &m, "toCharSel", vec![]);
        }
        self.call(audio, "enterCharSel");
    }

    /// A script event `FreeplayState.dispatchEvent` sends (`onCapsuleSelected`, `onBeatHit`, ...).
    pub fn event(&mut self, audio: &Audio, name: &str, ev: Value) {
        // `FreeplayState.beatHit`: the card's own, before the event.
        if name == "onBeatHit" {
            self.call(audio, "beatHit");
        }
        self.scripts.dispatch_in(None, Some(&mut self.world), audio, name, ev);
    }

    /// One frame: the card's `update(elapsed)`, its tweens and sprites.
    pub fn update(&mut self, audio: &Audio, dt: f32) {
        for a in &mut self.world.props {
            a.update(dt);
        }
        self.scripts.tick_in(None, Some(&mut self.world), audio, dt as f64);
        let card = self.card.clone();
        self.scripts.call_in(None, Some(&mut self.world), audio, &card, "update", vec![Value::Float(dt as f64)]);
        self.scripts.dispatch_in(None, Some(&mut self.world), audio, "onUpdate", Scripts::object(vec![("elapsed", Value::Float(dt as f64))]));
    }

    /// The backing image's tint (`angleMaskShader.extraColor`) once the card took it over.
    pub fn backing_tint(&self) -> Option<Color> {
        if !self.tinted {
            return None;
        }
        // (A plain script colours the picture itself.)
        if self.scripts.has_plain() {
            return self.backing.map(|i| self.world.props[i].color);
        }
        self.angle_mask.as_ref()?.field("extraColor").map(|v| int_color(v.i()))
    }

    pub fn draw(&self, gfx: &mut Gfx) {
        self.scripts.draw_group(gfx, &self.world, &self.card);
    }
}
