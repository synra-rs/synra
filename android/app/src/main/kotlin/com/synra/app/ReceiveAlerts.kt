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
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalContext

private const val CHANNEL = "incoming"
private const val ALERT = 21

internal class ReceiveAlerts(private val app: Context) {
    private val manager = app.getSystemService(NotificationManager::class.java)
    private var shown: String? = null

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
            app, 0, Intent(app, MainActivity::class.java).apply {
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
            manager.notify(ALERT, notification.setSmallIcon(R.drawable.ic_folder)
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

@Composable
internal fun NotificationSettings() {
    val context = LocalContext.current
    val manager = context.getSystemService(NotificationManager::class.java)
    var enabled by remember { mutableStateOf(manager.areNotificationsEnabled()) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { enabled = it }
    androidx.lifecycle.compose.LifecycleEventEffect(androidx.lifecycle.Lifecycle.Event.ON_RESUME) {
        enabled = manager.areNotificationsEnabled()
    }
    Text(if (enabled) "后台有待确认请求时发送通知" else "通知已关闭，回到应用后可处理请求")
    SynraOutline({
        if (Build.VERSION.SDK_INT >= 33 && !enabled &&
            context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            permission.launch(Manifest.permission.POST_NOTIFICATIONS)
        } else {
            context.startActivity(Intent(android.provider.Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                android.net.Uri.parse("package:${context.packageName}")))
        }
    }) { Text(if (enabled) "系统通知设置" else "允许通知") }
}
