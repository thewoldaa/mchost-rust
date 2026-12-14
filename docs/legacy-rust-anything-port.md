# mchost-rust

`mchost` scores Minecraft server instances (load, latency, uptime) and
summarizes a fleet. This folder started empty, so the app was created here as
a small Python program whose hot path — `health_score` in `scoring.py` — was
then ported to Rust with [rust-anything](https://www.npmjs.com/package/rust-anything)
(`npm i -g rust-anything`, `rust-anything setup`, then
`rust-anything go . -- python mchost.py bench`).

## Run

```sh
python mchost.py bench            # score 300_000 instances, print the total
python mchost.py score node-7 18 50 120 300
```

## Rust port

- Port: `rust/health-score-rs/src/port.rs` (`health_score`, PyO3 bindings).
- `rust-anything go` profiled `health_score` at ~88% of `bench`, bridged and
  recorded it (1,249 cases: 1,000 from the workload + 249 generated,
  214 throwing), and switched it on in `scoring.py` after the gate passed.
- `rust-anything gate rust/health-score-rs` — **passed** (fmt, clippy, tests,
  1249/1249 cases, 50 fresh + 50 perturbed held-out inputs).
- `rust-anything bench rust/health-score-rs` — **6.1x faster as called**
  (1,835 ns/call → 299 ns/call, crossing included). Whole-app `bench` wall
  time: ~0.77s → ~0.22s.
- Report: `rust/health-score-rs/report/REPORT.md`.
- Turn the port off with `rust-anything disable rust/health-score-rs`, or per
  run with `RUST_ANYTHING_MODE=old python mchost.py bench`.

## Known differences (outside the declared types)

An independent review compared the port against the original exhaustively
within the declared signature `(name: str, players: int, ...) -> int`
— including a sweep of all Unicode code points for the blank-name check:
no differences. The generated PyO3 binding does reject some inputs the
duck-typed original accepts, all outside that declared contract:

- ints outside i64 range (`OverflowError` instead of computing),
- non-`int` numbers (`float`, `Decimal`, `Fraction`, numpy scalars),
- names with lone surrogates (e.g. from `surrogateescape` filesystem names),
- non-`str` names and hostile `str`/`int` subclasses overriding dunders.

Fixing any of these is a follow-up decision (e.g. re-bridging `name` as a
JSON value for surrogates, or a `known-diffs.jsonl` line accepting i64
range); none is loosened silently here. Error *messages* are also not
compared by the recording (errors checked by class only) — the port
returns the original's exact `ValueError: ...` strings regardless.
