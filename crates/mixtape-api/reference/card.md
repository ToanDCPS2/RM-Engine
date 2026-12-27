# `card`

Freeplay's backing card (behind the DJ), for a character's own script (`//! freeplay-card: <character>` at the top).

| Name | What it does |
|---|---|
| `card.back: sprite (read only)` | The coloured panel. |
| `card.bar: sprite (read only)` | The bar across it. |
| `card.bar_left: sprite (read only)` | The bar's left end. |
| `card.confirm_glow: sprite (read only)` | The glow when a song is picked. |
| `card.confirm_glow2: sprite (read only)` | The glow behind that. |
| `card.text_glow: sprite (read only)` | The glowing text. |
| `card.yeah_text: sprite (read only)` | The "yeah" text. |
| `card.flash: sprite (read only)` | The flash over the panel. |
| `card.backing: sprite (read only)` | The picture behind the card. |
| `card.add(object)` | Put something on the card. |
| `card.remove(object)` | Take it off. |
| `card.on_close(objects, to)` | Where these go when Freeplay closes. |
| `card.on_char_select(objects, by)` | How far these rise on the way to character select (and drop on the way back). |
