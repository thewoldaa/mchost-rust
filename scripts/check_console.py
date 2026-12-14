"""Uji perintah konsol mchost (perf/help tidak butuh pemain), lalu stop."""
import subprocess, sys, threading, time

proc = subprocess.Popen(
    [sys.argv[1] if len(sys.argv) > 1 else "target/release/mchost.exe", "run", "--dir", "instances/beta-test"],
    stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
    text=True, encoding="utf-8", errors="replace")
lines = []
def reader():
    for line in proc.stdout:
        lines.append(line); sys.stdout.write(line)
threading.Thread(target=reader, daemon=True).start()

deadline = time.time() + 300
while time.time() < deadline and not any("Done (" in l for l in lines):
    time.sleep(0.5)
time.sleep(2)
for cmd in ("mchost perf", "mchost help"):
    proc.stdin.write(cmd + "\n"); proc.stdin.flush(); time.sleep(2)
proc.stdin.write("stop\n"); proc.stdin.flush()
code = proc.wait(timeout=120)
joined = "".join(lines)
checks = {
    "perf menjawab (TPS/MSPT atau belum ada sampel)": ("TPS" in joined or "Belum ada sampel" in joined),
    "help menjawab": ("Perintah:" in joined),
    "exit 0": code == 0,
}
for k, v in checks.items():
    print(f"[console-check] {k}: {'OK' if v else 'GAGAL'}")
sys.exit(0 if all(checks.values()) else 1)
