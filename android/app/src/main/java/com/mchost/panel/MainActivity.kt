package com.mchost.panel

import android.app.Activity
import android.app.AlertDialog
import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.Spinner
import android.widget.Toast
import org.json.JSONObject

/**
 * Aplikasi panel mchost untuk Android: membungkus panel web lokal mchost
 * (`mchost ui`) dalam WebView, dengan tombol Play/Stop server, pilihan
 * profil RAM, dan foreground service agar tetap hidup di background.
 *
 * Catatan jujur: APK ini adalah panel kontrol. Proses Minecraft Java-nya
 * sendiri tetap berjalan di tempat panel web mchost berjalan (PC/VPS/
 * Termux di HP yang sama) — menjalankan JVM server penuh di dalam APK
 * adalah pekerjaan sekelas POJOLauncher dan belum termasuk di beta ini.
 */
class MainActivity : Activity() {
    private lateinit var webView: WebView
    private lateinit var progress: ProgressBar
    private var cfg: PanelConfig = PanelConfig("127.0.0.1", 8787, "")

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        cfg = Prefs.load(this)

        if (Build.VERSION.SDK_INT >= 33) {
            requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 7)
        }

        webView = findViewById(R.id.webview)
        progress = findViewById(R.id.progress)
        webView.settings.javaScriptEnabled = true
        webView.settings.domStorageEnabled = true
        webView.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                progress.progress = newProgress
                progress.visibility = if (newProgress in 1..99) View.VISIBLE else View.GONE
            }
        }
        webView.webViewClient = object : WebViewClient() {
            override fun onReceivedError(view: WebView?, request: android.webkit.WebResourceRequest?, error: WebResourceError?) {
                toast("Panel tidak terjangkau di ${cfg.baseUrl()} — pastikan `mchost ui` sedang jalan di sana.")
            }
        }
        loadPanel()

        findViewById<Button>(R.id.btnPlay).setOnClickListener {
            PanelService.start(this)
            Thread {
                try {
                    val (code, _) = PanelApi.post(Prefs.load(this), "/api/start")
                    runOnUiThread {
                        toast(if (code == 200) "Server mulai jalan (background service aktif)" else "Gagal mulai (HTTP $code) — cek token/alamat di ⚙")
                        reloadPanelSoon()
                    }
                } catch (e: Exception) {
                    runOnUiThread { toast("Tidak terhubung ke panel: ${e.message}") }
                }
            }.start()
        }
        findViewById<Button>(R.id.btnStop).setOnClickListener {
            Thread {
                try {
                    PanelApi.post(Prefs.load(this), "/api/stop")
                } catch (_: Exception) {
                }
                PanelService.stop(this)
                runOnUiThread { toast("Stop dikirim ke server"); reloadPanelSoon() }
            }.start()
        }
        findViewById<Button>(R.id.btnReload).setOnClickListener { loadPanel() }
        findViewById<Button>(R.id.btnSettings).setOnClickListener { showSettings() }
    }

    override fun onBackPressed() {
        if (webView.canGoBack()) webView.goBack() else super.onBackPressed()
    }

    private fun loadPanel() {
        cfg = Prefs.load(this)
        webView.loadUrl(cfg.panelUrl())
    }

    private fun reloadPanelSoon() {
        webView.postDelayed({ loadPanel() }, 1200)
    }

    private fun toast(msg: String) {
        Toast.makeText(this, msg, Toast.LENGTH_LONG).show()
    }

    private fun showSettings() {
        val ctx = this
        val root = LinearLayout(ctx).apply { orientation = LinearLayout.VERTICAL; setPadding(48, 24, 48, 8) }
        fun field(label: String, value: String): EditText {
            val et = EditText(ctx).apply { hint = label; setText(value) }
            root.addView(et)
            return et
        }
        val hostEt = field("Host panel (mis. 127.0.0.1 atau IP/domain server)", cfg.host)
        val portEt = field("Port panel", cfg.port.toString())
        val tokenEt = field("Token panel (dari output `mchost ui`)", cfg.token)
        val profileSpinner = Spinner(ctx).apply {
            adapter = ArrayAdapter(ctx, android.R.layout.simple_spinner_dropdown_item, listOf("384M", "512M", "1G", "2G"))
            root.addView(this)
        }
        AlertDialog.Builder(ctx)
            .setTitle("Setelan panel mchost")
            .setView(root)
            .setNegativeButton("Batal", null)
            .setPositiveButton("Simpan") { _, _ ->
                val newCfg = PanelConfig(
                    host = hostEt.text.toString().trim().ifEmpty { "127.0.0.1" },
                    port = portEt.text.toString().trim().toIntOrNull() ?: 8787,
                    token = tokenEt.text.toString().trim(),
                )
                Prefs.save(ctx, newCfg)
                cfg = newCfg
                toast("Setelan disimpan. Memuat panel…")
                loadPanel()
                val profile = profileSpinner.selectedItem.toString()
                Thread {
                    try {
                        PanelApi.post(newCfg, "/api/profile", JSONObject().put("profile", profile))
                    } catch (_: Exception) {
                    }
                }.start()
            }
            .show()
    }
}
