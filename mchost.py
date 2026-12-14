"""mchost - Minecraft server fleet health scoring.

Scores each hosted instance from its load, latency and uptime and prints a
fleet summary. The scoring loop is the slow path: `bench` scores a large
deterministic fleet so the hotspot can be profiled and ported.

Usage:
    python mchost.py bench
    python mchost.py score <name> <players> <max_players> <ping_ms> <uptime_min>
"""

import sys

from scoring import health_score


def _run_bench(count: int = 300000) -> int:
    total = 0
    for i in range(count):
        total += health_score(
            f"node-{i % 500}-mc{i % 97}.example.net",
            i % 40,
            50,
            20 + (i * 37) % 400,
            (i * 11) % 5000,
        )
    return total


def main(argv: list) -> int:
    if len(argv) >= 2 and argv[1] == "bench":
        count = int(argv[2]) if len(argv) > 2 else 300000
        total = _run_bench(count)
        print(f"scored={count} total={total}")
        return 0
    if len(argv) == 7 and argv[1] == "score":
        print(health_score(argv[2], int(argv[3]), int(argv[4]), int(argv[5]), int(argv[6])))
        return 0
    print("usage: mchost.py bench [count] | score <name> <players> <max_players> <ping_ms> <uptime_min>")
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
