#pragma header

// RM Engine Showcase: one camera shader with several effects. Each uniform
// turns one of them up or down; fresh-erect.tape and dadbattle-erect.tape set
// them every frame with `shader.setFloat(name, value)`.

uniform float uTime;    // seconds, for anything that moves
uniform float uChroma;  // RGB split, in pixels
uniform float uWave;    // wavy distortion, 0 to 1
uniform float uScan;    // scanlines and vignette, 0 to 1
uniform float uHue;     // hue rotation, in turns
uniform float uInvert;  // colour inversion, 0 to 1
uniform float uGray;    // greyscale, 0 to 1
uniform float uPixel;   // pixel size; 1 or less is off

vec3 hueShift(vec3 c, float turns) {
    vec3 k = vec3(0.57735);
    float a = turns * 6.2831853;
    float ca = cos(a);
    return c * ca + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - ca);
}

void main() {
    vec2 uv = openfl_TextureCoordv;
    vec2 px = 1.0 / openfl_TextureSize;

    if (uPixel > 1.0) {
        vec2 cell = px * uPixel;
        uv = (floor(uv / cell) + 0.5) * cell;
    }
    uv.x += sin(uv.y * 18.0 + uTime * 4.0) * 0.012 * uWave;
    uv.y += cos(uv.x * 12.0 + uTime * 3.0) * 0.008 * uWave;

    vec2 off = vec2(uChroma * px.x, 0.0);
    vec4 base = flixel_texture2D(bitmap, uv);
    vec3 col = vec3(flixel_texture2D(bitmap, uv + off).r, base.g, flixel_texture2D(bitmap, uv - off).b);

    col = hueShift(col, uHue);
    float g = dot(col, vec3(0.299, 0.587, 0.114));
    col = mix(col, vec3(g), uGray);
    col = mix(col, vec3(base.a) - col, uInvert);

    if (uScan > 0.0) {
        float line = 0.8 + 0.2 * sin(uv.y * openfl_TextureSize.y * 1.5);
        col *= mix(1.0, line, uScan);
        vec2 d = uv - 0.5;
        col *= mix(1.0, 1.0 - dot(d, d) * 1.8, uScan);
    }
    gl_FragColor = vec4(col, base.a);
}
