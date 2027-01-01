package com.synra.app

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build

private const val CHANNEL = "incoming"
private const val ALERT = 21

internal class RequestAlerts(private val app: Context, private val activity: Class<*>, private val icon: Int) {
    private val manager = app.getSystemService(NotificationManager::class.java)
    private var shown: String? = null

    init { manager.cancel(ALERT) }

    @Synchronized
    fun update(request: String?) {
        if (request == shown) return
        if (request == null) {
            manager.cancel(ALERT)
            shown = null
            return
        }
        if (Build.VERSION.SDK_INT >= 33 &&
            app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return
        if (!manager.areNotificationsEnabled()) return
        val open = PendingIntent.getActivity(
            app, 0, Intent(app, activity).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            }, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        val notification = if (Build.VERSION.SDK_INT >= 26) {
            manager.createNotificationChannel(NotificationChannel(CHANNEL, "待确认请求", NotificationManager.IMPORTANCE_DEFAULT))
            Notification.Builder(app, CHANNEL)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(app)
        }
        try {
            manager.notify(ALERT, notification.setSmallIcon(icon)
                .setContentTitle("Synra 有待确认的请求")
                .setContentText("打开应用核对来源和请求详情")
                .setVisibility(Notification.VISIBILITY_PRIVATE)
                .setContentIntent(open).setAutoCancel(true).build())
            shown = request
        } catch (_: SecurityException) {
            // Permission can change after the check. The foreground queue stays intact.
        }
    }
}
