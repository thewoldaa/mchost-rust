"""Health scoring for mchost hosted instances."""


def health_score(name: str, players: int, max_players: int, ping_ms: int, uptime_min: int) -> int:
    """Deterministic 0..~1169 health score for one hosted instance."""
    if not name.strip():
        raise ValueError("server name must not be blank")
    if max_players <= 0:
        raise ValueError("max_players must be positive")
    if players < 0:
        raise ValueError("players must not be negative")
    if players > max_players:
        raise ValueError("players must not exceed max_players")
    if ping_ms < 0:
        raise ValueError("ping_ms must not be negative")
    if uptime_min < 0:
        raise ValueError("uptime_min must not be negative")

    score = 1000

    # Latency penalty: 1 point per 8 ms over a 50 ms baseline, capped.
    if ping_ms > 50:
        score -= min(350, (ping_ms - 50) // 8)

    # Occupancy penalty: half a point per percent full, plus a cliff when
    # the instance is nearly (or completely) full.
    occupancy = (players * 100) // max_players
    score -= occupancy // 2
    if occupancy > 90:
        score -= 150
    elif occupancy > 75:
        score -= 75

    # Uptime bonus: 10 points per full hour, capped; a fresh restart is
    # still warming up, so it pays a flat penalty.
    score += min(120, (uptime_min // 60) * 10)
    if uptime_min < 15:
        score -= 40

    # Stable per-instance bonus derived from the name (0..49), so two
    # instances with identical load do not always tie.
    rolling = 7
    for ch in name:
        rolling = (rolling * 31 + ord(ch)) % 997
    score += rolling % 50

    if score < 0:
        return 0
    return score
# >>> rust-anything: health-score-rs is on. `rust-anything disable ./rust/health-score-rs` removes this block.
def _rust_anything_health_score_rs():
    import importlib, os, sys
    mode = os.environ.get("RUST_ANYTHING_MODE")
    if mode == "old" or os.environ.get("RUST_ANYTHING_UNIT_HEALTH_SCORE") == "original":
        return
    at = os.path.normpath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "./rust/health-score-rs/python"))
    sys.path.insert(0, at)
    try:
        native = importlib.import_module("health_score_rs")
    except ImportError:
        if mode == "new":
            raise
        return
    finally:
        sys.path.remove(at)
    globals().update({name: getattr(native, name) for name in ["health_score"]})


_rust_anything_health_score_rs()
del _rust_anything_health_score_rs
# <<< rust-anything: health-score-rs
