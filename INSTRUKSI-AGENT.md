# mchost follow-up instructions (after v0.0.11)

## Already done (do not redo)
- Web: server controls on top, long text not truncated, DNS status chips, Copy-address button, newest activity on top.
- CLI `status`: aligned columns, wrapped lines, server running state, colors on Windows Terminal.
- Panel/schedule backups: `save-off` → `save-all flush` → copy → `save-on`.
- Versions: binary version + installed-with version shown.
- Languages: English is primary everywhere (GitHub/CLI/docs); the web panel
  and Android app have an EN/ID switcher; in-game mod messages follow
  `"language"` in `mchost-config.json` (default English).

## Next tasks (one at a time, `cargo test` and `cargo clippy` after each)
1. Replace the fixed 3-second wait in `safe_backup` (src/ui.rs): wait for the
   "Saved the game" log line, 60s cap. Done when a large world backs up whole.
2. Backup retention: keep the newest N (default 10), never delete `pre-restore`
   folders. Add unit tests.
3. Use `safe_backup` for restore-while-running too, or refuse restore with a
   clear message.
4. Server running from `mchost run` in another terminal: `save-off` never
   arrives; show a warning when the port is active but not panel-managed.
5. Test on Windows: CLI colors, Copy button, backup while the server runs.

## Rules
Panel stays 127.0.0.1 with its token only. IPs stay masked in the UI.
Do not add dependencies without a reason.
