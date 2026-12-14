# mchost architecture

Goal: one small Rust binary (`mchost`) that installs and runs a
**Fabric 26.1.2** Minecraft server on the smallest machine possible —
a home PC, a spare laptop, a 512MB–1GB VPS — on Linux and Windows,
operated entirely from the CLI and over SSH. Players install nothing:
stock Minecraft Java 26.1.2 + the server IP.

## Component map

```
mchost (Rust CLI, src/)
├── install   Downloads the Fabric Installer → Minecraft 26.1.2 + Loader 0.20.1,
│             Fabric API from Modrinth (pinned + sha512 verified),
│             mchost-core mod, eula.txt, lightweight server.properties, manifest.
│             Templates (smp/mini/ramai/hardcore) pick RAM + players + game rules.
├── run       Spawns the JVM (profile flags), console passthrough both ways
│             like tmux/screen, Ctrl+C sends a polite `stop`, crash-restart option.
├── doctor    Java ≥25, free port, EULA, footprint.
├── status    Installed versions, MOTD/port, LAN + custom player address,
│             DNS/ownership state, folder size.
├── address   Set/clear the custom player address; --verify/--check prove
│             DNS control via a TXT challenge (_mchost-verify.<domain>).
├── domain    One-shot domain setup: prints the DNS records to create
│             (A + SRV, or SRV-only for tunnel/CGNAT), checks them via
│             DNS-over-HTTPS, then saves the address.
├── backup    Copies world + config + mods (safest while stopped; the web
│             panel's safe_backup adds save-off/flush/save-on around it).
├── update    Refreshes the Fabric API (pin unchanged) + mchost-core
│             from the latest GitHub Release.
├── logs      Tails logs/latest.log; --follow keeps following new lines.
├── portable  Copies the app into a self-contained folder (exe + marker +
│             launcher); its data then lives in <folder>/data.
│             --data-dir on install remembers a chosen data folder instead.
├── ui        Local web panel on 127.0.0.1 (src/ui.rs + embedded src/ui.html),
│             tabbed like the big hosting panels: Overview (KPI cards —
│             players online from the log, uptime, process RSS, heap),
│             Console, Files & Backups (sandboxed file manager,
│             backup/restore), Settings & Schedules (MOTD/max players,
│             backup/command/restart schedules stored in the manifest and
│             checked every 30s while the panel lives). JSON API with a
│             per-session token; binds only to localhost. The page UI is
│             bilingual (EN/ID switcher, English default, persisted).
├── tray      Windows: system-tray icon + popup menu (manual Win32 via
│             windows-sys, src/tray.rs). The process re-launches itself
│             detached with CREATE_NO_WINDOW + an internal --hidden flag.
│             On Linux it falls back to the foreground web panel
│             (background via tmux/systemd).
└── install-app/uninstall-app
              Windows: copies the exe to Programs\mchost, Start Menu +
              Desktop shortcuts (tray --open), uninstall registry entry;
              the exe icon is embedded from assets/mchost.ico via winres.
              Linux: ~/.local/bin + .desktop file + PNG icon.

android/      Native Kotlin app (no WebView) + foreground service talking
              straight to the panel API: KPIs, Play/Stop, RAM profile,
              custom-domain editing + TXT verification, live console,
              doctor/update/install, persistent notification. String
              resources ship in English (default) and Bahasa Indonesia.

mods/mchost-core
              Server-only Fabric mod (Java 25, no mappings — 26.1 is
              unobfuscated, Loom non-remap plugin):
├── /home family     /sethome /home /delhome /homes (JSON in the world folder;
│                    /home falls back to your single home, or lists them)
├── Graves           On death the inventory moves into a chest right at the
│                    death spot; XP orbs are cancelled and stored; the owner
│                    opening the chest gets everything back automatically
│                    (XP restored, armor auto-equipped, overflow drops at
│                    their feet). In-game messages follow the mod config
│                    language ("language": "en"|"id" in mchost-config.json).
├── Anti-xray        Chunk-packet obfuscation: ores below the surface are
│                    disguised in packets only; mining next to one reveals it.
└── /mchost perf     TPS/MSPT meter over the last 120 ticks.
```

## Why it stays light

1. **An honest small heap** — 384M/512M/1G/2G profiles (`src/profile.rs`)
   set `-Xms/-Xmx` plus trimmed Aikar-style G1GC flags; the small profiles
   also cap metaspace/direct/code-cache, which default to hundreds of MB.
2. **`view-distance` + `simulation-distance` down** (384M/512M: 3/2,
   1G: 6/4, 2G: 8/6) — the biggest CPU/RAM lever on a vanilla/Fabric
   server, far more effective than JVM-flag fiddling.
3. **`sync-chunk-writes=false`** — async chunk I/O, much lower latency on
   slow disks (accepting risk only if the process is killed abruptly).
4. **Small files** — the installer deletes the installer jar and its
   cache; no web panel framework, no daemon. A fresh install measures
   **~67 MB** excluding the world.
5. **Server-only mod** — no client assets, no render loop; graves use a
   vanilla chest.

Measured on this machine (idle, no players): 512M profile ~499–501 MB
RSS; 384M profile ~472 MB RSS and boots cleanly with Fabric API + mod.
Under player load RSS approaches heap + ~300 MB of non-heap memory, so
the heap cap you choose is the main lever — pick the smallest profile
that stays smooth on `/mchost perf`, and profile before raising it.

## Domains & public addresses

A custom address (`mchost address --set`) is only a label for players;
what makes it reachable from the internet is DNS + network: an A/AAAA
record pointing at the server's public IP, and the TCP server port open
(25565, or another port + an SRV `_minecraft._tcp` record). Ownership
cannot be proven from typed text — anyone can type someone else's
domain. What a machine *can* prove is **current DNS control**, via the
TXT challenge `_mchost-verify.<domain>` holding a random token
(`--verify` mints it, `--check` reads it back over public
DNS-over-HTTPS, resolves A/AAAA, and compares with the public IP
detected from this machine). Legal ownership stays with the
registrar/DNS account. `mchost domain <name>` does the guided version
(print records → check → save), including a `--tunnel host:port` mode
for CGNAT setups (SRV-only).

## Big maps, low latency

- The seed can be locked at install (`mchost install --seed <seed>`), so
  the same world can be reproduced on any machine.
- Chunk pre-generation at large radius is **not** in beta yet: vanilla
  Fabric has no built-in command for it without an extra mod (the
  planned path is a server-only pregen that loads chunks in the
  requested radius while no players are online). Until then, the
  cheapest trick is to run one night on the 2G profile to warm the
  spawn area, then drop to the daily profile. Don't permanently raise
  view-distance for a "big map" — that trades everyone's latency for
  area nobody may visit.

## Anti-xray

Target approach: **chunk-packet obfuscation** — when the server sends a
chunk to a player, valuable ores that are not legitimately visible are
replaced by stone/deepslate in the packet only (the world itself never
changes). This is the lightweight approach used by modern anti-xray
engines (no per-tick work).

Status: implemented and verified against the 26.1.2 sources from
`genSources`. The hook is a mixin into
`ClientboundLevelChunkPacketData.extractChunkData` (the point where
vanilla writes each `LevelChunkSection` into the packet); for sections
containing listed ores, `AntiXrayObfuscator` copies the section
(`LevelChunkSection.copy()`), replaces ores **below the surface
heightmap**, and writes the copy instead. A second mixin
(`BlockRevealMixin` on `Level.setBlock`) re-sends the real state of a
hidden ore whenever a neighbouring block is broken/opened, so mined-out
ores pop visible without relogging. Ore list and covers live in
`mchost-antixray.json` (world folder). Honest note: this path is
verified to compile, boot, and apply its mixins; a full in-client
visual test (dig a tunnel, watch ores stay disguised, mine adjacent and
see the reveal) is the remaining manual check.

## Versions, rollback, releases

- Every version is pinned in one place: `src/pins.rs` (Rust) and
  `gradle.properties` (mod) — Minecraft 26.1.2, Loader 0.20.1,
  Fabric API 0.155.5+26.1.2, Java 25.
- GitHub is the source of truth: `main` always builds in CI
  (`.github/workflows/build.yml`: Rust Windows+Linux, Fabric mod,
  Android APK).
- Each beta is a `beta-0.0.16`-style tag + GitHub Release with the
  `mchost` binaries (Windows/Linux), `mchost-core-*.jar`,
  `mchost-panel.apk`, and the multi-arch Docker image
  `ghcr.io/thewoldaa/mchost-panel:<tag>` (amd64+arm64, built by CI with a
  smoke-run of the panel; the in-container panel binds 0.0.0.0 behind
  the container port publish, token-protected, while bare-metal
  defaults stay 127.0.0.1).
- Rollback = check out the previous tag / use binaries from the older
  Release. Rolling back *mchost code* is safe; downgrading a 26.1.2
  world to an older format is not. Back up first (`mchost backup`).

## Roadmap after this beta

1. In-client anti-xray visual test + server-only chunk pregen +
   initial world border.
2. Backup retention (keep newest N, never delete `pre-restore-*`),
   log-based `save-off` timing, restore-while-running handling, and a
   warning when a server runs from another terminal (see
   `INSTRUKSI-AGENT.md`).
3. Optional terminal TUI — the local web panel (`mchost ui`) is the
   primary path; `mchost run`'s console stays for SSH.
4. Optional localhost HTTP panel token rotation / multi-instance
   manager — only if single-instance proves insufficient.
5. An experimental 320M profile for tiny VPSes (needs real MSPT proof,
   not claims).
