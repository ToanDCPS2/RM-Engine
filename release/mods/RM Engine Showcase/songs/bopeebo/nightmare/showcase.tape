// RM Engine Showcase: Bopeebo
// Arrow (strumline) and HUD effects, one section at a time.
//
// A script in songs/<song>/<difficulty>/ runs in that song on that difficulty.
// Beats are the song's own: at 100 BPM a beat is 0.6 seconds, and beats(2) is
// however long two of them last.

let mut mode = "";      // which effect moves the arrows every frame

scripts.load("showcase_caption");

// All eight arrows: the player's lanes 0-3, then the opponent's.
fn arrows() {
    let mut out = [];
    for i in 0..4 { out.push(strum.player.lane(i)); }
    for i in 0..4 { out.push(strum.opponent.lane(i)); }
    out
}

// Tween every arrow back home (home_x and home_y are where it started).
fn settle(time) {
    for mut a in arrows() {
        tween.stop(a);
        tween.to(a, #{ x: a.home_x, y: a.home_y, angle: 0.0, alpha: 1.0 }, time, #{ ease: "quad_in_out" });
    }
}

// Lane swap: each arrow slides to the matching arrow on the other side (or
// back home). Only the arrows move; their notes come with them.
fn swap(swapped, time) {
    let all = arrows();
    for i in 0..8 {
        let mut a = all[i];
        let to = if swapped { all[(i + 4) % 8].home_x } else { a.home_x };
        // Both sides hop towards the middle of the screen, to different depths
        // so they pass each other (upwards in downscroll).
        let down = if strum.player.scroll == "down" { -1.0 } else { 1.0 };
        let hop = (if i < 4 { 70.0 } else { 170.0 }) * down;
        let wait = 0.04 * (i % 4);
        let half = song.seconds(time) / 2.0;
        tween.stop(a);
        a.angle = 0.0;
        tween.to(a, #{ x: to, angle: 360.0 }, time, #{ ease: "quad_in_out", delay: wait });
        tween.to(a, #{ y: a.home_y + hop }, half, #{ ease: "quad_out", delay: wait });
        tween.to(a, #{ y: a.home_y }, half, #{ ease: "quad_in", delay: wait + half });
    }
}

// Before the countdown, on the first try and on every retry.
on countdown {
    mode = "";
    strum.player.notes_follow = true;
    strum.opponent.notes_follow = true;
    // Drop the arrows in one at a time.
    let all = arrows();
    for i in 0..8 {
        let mut a = all[i];
        tween.stop(a);
        a.x = a.home_x;
        a.y = a.home_y - 120.0;
        a.alpha = 0.0;
        a.angle = -90.0;
        tween.to(a, #{ y: a.home_y, alpha: 1.0, angle: 0.0 }, 0.9, #{ ease: "elastic_out", delay: 0.12 * (i % 4) + 0.2 });
    }
    scripts.call("caption", "RM ENGINE SHOWCASE\nevery effect here is a Mixtape script\nsongs/bopeebo/nightmare/showcase.tape");
}

on beat(e) {
    let b = e.beat;

    // Say what's coming.
    if b == 12 { scripts.call("caption", "3D STAGE\nstages3d/abandoned-factory\nmodels by @alefrandev\n3D Boyfriend by samuel.lopes\n3D Dad by Guto.brazil.gameplays"); }
    if b == 28 { scripts.call("caption", "HUD BOP\non beat sets cam.hud.zoom and tweens its angle"); }
    if b == 60 { scripts.call("caption", "SINE WAVE\non update moves every arrow with math::sin"); }
    if b == 92 { scripts.call("caption", "LANE SWAP\nyour arrows and Dad's trade sides; the notes go with them"); }
    if b == 124 { scripts.call("caption", "SPIN\none arrow spins on each beat"); }
    if b == 156 { scripts.call("caption", "BOUNCE + FLASH\ncam.flash, cam.shake and arrow tweens"); }
    if b == 188 { scripts.call("caption", "ORBIT\narrows circle their home with sin and cos"); }

    // HUD bop: zoom the HUD in and tilt it, one side then the other.
    if b >= 32 && b < 64 {
        cam.hud.zoom = 1.08;
        tween.stop(cam.hud, ["angle"]);
        cam.hud.angle = if b % 2 == 0 { 2.5 } else { -2.5 };
        tween.to(cam.hud, #{ angle: 0.0 }, beats(1), #{ ease: "quad_out" });
    }
    if b == 64 { mode = "wave"; }
    if b == 92 {
        // Bring the arrows home before the swap starts.
        mode = "";
        settle(beats(2));
    }
    if b == 96 { swap(true, beats(2)); }
    if b == 124 { swap(false, beats(2)); }
    // Spin: lane by lane, a full turn per beat.
    if b >= 128 && b < 160 {
        let mut a = arrows()[b % 8];
        a.angle = 0.0;
        tween.to(a, #{ angle: 360.0 }, beats(0.9), #{ ease: "cube_out" });
    }
    // Bounce, with a flash on the drop.
    // A 3D stage's own cameras are aimed with cam.focus, by name. (Locked, so
    // the chart's camera events leave them be.)
    if b == 160 { cam.lock(true); cam.focus("gallery", #{ time: 0 }); }
    if b == 176 { cam.focus("overhead", #{ beats: 2, ease: "quad_in_out" }); }
    if b == 160 || b == 176 {
        cam.flash(#{ color: "white", time: 0.6 });
        cam.shake(0.008, 0.3);
    }
    if b >= 160 && b < 192 {
        let all = arrows();
        for i in 0..8 {
            let mut a = all[i];
            tween.stop(a, ["y", "angle"]);
            a.y = a.home_y - 28.0;
            a.angle = if (i + b) % 2 == 0 { 12.0 } else { -12.0 };
            tween.to(a, #{ y: a.home_y, angle: 0.0 }, beats(0.8), #{ ease: "bounce_out" });
        }
        cam.hud.zoom = 1.04;
    }
    if b == 192 { mode = "orbit"; cam.lock(false); cam.focus("player", #{ beats: 2, ease: "quad_in_out" }); }
    if b == 224 {
        mode = "";
        settle(beats(2));
        scripts.call("caption", "NEXT: FRESH\nshaders, sprites and text");
    }
}

// Every frame. song.beat_time is the position in beats, with fractions.
on update {
    if mode == "" { return; }
    let beat = song.beat_time;
    let all = arrows();
    for i in 0..8 {
        let mut a = all[i];
        let lane = (i % 4).to_float();
        if mode == "wave" {
            a.x = a.home_x + math::sin(beat * math::PI * 0.25 + lane) * 10.0;
            a.y = a.home_y + math::sin(beat * math::PI * 0.5 + lane * 0.8) * 26.0;
        } else {
            let turn = (beat + lane) * math::PI * 0.5;
            a.x = a.home_x + math::cos(turn) * 34.0;
            a.y = a.home_y + math::sin(turn) * 34.0;
        }
    }
}
