package com.mchost.panel

import android.content.Context
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

/** Konfigurasi panel: host/port/token disimpan lokal di HP (SharedPreferences). */
data class PanelConfig(val host: String, val port: Int, val token: String) {
    fun baseUrl(): String = "http://$host:$port"
    fun panelUrl(): String =
        if (token.isEmpty()) baseUrl() + "/" else baseUrl() + "/?t=" + token
}

object Prefs {
    private const val NAME = "mchost_panel"

    fun load(ctx: Context): PanelConfig {
        val p = ctx.getSharedPreferences(NAME, Context.MODE_PRIVATE)
        return PanelConfig(
            host = p.getString("host", "127.0.0.1") ?: "127.0.0.1",
            port = p.getInt("port", 8787),
            token = p.getString("token", "") ?: "",
        )
    }

    fun save(ctx: Context, cfg: PanelConfig) {
        ctx.getSharedPreferences(NAME, Context.MODE_PRIVATE).edit()
            .putString("host", cfg.host)
            .putInt("port", cfg.port)
            .putString("token", cfg.token)
            .apply()
    }
}

/** GET dari API panel mchost dengan header token. Mengembalikan Pair(status, body). */
fun panelGet(cfg: PanelConfig, path: String): Pair<Int, String> {
    val conn = (URL(cfg.baseUrl() + path).openConnection() as HttpURLConnection).apply {
        requestMethod = "GET"
        connectTimeout = 10_000
        readTimeout = 30_000
        if (cfg.token.isNotEmpty()) setRequestProperty("X-MCHOST-Token", cfg.token)
    }
    val code = conn.responseCode
    val text = (if (code in 200..299) conn.inputStream else conn.errorStream)
        ?.readBytes()?.toString(Charsets.UTF_8) ?: ""
    conn.disconnect()
    return code to text
}

/** POST JSON ke API panel mchost dengan header token. Mengembalikan Pair(status, body). */
object PanelApi {
    fun post(cfg: PanelConfig, path: String, body: JSONObject = JSONObject()): Pair<Int, String> {
        val conn = (URL(cfg.baseUrl() + path).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            connectTimeout = 10_000
            readTimeout = 30_000
            doOutput = true
            setRequestProperty("Content-Type", "application/json")
            if (cfg.token.isNotEmpty()) setRequestProperty("X-MCHOST-Token", cfg.token)
        }
        conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
        val code = conn.responseCode
        val text = (if (code in 200..299) conn.inputStream else conn.errorStream)
            ?.readBytes()?.toString(Charsets.UTF_8) ?: ""
        conn.disconnect()
        return code to text
    }
}
