// The captions of all three songs. Nothing in shared/scripts/added/ runs by
// itself: each song starts this with scripts.load("showcase_caption") and then
// calls the function below with scripts.call("caption", "TITLE\nwhat it is").

let home_y = 300.0;
let label = text.new("", #{ x: 0, y: home_y, width: 1280, size: 26, font: "vcr", align: "center", outline: 2 });
label.outline_color = "black";
label.alpha = 0.0;
hud.add(label);

// Slide the caption in, hold it, then fade it out.
fn caption(words) {
    tween.stop(label);
    label.text = words;
    label.alpha = 0.0;
    label.y = home_y + 16.0;
    tween.to(label, #{ alpha: 1.0, y: home_y }, 0.35, #{ ease: "quad_out" });
    tween.to(label, #{ alpha: 0.0 }, 0.6, #{ ease: "quad_in", delay: 3.2 });
}
