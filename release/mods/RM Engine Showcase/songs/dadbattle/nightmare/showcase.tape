// RM Engine Showcase: Dadbattle
// The full modchart. Arrows move every frame and their notes follow them,
// single notes get their own angle and alpha, and Fresh's camera shader kicks
// the stage on every beat (harder as the song goes) and comes back on the HUD
// for the finale.
//
// Sections are counted in beats (190 BPM, so 16 beats is about 5 seconds).

scripts.load("showcase_caption");

// Two copies of the same shader, so the stage and the HUD have their own levels.
let mut world_fx = shader.load("showcase");
let mut hud_fx = shader.load("showcase");

// The stage's levels: kicks fade out, the others ease to a target.
let mut chroma = 0.0;
let mut pixel = 0.0;
let mut invert = 0.0;
let mut wave = 0.0;
let mut wave_to = 0.0;
let mut gray = 0.0;
let mut gray_to = 0.0;
let mut scan = 0.0;
let mut scan_to = 0.0;
let mut hue = 0.0;
// The HUD's.
let mut hud_chroma = 0.0;
let mut hud_wave = 0.0;
let mut hud_hue = 0.0;
let mut seconds = 0.0;

// Where each arrow rests now: player lanes 0-3, then the opponent's. Sections
// move these; on update's motion and settle() work around them.
let mut base = [];
// What moves the arrows and notes. Several can be on at once.
let mut drunk = 0.0;    // arrows sway left and right, lane by lane
let mut tipsy = 0.0;    // arrows bob up and down
let mut ring = 0.0;     // player arrows circle the middle of the screen
let mut sudden = false; // notes fade in only near the arrows
let mut roll = false;   // notes spin as they come in
let mut sway = 0.0;     // the stage rocks

let ARROW = 112.0;    // how wide an arrow is

fn arrows() {
    let mut out = [];
    for i in 0..4 { out.push(strum.player.lane(i)); }
    for i in 0..4 { out.push(strum.opponent.lane(i)); }
    out
}

// Put every arrow's resting spot back home.
fn base_home() {
    base = [];
    for a in arrows() { base.push([a.home_x, a.home_y]); }
}

// Tween every arrow to its resting spot.
fn settle(time) {
    let all = arrows();
    for i in 0..8 {
        let mut a = all[i];
        tween.stop(a);
        a.scale_x = 1.0;
        a.scale_y = 1.0;
        tween.to(a, #{ x: base[i][0], y: base[i][1], alpha: 1.0, angle: 0.0 }, time, #{ ease: "quad_in_out" });
    }
}

// Before the countdown, on the first try and on every retry.
on countdown {
    chroma = 0.0;
    pixel = 0.0;
    invert = 0.0;
    wave = 0.0;
    wave_to = 0.0;
    gray = 0.0;
    gray_to = 0.0;
    scan = 0.0;
    scan_to = 0.0;
    hue = 0.0;
    hud_chroma = 0.0;
    hud_wave = 0.0;
    hud_hue = 0.0;
    drunk = 0.0;
    tipsy = 0.0;
    ring = 0.0;
    sudden = false;
    roll = false;
    sway = 0.0;
    base_home();
    cam.world.shaders = [world_fx];
    cam.world.angle = 0.0;
    cam.hud.shaders = [];
    cam.hud.angle = 0.0;
    strum.opponent.alpha = 1.0;
    strum.player.notes_follow = true;
    strum.opponent.notes_follow = true;
    // Arrows spin in from nothing.
    let all = arrows();
    for i in 0..8 {
        let mut a = all[i];
        tween.stop(a);
        a.x = a.home_x;
        a.y = a.home_y;
        a.alpha = 0.0;
        a.angle = 360.0;
        a.scale_x = 0.1;
        a.scale_y = 0.1;
        tween.to(a, #{ alpha: 1.0, angle: 0.0 }, 0.8, #{ ease: "cube_out", delay: 0.08 * i });
        tween.to(a, #{ scale_x: 1.0, scale_y: 1.0 }, 0.8, #{ ease: "back_out", delay: 0.08 * i });
    }
    scripts.call("caption", "DADBATTLE\nthe full modchart\nsongs/dadbattle/nightmare/showcase.tape");
}

on beat(e) {
    let b = e.beat;

    // The stage's shader on the beat. It builds up through the song: the kick
    // on each beat grows, bars get a harder hit, phrases a pixel crunch, and
    // the beat before each 32-beat section flashes inverted.
    if b >= 0 && b < 400 {
        let build = (b.to_float() / 300.0).min(1.0);
        chroma = 2.0 + 6.0 * build;
        if b % 4 == 0 { chroma += 5.0; }
        if b % 16 == 0 && b > 0 { pixel = 6.0 + 8.0 * build; }
        if b % 32 == 31 { invert = 0.9; }
        if b % 8 == 0 { hue += 0.03 * build; }
    }
    // Each section gets its own look too.
    if b == 128 { wave_to = 0.45; }
    if b == 160 { wave_to = 0.0; gray_to = 0.75; }
    if b == 192 { gray_to = 0.0; }
    if b == 272 { scan_to = 0.7; }
    if b == 352 { scan_to = 0.0; }
    if b == 368 { wave_to = 0.25; }
    if b == 400 { wave_to = 0.0; hue = 0.0; }

    if b == 0 { drunk = 1.0; }
    if b == 12 { scripts.call("caption", "DRUNK\narrows sway lane by lane; notes follow them"); }
    if b == 32 {
        tipsy = 1.0;
        sway = 1.0;
        scripts.call("caption", "TIPSY + CAMERA ROLL\ncam.world.angle rocks with the beat");
    }
    if b == 64 {
        drunk = 0.0;
        tipsy = 0.0;
        sway = 0.0;
        scripts.call("caption", "CENTRE STAGE\nthe opponent fades out, you slide to the middle");
        // The player's four arrows, centred, keeping their spacing.
        let gap = strum.player.lane(1).home_x - strum.player.lane(0).home_x;
        for i in 0..4 { base[i] = [640.0 - gap * 2.0 + gap * i, base[i][1]]; }
        settle(beats(3));
        // The strumline's own alpha fades its arrows, notes, trails and splashes.
        tween.stop(strum.opponent);
        tween.to(strum.opponent, #{ alpha: 0.0 }, beats(2), #{ ease: "quad_out", delay: beats(0.5) });
    }
    if b == 96 {
        scripts.call("caption", "SPLIT\neach lane gets its own spot across the screen");
        for i in 0..4 {
            let mut a = strum.player.lane(i);
            base[i] = [1280.0 * (0.14 + 0.24 * i) - ARROW / 2.0, a.home_y];
            tween.stop(a, ["x"]);
            tween.to(a, #{ x: base[i][0] }, beats(2), #{ ease: "back_out", delay: beats(0.25 * i) });
        }
    }
    if b == 128 {
        scripts.call("caption", "RING + ROLL\narrows circle the middle; each note spins its own way");
        tween.number(0.0, 1.0, beats(4), |v| { ring = v; }, #{ ease: "quad_in_out" });
        roll = true;
    }
    if b == 160 {
        scripts.call("caption", "SUDDEN\nnotes fade in late: each note's own alpha in on update");
        roll = false;
        sudden = true;
        base_home();
        tween.number(1.0, 0.0, beats(4), |v| { ring = v; }, #{ ease: "quad_in_out", done: || settle(beats(1)) });
        tween.stop(strum.opponent);
        tween.to(strum.opponent, #{ alpha: 1.0 }, beats(4), #{ ease: "quad_in_out" });
    }
    if b == 192 {
        sudden = false;
        scripts.call("caption", "BARREL ROLL\na tween on cam.hud.angle");
        cam.hud.angle = 0.0;
        tween.to(cam.hud, #{ angle: 360.0 }, beats(4), #{ ease: "cube_in_out", done: || { cam.hud.angle = 0.0; } });
    }
    if b == 200 { scripts.call("caption", "ZIGZAG\narrows hop sideways on every beat"); }
    if b >= 200 && b < 240 {
        let all = arrows();
        for i in 0..8 {
            let mut a = all[i];
            let side = if (i + b) % 2 == 0 { 36.0 } else { -36.0 };
            tween.stop(a, ["x"]);
            tween.to(a, #{ x: base[i][0] + side }, beats(0.6), #{ ease: "elastic_out" });
        }
    }
    if b == 240 {
        settle(beats(1));
        cam.hud.shaders = [hud_fx];
        scripts.call("caption", "SHADERS ON THE HUD\ncam.hud.shaders with the same showcase.frag");
    }
    if b >= 240 && b < 272 { hud_chroma = if b % 4 == 0 { 10.0 } else { 4.0 }; }
    if b == 252 { hud_wave = 0.35; }
    if b == 272 {
        hud_wave = 0.0;
        scripts.call("caption", "BEAT SLAM\nzoom, scale and flash on every beat");
    }
    if b >= 272 && b < 352 {
        cam.hud.zoom = 1.08;
        for mut a in arrows() {
            tween.stop(a, ["scale_x", "scale_y"]);
            a.scale_x = 1.2;
            a.scale_y = 1.2;
            tween.to(a, #{ scale_x: 1.0, scale_y: 1.0 }, beats(0.8), #{ ease: "quad_out" });
        }
        if b % 16 == 0 { cam.flash(#{ color: "#88ffffff", time: beats(2) }); }
        if b % 4 == 0 { hud_chroma = 8.0; }
    }
    if b == 352 {
        scripts.call("caption", "SWAP + SPIN\nthe strumlines trade places, every arrow spins");
        // Each arrow rests on the matching arrow's spot on the other side.
        let all = arrows();
        for i in 0..8 { base[i] = [all[(i + 4) % 8].home_x, all[i].home_y]; }
        settle(beats(2));
    }
    if b >= 352 && b < 368 {
        for mut a in arrows() {
            tween.stop(a, ["angle"]);
            a.angle = 0.0;
            tween.to(a, #{ angle: 360.0 }, beats(0.9), #{ ease: "cube_out" });
        }
    }
    if b == 368 {
        base_home();
        settle(beats(2));
        drunk = 1.0;
        tipsy = 1.0;
        sway = 1.0;
        hud_wave = 0.25;
        scripts.call("caption", "EVERYTHING\ndrunk, tipsy, camera roll, chroma and hue");
    }
    if b >= 368 && b < 400 {
        hud_chroma = 9.0;
        hud_hue += 0.08;
    }
    if b == 400 {
        cam.hud.shaders = [];
        drunk = 0.0;
        tipsy = 0.0;
        sway = 0.0;
        hud_wave = 0.0;
        settle(beats(4));
        cam.flash(#{ color: "white", time: 1.0 });
        scripts.call("caption", "THANKS FOR PLAYING\nmake your own: copy these scripts into your mod");
    }
}

on update(e) {
    if base.len() < 8 { return; }
    let dt = e.dt;
    let beat = song.beat_time;
    seconds += dt;

    // Arrow motion, around the resting spots.
    if drunk > 0.0 || tipsy > 0.0 || ring > 0.0 {
        let all = arrows();
        for i in 0..8 {
            let mut a = all[i];
            let lane = (i % 4).to_float();
            let mut x = base[i][0];
            let mut y = base[i][1];
            if i < 4 && ring > 0.0 {
                // Each lane a quarter turn apart, one lap every 8 beats.
                let turn = (beat / 8.0 + lane / 4.0) * math::TAU;
                x = mix(x, 640.0 + math::cos(turn) * 170.0 - ARROW / 2.0, ring);
                y = mix(y, 302.0 + math::sin(turn) * 110.0 - ARROW / 2.0, ring);
            }
            a.x = x + math::sin(beat * math::PI * 0.5 + lane * 1.1) * 32.0 * drunk;
            a.y = y + math::cos(beat * math::PI + lane * 0.9) * 18.0 * tipsy;
        }
    }

    // Single notes (and hold trails): their own angle and alpha.
    if roll || sudden {
        for n in strum.notes() {
            let line = if n.player { strum.player } else { strum.opponent };
            let mut drawn = n.sprite;
            let far = (drawn.y - line.lane(n.lane % 4).y).abs();
            if roll && !n.is_trail { drawn.angle = far * (if n.lane % 2 == 0 { 0.8 } else { -0.8 }); }
            if sudden { drawn.alpha = ((520.0 - far) / 220.0).clamp(0.0, 1.0); }
        }
    }
    cam.world.angle = math::sin(beat * math::PI * 0.5) * 4.0 * sway;

    let k = (dt * 5.0).min(1.0);
    chroma = (chroma - dt * 28.0).max(0.0);
    pixel = (pixel - dt * 40.0).max(0.0);
    invert = (invert - dt * 4.0).max(0.0);
    wave += (wave_to - wave) * k;
    gray += (gray_to - gray) * k;
    scan += (scan_to - scan) * k;
    world_fx.uTime = seconds;
    world_fx.uChroma = chroma;
    world_fx.uPixel = pixel;
    world_fx.uInvert = invert;
    world_fx.uWave = wave;
    world_fx.uGray = gray;
    world_fx.uScan = scan;
    world_fx.uHue = hue;

    hud_chroma = (hud_chroma - dt * 30.0).max(0.0);
    hud_fx.uTime = seconds;
    hud_fx.uChroma = hud_chroma;
    hud_fx.uWave = hud_wave;
    hud_fx.uHue = hud_hue;
}
