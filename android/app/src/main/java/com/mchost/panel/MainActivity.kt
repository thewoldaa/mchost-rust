package com.mchost.panel

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.View
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject

/**
 * Aplikasi panel mchost NATIVE Android (tanpa WebView/Chromium):
 * semua kontrol bicara langsung ke API panel `mchost ui`/tray.
 *
 * Lebih ringan dari versi WebView (±100-200MB RAM Chromium hilang),
 * foreground service menjaga proses tetap hidup di background saat
 * Play ditekan. Proses Minecraft Java-nya tetap berjalan di host
 * panel (PC/VPS/Termux); menjalankan JVM server penuh di dalam APK
 * adalah pekerjaan sekelas POJOLauncher — bukan scope app ini.
 */
class MainActivity : Activity() {
    private val handler = Handler(Looper.getMainLooper())
    private var cfg: PanelConfig = PanelConfig("127.0.0.1", 8787, "")
    private var lastLogText = ""
    private val poller = object : Runnable {
        override fun run() {
            refreshStatus()
            refreshLogs()
            handler.postDelayed(this, 2500)
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        cfg = Prefs.load(this)
        if (Build.VERSION.SDK_INT >= 33) {
            requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 7)
        }
        val spinner = findViewById<Spinner>(R.id.profileSel)
        spinner.adapter = ArrayAdapter(this, android.R.layout.simple_spinner_dropdown_item, listOf("384M", "512M", "1G", "2G"))

        findViewById<Button>(R.id.btnPlay).setOnClickListener {
            PanelService.start(this)
            setText(R.id.controlMsg, "memulai server… log jalan di bawah.")
            bg {
                try {
                    val (code, _) = PanelApi.post(Prefs.load(this), "/api/start")
                    ui { toast(if (code == 200) getString(R.string.toast_server_started) else getString(R.string.toast_start_failed, code)); refreshAll() }
                } catch (e: Exception) {
                    ui { toast(getString(R.string.toast_not_connected, e.message ?: "")) }
                }
            }
        }
        findViewById<Button>(R.id.btnStop).setOnClickListener {
            bg {
                try { PanelApi.post(Prefs.load(this), "/api/stop") } catch (_: Exception) {}
                PanelService.stop(this)
                ui { toast(getString(R.string.toast_stop_sent)); refreshAll() }
            }
        }
        findViewById<Button>(R.id.btnReload).setOnClickListener { refreshAll() }
        findViewById<Button>(R.id.btnProfile).setOnClickListener {
            val v = spinner.selectedItem.toString()
            bg {
                try {
                    val (_, body) = PanelApi.post(Prefs.load(this), "/api/profile", JSONObject().put("profile", v))
                    ui { setText(R.id.controlMsg, optMsg(body)); refreshAll() }
                } catch (e: Exception) { ui { toast(getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnAddrSet).setOnClickListener {
            val addr = findViewById<EditText>(R.id.addrInput).text.toString().trim()
            if (addr.isEmpty()) { toast(getString(R.string.enter_address_first)); return@setOnClickListener }
            bg {
                try {
                    val (code, body) = PanelApi.post(Prefs.load(this), "/api/address/set", JSONObject().put("address", addr))
                    ui { setText(R.id.verifyOut, optMsg(body).ifEmpty { "status HTTP $code" }); refreshAll() }
                } catch (e: Exception) { ui { toast(getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnAddrClear).setOnClickListener {
            bg {
                try {
                    val (_, body) = PanelApi.post(Prefs.load(this), "/api/address/clear", JSONObject())
                    ui { setText(R.id.verifyOut, optMsg(body)); refreshAll() }
                } catch (e: Exception) { ui { toast(getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnVerify).setOnClickListener {
            bg {
                try {
                    val (code, body) = PanelApi.post(Prefs.load(this), "/api/address/verify")
                    val j = JSONObject(body)
                    val out = if (code == 200) {
                        (j.optString("message") + "\nHost: " + j.optString("challengeHost") + "\nValue: " + j.optString("txtValue"))
                    } else j.optString("message", "HTTP $code")
                    ui { setText(R.id.verifyOut, out) }
                } catch (e: Exception) { ui { toast(getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnCheck).setOnClickListener {
            setText(R.id.verifyOut, getString(R.string.checking_dns))
            bg {
                try {
                    val (_, body) = PanelApi.post(Prefs.load(this), "/api/address/check")
                    val arr = JSONObject(body).optJSONArray("messages") ?: JSONArray()
                    val lines = List(arr.length()) { arr.optString(it) }
                    ui { setText(R.id.verifyOut, lines.joinToString("\n")); refreshAll() }
                } catch (e: Exception) { ui { toast(getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnSend).setOnClickListener {
            val input = findViewById<EditText>(R.id.cmdInput)
            val cmd = input.text.toString().trim()
            if (cmd.isEmpty()) return@setOnClickListener
            bg {
                try {
                    val (code, body) = PanelApi.post(Prefs.load(this), "/api/console", JSONObject().put("cmd", cmd))
                    ui { if (code == 200) input.text.clear() else toast(optMsg(body).ifEmpty { "gagal HTTP $code" }); refreshLogs() }
                } catch (e: Exception) { ui { toast(getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnDoctor).setOnClickListener {
            setText(R.id.doctorOut, getString(R.string.doctor_checking))
            bg {
                try {
                    val (_, body) = panelGet(Prefs.load(this), "/api/doctor")
                    val arr = JSONObject(body).optJSONArray("checks") ?: JSONArray()
                    val lines = List(arr.length()) { i ->
                        val c = arr.optJSONObject(i)
                        (if (c.optBoolean("ok")) "✓ " else "✗ ") + c.optString("name") + ": " + c.optString("detail")
                    }
                    ui { setText(R.id.doctorOut, lines.joinToString("\n")) }
                } catch (e: Exception) { ui { setText(R.id.doctorOut, getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnUpdate).setOnClickListener {
            setText(R.id.updateMsg, getString(R.string.update_running))
            bg {
                try {
                    val (_, body) = PanelApi.post(Prefs.load(this), "/api/update")
                    ui { setText(R.id.updateMsg, optMsg(body)); refreshAll() }
                } catch (e: Exception) { ui { setText(R.id.updateMsg, getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnInstall).setOnClickListener {
            setText(R.id.installMsg, getString(R.string.install_running))
            bg {
                try {
                    val (_, body) = PanelApi.post(Prefs.load(this), "/api/install", JSONObject().put("template", "smp"))
                    ui { setText(R.id.installMsg, optMsg(body)); refreshAll() }
                } catch (e: Exception) { ui { setText(R.id.installMsg, getString(R.string.toast_failed, e.message ?: "")) } }
            }
        }
        findViewById<Button>(R.id.btnOpenWeb).setOnClickListener {
            val url = Prefs.load(this).panelUrl()
            startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
        }
        findViewById<Button>(R.id.btnSettings).setOnClickListener { showSettings() }
    }

    override fun onResume() {
        super.onResume()
        handler.post(poller)
    }

    override fun onPause() {
        handler.removeCallbacks(poller)
        super.onPause()
    }

    private fun refreshAll() {
        refreshStatus()
        refreshLogs()
    }

    private fun refreshStatus() {
        bg {
            try {
                val (code, body) = panelGet(Prefs.load(this), "/api/status")
                if (code != 200) return@bg
                val s = JSONObject(body)
                val inm = s.optJSONObject("instance") ?: JSONObject()
                val running = s.optBoolean("managedRunning")
                ui {
                    val pill = findViewById<TextView>(R.id.statePill)
                    pill.text = if (running) "server: berjalan (panel)" else "server: tidak jalan (di panel ini)"
                    pill.setBackgroundResource(if (running) R.drawable.pill_on else R.drawable.pill_off)
                    pill.setTextColor(getColor(if (running) android.R.color.holo_green_light else android.R.color.holo_orange_light))
                    setText(R.id.kpiState, if (running) "Berjalan" else "Berhenti")
                    setText(R.id.kpiPlayers, s.optInt("playersOnline").toString())
                    setText(R.id.kpiUptime, fmtUptime(s.optLong("uptimeSec", -1)))
                    setText(R.id.kpiRss, if (s.has("rssMb") && !s.isNull("rssMb")) "${Math.round(s.optDouble("rssMb"))} MB" else "—")
                    setText(R.id.kpiHeap, "heap: " + (if (s.has("heapMb") && !s.isNull("heapMb")) "${s.optInt("heapMb")} MB" else "—"))
                    setText(R.id.kpiFootprint, inm.optDouble("footprintMb", -1.0).let { if (it < 0) "—" else "$it MB" })
                    setText(R.id.kpiMc, inm.optString("minecraft", "—"))
                    setText(R.id.txtLan, getString(R.string.lan_prefix, s.optString("lanAddress").ifEmpty { "—" }))
                    setText(R.id.txtCustom, getString(R.string.custom_prefix, s.optString("customAddress").ifEmpty { getString(R.string.addr_not_set) }))
                    setText(R.id.txtDns, getString(R.string.dns_prefix, s.optString("dnsLine", "—")))
                    setText(R.id.txtOwn, getString(R.string.own_prefix, s.optString("ownershipLine", "—")))
                    val sp = findViewById<Spinner>(R.id.profileSel)
                    val prof = inm.optString("memory_profile")
                    if (prof.isNotEmpty()) {
                        val idx = (sp.adapter as? ArrayAdapter<String>)?.getPosition(prof) ?: -1
                        if (idx >= 0) sp.setSelection(idx)
                    }
                }
            } catch (_: Exception) {
            }
        }
    }

    private fun refreshLogs() {
        bg {
            try {
                val (code, body) = panelGet(Prefs.load(this), "/api/logs?n=150")
                if (code != 200) return@bg
                val arr = JSONObject(body).optJSONArray("lines") ?: JSONArray()
                val text = List(arr.length()) { arr.optString(it) }.joinToString("\n")
                if (text == lastLogText) return@bg
                lastLogText = text
                ui {
                    val view = findViewById<TextView>(R.id.logView)
                    view.text = text.ifEmpty { "(belum ada log — tekan ▶ Play)" }
                    findViewById<ScrollView>(R.id.logScroll).post { findViewById<ScrollView>(R.id.logScroll).fullScroll(View.FOCUS_DOWN) }
                }
            } catch (_: Exception) {
            }
        }
    }

    private fun showSettings() {
        val root = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(48, 24, 48, 8) }
        fun field(hint: String, value: String): EditText {
            val et = EditText(this).apply { this.hint = hint; setText(value) }
            root.addView(et)
            return et
        }
        val hostEt = field(getString(R.string.field_host_hint), cfg.host)
        val portEt = field(getString(R.string.field_port_hint), cfg.port.toString())
        val tokenEt = field("Token panel (dari output mchost ui)", cfg.token)
        AlertDialog.Builder(this)
            .setTitle(getString(R.string.settings_title))
            .setView(root)
            .setNegativeButton(getString(R.string.dialog_cancel), null)
            .setPositiveButton(getString(R.string.dialog_save)) { _, _ ->
                val newCfg = PanelConfig(
                    host = hostEt.text.toString().trim().ifEmpty { "127.0.0.1" },
                    port = portEt.text.toString().trim().toIntOrNull() ?: 8787,
                    token = tokenEt.text.toString().trim(),
                )
                Prefs.save(this, newCfg)
                cfg = newCfg
                toast(getString(R.string.toast_saved))
                refreshAll()
            }
            .show()
    }

    private fun fmtUptime(sec: Long): String {
        if (sec < 0) return "—"
        val h = sec / 3600; val m = (sec % 3600) / 60; val s = sec % 60
        return if (h > 0) "${h}j ${m}m" else if (m > 0) "${m}m ${s}d" else "${s} dtk"
    }

    private fun optMsg(body: String): String =
        try { JSONObject(body).optString("message") } catch (_: Exception) { "" }

    private fun setText(id: Int, text: String) {
        findViewById<TextView>(id).text = text
    }

    private fun toast(msg: String) = Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
    private fun bg(block: () -> Unit) { Thread(block).start() }
    private fun ui(block: () -> Unit) { runOnUiThread(block) }
}
