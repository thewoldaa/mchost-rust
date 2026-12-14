package com.mchost.panel

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder

/**
 * Foreground service: menjaga proses aplikasi tetap hidup di background
 * selama panel/server dikelola dari HP ini (Play dari aplikasi).
 * Notifikasinya punya aksi Stop yang mengirim `stop` sopan ke server
 * lewat API panel sebelum service berhenti.
 */
class PanelService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            Thread {
                try {
                    PanelApi.post(Prefs.load(this), "/api/stop")
                } catch (_: Exception) {
                }
                stopSelf()
            }.start()
            return START_NOT_STICKY
        }
        val notif = buildNotification()
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(NOTIF_ID, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(NOTIF_ID, notif)
        }
        return START_STICKY
    }

    private fun buildNotification(): Notification {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= 26) {
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_ID, "mchost panel", NotificationManager.IMPORTANCE_LOW)
            )
        }
        val openIntent = PendingIntent.getActivity(
            this, 0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val stopIntent = PendingIntent.getService(
            this, 1,
            Intent(this, PanelService::class.java).setAction(ACTION_STOP),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        // minSdk 26: Notification.Builder dengan channel selalu tersedia.
        val builder = Notification.Builder(this, CHANNEL_ID)
        return builder
            .setSmallIcon(android.R.drawable.ic_dialog_info)
            .setContentTitle("mchost panel aktif")
            .setContentText("Server dikelola dari aplikasi ini — ketuk untuk membuka panel")
            .setOngoing(true)
            .setContentIntent(openIntent)
            .addAction(Notification.Action.Builder(null, "Stop server", stopIntent).build())
            .build()
    }

    companion object {
        const val ACTION_STOP = "com.mchost.panel.STOP"
        private const val CHANNEL_ID = "mchost_panel"
        private const val NOTIF_ID = 4201

        fun start(ctx: Context) {
            val i = Intent(ctx, PanelService::class.java)
            if (Build.VERSION.SDK_INT >= 26) ctx.startForegroundService(i) else ctx.startService(i)
        }

        fun stop(ctx: Context) {
            ctx.stopService(Intent(ctx, PanelService::class.java))
        }
    }
}
