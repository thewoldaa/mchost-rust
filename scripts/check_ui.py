"""Uji panel web lokal mchost ui end-to-end:
spawn `mchost ui`, cek token/401, status, start server via API, tunggu
'Done' di log, kirim perintah konsol, screenshot Chrome headless, stop.

Pakai: python scripts/check_ui.py --dir instances/beta-test --port 8791
"""
import argparse
import json
import re
import subprocess
import sys
import time
import urllib.request
import urllib.error

CHROME = r"C:\Program Files\Google\Chrome\Application\chrome.exe"


def req(method, url, token=None, body=None):
    data = json.dumps(body).encode() if body is not None else None
    r = urllib.request.Request(url, data=data, method=method)
    if token:
        r.add_header("X-MCHOST-Token", token)
    if data:
        r.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(r, timeout=15) as resp:
            return resp.status, resp.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace")


def wait_log(base, token, needle, timeout=420):
    end = time.time() + timeout
    while time.time() < end:
        st, body = req("GET", base + "/api/logs?n=500", token)
        if st == 200 and needle in json.loads(body).get("lines", []).__str__():
            return True
        time.sleep(2)
    return False


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", default="instances/beta-test")
    ap.add_argument("--port", type=int, default=8791)
    ap.add_argument("--exe", default="target/release/mchost.exe")
    ap.add_argument("--screenshot", default="docs/ui-web-sample.png")
    args = ap.parse_args()

    proc = subprocess.Popen(
        [args.exe, "ui", "--dir", args.dir, "--port", str(args.port)],
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
    url = None
    assert proc.stdout is not None
    for line in proc.stdout:
        m = re.search(r"http://127\.0\.0\.1:\d+/\?t=[0-9a-f]+", line)
        if m:
            url = m.group(0)
            break
        if proc.poll() is not None:
            break
    if not url:
        print("[ui-check] GAGAL: URL panel tidak muncul", file=sys.stderr)
        proc.kill()
        return 1
    token = url.split("t=")[1]
    base = f"http://127.0.0.1:{args.port}"
    print(f"[ui-check] panel: {base} (token terdeteksi)")

    ok = True
    def check(name, cond):
        nonlocal ok
        print(f"[ui-check] {name}: {'OK' if cond else 'GAGAL'}")
        ok = ok and cond

    st, body = req("GET", base + "/")
    check("GET / tanpa token memuat halaman", st == 200 and "mchost" in body)
    st, _ = req("GET", base + "/api/status")
    check("GET /api/status tanpa token -> 401", st == 401)
    st, body = req("GET", base + "/api/status", token)
    s = json.loads(body) if st == 200 else {}
    check("GET /api/status bertoken -> instance 26.1.2", st == 200 and (s.get("instance") or {}).get("minecraft") == "26.1.2")
    st, body = req("POST", base + "/api/profile", token, {"profile": "1G"})
    check("POST /api/profile 1G diterima", st == 200 and "1G" in body)
    st, body = req("POST", base + "/api/address/verify", token, {})
    vfy = json.loads(body) if st == 200 else {}
    check("POST /api/address/verify mengeluarkan token TXT", st == 200 and str(vfy.get("txtValue", "")).startswith("mchost-verify="))
    st, body = req("POST", base + "/api/address/check", token, {})
    chk = json.loads(body) if body else {}
    check("POST /api/address/check belum terverifikasi -> 409 + messages", st == 409 and bool(chk.get("messages")))
    st, body = req("GET", base + "/api/files?path=", token)
    check("GET /api/files memuat daftar instance", st == 200 and "server.properties" in body)
    st, body = req("GET", base + "/api/file?path=server.properties", token)
    check("GET /api/file membaca server.properties", st == 200 and "server-port" in body)
    st, body = req("GET", base + "/api/backups", token)
    check("GET /api/backups berbentuk list", st == 200 and "backups" in body)
    st, body = req("GET", base + "/api/activity", token)
    check("GET /api/activity berbentuk list", st == 200 and "lines" in body)
    st, body = req("GET", base + "/api/doctor", token)
    doc = json.loads(body) if st == 200 else {}
    check("GET /api/doctor memuat cek Java", st == 200 and any(c.get("name") == "Java" for c in doc.get("checks", [])))
    st, body = req("POST", base + "/api/address/set", token, {"address": "play.smprumah.com"})
    check("POST /api/address/set menyimpan domain", st == 200 and "play.smprumah.com" in body)
    st, body = req("POST", base + "/api/address/clear", token, {})
    st2, body2 = req("GET", base + "/api/status", token)
    st2j = json.loads(body2) if st2 == 200 else {}
    check("POST /api/address/clear menghapus custom", st == 200 and st2j.get("customAddress") is None)
    req("POST", base + "/api/address/set", token, {"address": "play.smprumah.com"})
    st, body = req("POST", base + "/api/install", token, {"template": "smp"})
    check("POST /api/install saat sudah terpasang -> 409", st == 409)
    st, body = req("POST", base + "/api/settings", token, {"motd": "MCHOST Beta", "maxPlayers": 20})
    check("POST /api/settings (nilai sama) diterima", st == 200)
    st, body = req("POST", base + "/api/schedules", token, {"label": "uji-check", "action": "backup", "everyHours": 24})
    sched = json.loads(body) if st == 200 else {}
    check("POST /api/schedules membuat jadwal backup", st == 200 and bool(sched.get("id")))
    st, _ = req("POST", base + "/api/console", token, {"cmd": "list"})
    check("console sebelum start -> 409", st == 409)

    st, body = req("POST", base + "/api/start", token, {})
    check("POST /api/start diterima", st == 200)
    check("server mencapai Done di log panel", wait_log(base, token, "Done (", 420))

    st, _ = req("POST", base + "/api/console", token, {"cmd": "mchost perf"})
    check("console 'mchost perf' terkirim", st == 200)
    time.sleep(3)
    st, body = req("GET", base + "/api/logs?n=500", token)
    joined = "\n".join(json.loads(body).get("lines", [])) if st == 200 else ""
    check("respons perf muncul di log", ("TPS" in joined or "Belum ada sampel" in joined))
    st, body = req("GET", base + "/api/status", token)
    live = json.loads(body) if st == 200 else {}
    check("status live: rssMb terisi + playersOnline ada", st == 200 and live.get("rssMb") is not None and "playersOnline" in live)
    if sched.get("id"):
        st, body = req("POST", base + "/api/schedules/run", token, {"id": sched["id"]})
        check("POST /api/schedules/run mengeksekusi backup", st == 200 and "completed" in body.lower())
        st, _ = req("POST", base + "/api/schedules/delete", token, {"id": sched["id"]})
        check("POST /api/schedules/delete menghapus jadwal", st == 200)

    if args.screenshot:
        import os, tempfile
        shot_path = os.path.abspath(args.screenshot)
        profile = os.path.join(tempfile.gettempdir(), "mchost-chrome-profile")
        shot = subprocess.run([CHROME, "--headless=new", "--disable-gpu", "--no-sandbox",
                               f"--user-data-dir={profile}", "--hide-scrollbars",
                               "--window-size=1280,1320", "--virtual-time-budget=8000",
                               f"--screenshot={shot_path}", url],
                              capture_output=True, timeout=120)
        check("screenshot Chrome headless dibuat", shot.returncode == 0 and os.path.exists(shot_path))  # IP di halaman sudah termask default

    st, body = req("POST", base + "/api/stop", token, {})
    check("POST /api/stop diterima", st == 200)
    end = time.time() + 180
    stopped = False
    while time.time() < end:
        st, body = req("GET", base + "/api/status", token)
        if st == 200 and not json.loads(body).get("managedRunning"):
            stopped = True
            break
        time.sleep(2)
    check("server berhenti (managedRunning=false)", stopped)

    proc.terminate()
    try:
        proc.wait(timeout=15)
    except subprocess.TimeoutExpired:
        proc.kill()
    print(f"[ui-check] {'LOLOS' if ok else 'GAGAL'}")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
