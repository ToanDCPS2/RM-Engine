// RM Engine Showcase: Fresh
// Shaders, sprites and text: a camera shader whose uniforms change every frame,
// a pool of particle sprites fired from note hits, big words on the beat and
// character tints.

// Lane colours: left, down, up, right.
let COLORS = ["#c24b99", "#00ffff", "#12fa05", "#f9393f"];
let WORDS = ["MIXTAPE", "SCRIPTS", "RUN", "THIS", "WHOLE", "SONG", "IN", "RM", "ENGINE"];

scripts.load("showcase_caption");

// shared/shaders/showcase.frag. Its uniforms are fields: fx.uChroma = 14.0.
let mut fx = shader.load("showcase");

// Each effect's level now, and the level it eases towards.
let mut chroma = 0.0;
let mut wave = 0.0;
let mut wave_to = 0.0;
let mut scan = 0.0;
let mut scan_to = 0.0;
let mut hue = 0.0;
let mut hue_spin = false;
let mut invert = 0.0;
let mut gray = 0.0;
let mut pixel = 0.0;
let mut seconds = 0.0;

// Particles on the HUD, used one after another.
let mut particles_on = false;
let mut particles = [];
let mut next = 0;
for i in 0..48 {
    let mut p = sprite.solid(20, 20, "white");
    p.alpha = 0.0;
    hud.add(p);
    particles.push(p);
}

// Big words in the middle of the screen.
let mut word = text.new("", #{ x: 0, y: 290, width: 1280, size: 110, font: "vcr", align: "center", outline: 6 });
word.outline_color = "black";
word.alpha = 0.0;
hud.add(word);

// Before the countdown, on the first try and on every retry.
on countdown {
    chroma = 0.0;
    wave = 0.0;
    wave_to = 0.0;
    scan = 0.0;
    scan_to = 0.0;
    hue = 0.0;
    hue_spin = false;
    invert = 0.0;
    gray = 0.0;
    pixel = 0.0;
    particles_on = false;
    opponent.color = "white";
    cam.world.shaders = [fx];
    scripts.call("caption", "FRESH\nshaders, sprites and text\nsongs/fresh/nightmare/showcase.tape");
}

on beat(e) {
    let b = e.beat;

    if b == 8 { scripts.call("caption", "CHROMATIC PULSE\nshared/shaders/showcase.frag, uChroma set on every beat"); }
    if (b >= 0 && b < 16) || (b >= 112 && b < 128) { chroma = 14.0; }
    if b == 16 {
        scan_to = 1.0;
        scripts.call("caption", "CRT\nscanlines and a vignette from the same shader");
    }
    if b == 32 {
        scan_to = 0.0;
        wave_to = 1.0;
        scripts.call("caption", "WAVY\nuWave bends the picture with sin and cos");
    }
    if b == 48 {
        wave_to = 0.0;
        particles_on = true;
        scripts.call("caption", "PARTICLES\non note_hit fires sprites from the arrow that hit");
    }
    if b == 64 { scripts.call("caption", "TEXT\na text object that pops on each beat"); }
    if b >= 64 && b < 80 {
        tween.stop(word);
        word.text = WORDS[(b - 64) % WORDS.len()];
        word.color = COLORS[b % 4];
        word.alpha = 1.0;
        word.scale_x = 1.5;
        word.scale_y = 1.5;
        tween.to(word, #{ scale_x: 1.0, scale_y: 1.0 }, 0.3, #{ ease: "back_out" });
        tween.to(word, #{ alpha: 0.0 }, 0.35, #{ delay: 0.15 });
    }
    if b == 80 {
        hue_spin = true;
        scripts.call("caption", "HUE + TINT\nthe hue turns, and Dad's colour changes on the beat");
    }
    if b >= 80 && b < 96 { opponent.color = COLORS[b % 4]; }
    if b == 96 {
        hue_spin = false;
        opponent.color = "white";
        scripts.call("caption", "INVERT / GREYSCALE\nflashes that fade out in on update");
    }
    if b >= 96 && b < 112 {
        if b % 2 == 0 { invert = 1.0; } else { gray = 1.0; }
    }
    if b == 112 {
        wave_to = 0.5;
        scan_to = 0.6;
        scripts.call("caption", "ALL AT ONCE");
    }
    if b >= 112 && b < 128 && b % 4 == 0 { pixel = 14.0; }
    if b == 128 {
        wave_to = 0.0;
        scan_to = 0.0;
        particles_on = false;
        scripts.call("caption", "NEXT: DADBATTLE\nthe full modchart");
    }
}

// `after`: once the hit has counted. Fires from the arrow that hit it, on either side.
after note_hit(e) {
    if !particles_on { return; }
    let lane = e.note.lane % 4;
    let line = if e.note.player { strum.player } else { strum.opponent };
    let arrow = line.lane(lane);
    let cx = arrow.x + 56.0;
    let cy = arrow.y + 56.0;
    for k in 0..8 {
        let mut p = particles[next];
        next = (next + 1) % particles.len();
        tween.stop(p);
        let turn = random(0.0, math::TAU);
        let far = random(90.0, 220.0);
        let life = random(0.5, 0.8);
        p.x = cx - 10.0;
        p.y = cy - 10.0;
        p.angle = 0.0;
        p.alpha = 1.0;
        p.color = COLORS[lane];
        // Fly out fast and slow down; fade over the second half.
        tween.to(p, #{ x: cx + math::cos(turn) * far, y: cy + math::sin(turn) * far, angle: random(-360.0, 360.0) }, life, #{ ease: "quart_out" });
        tween.to(p, #{ alpha: 0.0 }, life * 0.5, #{ delay: life * 0.5 });
    }
}

// Ease each effect towards its target, fade the flashes, and hand the levels
// to the shader.
on update(e) {
    let dt = e.dt;
    let k = (dt * 5.0).min(1.0);
    seconds += dt;
    wave += (wave_to - wave) * k;
    scan += (scan_to - scan) * k;
    chroma = (chroma - dt * 40.0).max(0.0);
    invert = (invert - dt * 3.0).max(0.0);
    gray = (gray - dt * 2.5).max(0.0);
    pixel = (pixel - dt * 30.0).max(0.0);
    if hue_spin { hue += dt * 0.25; } else { hue += (hue.round() - hue) * k; }

    fx.uTime = seconds;
    fx.uChroma = chroma;
    fx.uWave = wave;
    fx.uScan = scan;
    fx.uHue = hue;
    fx.uInvert = invert;
    fx.uGray = gray;
    fx.uPixel = pixel;
}
