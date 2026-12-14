"""Smoke test end-to-end: jalankan server lewat `mchost run`, tunggu
sampai log memuat 'Done', kirim perintah `stop` lewat stdin, lalu
periksa exit code + jejak mod mchost-core di log.

Pakai:  python scripts/smoke_server.py --dir instances/beta-test [--timeout 600]
"""
import argparse
import subprocess
import sys
import threading
import time
from pathlib import Path


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", default="instances/beta-test")
    ap.add_argument("--timeout", type=int, default=600)
    ap.add_argument("--exe", default=None, help="path binary mchost (default: target/release)")
    args = ap.parse_args()

    exe = args.exe
    if exe is None:
        for cand in ("target/release/mchost.exe", "target/release/mchost"):
            if Path(cand).exists():
                exe = cand
                break
    if exe is None:
        print("binary mchost tidak ditemukan; build dulu: cargo build --release", file=sys.stderr)
        return 2

    proc = subprocess.Popen(
        [exe, "run", "--dir", args.dir],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        text=True, encoding="utf-8", errors="replace",
    )
    lines: list[str] = []
    done = threading.Event()

    def reader():
        assert proc.stdout is not None
        for line in proc.stdout:
            lines.append(line)
            sys.stdout.write(line)
            if "Done (" in line and "For help, type" in line:
                done.set()

    t = threading.Thread(target=reader, daemon=True)
    t.start()

    deadline = time.time() + args.timeout
    while not done.is_set() and time.time() < deadline:
        if proc.poll() is not None:
            break
        time.sleep(1)

    if not done.is_set():
        print(f"\n[smoke] GAGAL: server tidak mencapai 'Done' dalam {args.timeout} dtk (exit={proc.poll()})", file=sys.stderr)
        try:
            proc.stdin.write("stop\n"); proc.stdin.flush()
            proc.wait(timeout=30)
        except Exception:
            proc.kill()
        return 1

    print("\n[smoke] Done terdeteksi, mengirim stop…")
    assert proc.stdin is not None
    proc.stdin.write("stop\n")
    proc.stdin.flush()
    try:
        code = proc.wait(timeout=120)
    except subprocess.TimeoutExpired:
        proc.kill()
        print("[smoke] GAGAL: server tidak berhenti setelah stop", file=sys.stderr)
        return 1

    joined = "".join(lines)
    ok = code == 0 and "mchost-core" in joined
    print(f"[smoke] exit={code} mod-terlihat={'mchost-core' in joined} -> {'LOLOS' if ok else 'GAGAL'}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
