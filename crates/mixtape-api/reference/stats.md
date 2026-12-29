# `stats`

Health, score, misses and combo.

| Name | What it does |
|---|---|
| `stats.health: float` | 0 to 2; 0 is game over. |
| `stats.score: int` | The score. |
| `stats.misses: int (read only)` | Misses so far. |
| `stats.combo: int` | The current combo. Set it when a script judges its own notes. |
| `stats.botplay: bool (read only)` | Botplay is on. |
| `stats.practice: bool (read only)` | Practice mode is on. |
| `stats.accuracy: float (read only)` | Hit accuracy, 0 to 1. |
| `stats.rank: string (read only)` | The rank word for the accuracy so far (Perfect, Excellent, Great, Good, Loss), as the results screen shows it. |
| `stats.fc: string (read only)` | Full combo status: SFC, GFC, FC, SDCB or Clear. |
| `stats.sicks: int` | Notes hit with a sick rating so far. |
| `stats.goods: int` | Notes hit with a good rating so far. |
| `stats.bads: int` | Notes hit with a bad rating so far. |
| `stats.shits: int` | Notes hit with a shit rating so far. |
| `stats.hits: int` | Notes hit so far. |
| `stats.notes: int (read only)` | Notes judged so far (hit or missed). |
| `stats.deaths: int (read only)` | Times you've died on this song in a row. |
