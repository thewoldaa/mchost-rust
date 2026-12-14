//! The Rust port of `scoring.py`.

#![forbid(unsafe_code)]

/// Whether `c` is a character Python's `str.strip()` removes. Rust's
/// `is_whitespace` covers the same set except U+001C..=U+001F, which Python
/// also treats as space.
fn is_python_space(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Port of `health_score` (`scoring.py:4`).
pub fn health_score(
    name: String,
    players: i64,
    max_players: i64,
    ping_ms: i64,
    uptime_min: i64,
) -> Result<i64, String> {
    if name.chars().all(is_python_space) {
        return Err("ValueError: server name must not be blank".to_string());
    }
    if max_players <= 0 {
        return Err("ValueError: max_players must be positive".to_string());
    }
    if players < 0 {
        return Err("ValueError: players must not be negative".to_string());
    }
    if players > max_players {
        return Err("ValueError: players must not exceed max_players".to_string());
    }
    if ping_ms < 0 {
        return Err("ValueError: ping_ms must not be negative".to_string());
    }
    if uptime_min < 0 {
        return Err("ValueError: uptime_min must not be negative".to_string());
    }

    let mut score: i64 = 1000;

    if ping_ms > 50 {
        score -= ((ping_ms - 50) / 8).min(350);
    }

    // i128: players * 100 overflows i64 for very large (but valid) inputs,
    // where Python's unbounded ints do not.
    let occupancy = players as i128 * 100 / max_players as i128;
    score -= (occupancy / 2) as i64;
    if occupancy > 90 {
        score -= 150;
    } else if occupancy > 75 {
        score -= 75;
    }

    score += ((uptime_min as i128 / 60) * 10).min(120) as i64;
    if uptime_min < 15 {
        score -= 40;
    }

    let mut rolling: u32 = 7;
    for ch in name.chars() {
        rolling = (rolling * 31 + ch as u32) % 997;
    }
    score += (rolling % 50) as i64;

    if score < 0 { Ok(0) } else { Ok(score) }
}

#[cfg(test)]
mod tests {
    use super::health_score;

    fn run(name: &str, players: i64, max_players: i64, ping_ms: i64, uptime_min: i64) -> i64 {
        match health_score(name.to_string(), players, max_players, ping_ms, uptime_min) {
            Ok(score) => score,
            Err(e) => panic!("unexpected error: {e}"),
        }
    }

    #[test]
    fn known_scores() {
        assert_eq!(run("a", 0, 50, 0, 0), 974);
        assert_eq!(run("node-7-mc42.example.net", 18, 50, 120, 300), 1073);
        assert_eq!(run("full", 50, 50, 9999, 600), 566);
    }

    #[test]
    fn huge_inputs_do_not_overflow() {
        // players == max_players at i64::MAX: occupancy is 100, no overflow.
        let score = run("x", i64::MAX, i64::MAX, i64::MAX, i64::MAX);
        assert_eq!(score, 1000 - 350 - 50 - 150 + 120 + 37);
    }

    #[test]
    fn validation_order_and_messages() {
        let err = |args: (&str, i64, i64, i64, i64)| {
            health_score(args.0.to_string(), args.1, args.2, args.3, args.4).unwrap_err()
        };
        assert_eq!(
            err(("  ", 0, 50, 0, 0)),
            "ValueError: server name must not be blank"
        );
        assert_eq!(
            err(("\u{1c}", 1, 0, -1, -1)),
            "ValueError: server name must not be blank"
        );
        assert_eq!(
            err(("a", -1, 0, 0, 0)),
            "ValueError: max_players must be positive"
        );
        assert_eq!(
            err(("a", 5, 4, -1, 0)),
            "ValueError: players must not exceed max_players"
        );
        assert_eq!(
            err(("a", 0, 50, -1, -1)),
            "ValueError: ping_ms must not be negative"
        );
        assert_eq!(
            err(("a", 0, 50, 0, -1)),
            "ValueError: uptime_min must not be negative"
        );
    }

    #[test]
    fn occupancy_cliffs() {
        // 75% full: no cliff. 76%: -75 cliff. 91%: -150 cliff (plus the
        // occupancy//2 term moving with the percentage).
        assert_eq!(run("a", 75, 100, 0, 60), 987);
        assert_eq!(run("a", 76, 100, 0, 60), 911);
        assert_eq!(run("a", 91, 100, 0, 60), 829);
    }
}
