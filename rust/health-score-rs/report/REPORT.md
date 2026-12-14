## `health-score-rs` in Rust

![health-score-rs report card](card.svg)

| | |
| --- | --- |
| Unit | `scoring.py` (Python) |
| Comparison | exact |
| Recorded cases matched | 1249 / 1249 |
| Speedup, call included | 6.0x (geometric mean) |
| Fallback to the original | 0.0% (0 of 1249 recorded cases) |
| Switched on | on |
| End state | not chosen |

Note: error messages not compared: 214 recorded errors checked by class only ('record --messages' compares the text too)

| Function | Cases | Original per call | Rust per call | Speedup |
| --- | ---: | ---: | ---: | ---: |
| `health_score` | 1249 | 1.8 µs | 302 ns | 6.0x |

Measured with `rust-anything report` on x86_64, 12 cores, Windows: `diff` replays every recorded case, `bench` times them on both sides as callers call them. Reproduce: `rust-anything diff` and `rust-anything bench` in the crate folder.
