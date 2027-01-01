package com.synra.app

import android.Manifest
import android.content.pm.PackageManager
import android.net.wifi.WifiManager
import android.os.Build
import android.widget.Button
import androidx.activity.result.contract.ActivityResultContracts
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.lifecycleScope
import com.synra.app.RequestAlerts
import com.synra.app.SynraApplication
import com.synra.app.bindings.MobileHost
import kotlinx.coroutines.*

/** The Activity owns a surface and a foreground Wi-Fi lock, never the profile. */
internal class WorkspaceSession(private val activity: MainActivity) : DefaultLifecycleObserver {
    private val app = activity.application as SynraApplication
    private var multicast: WifiManager.MulticastLock? = null
    private var connecting = false
    private var mounted = false
    private val permissions = activity.registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) { connect() }

    init {
        app.touch.exports.register(activity)
        activity.lifecycle.addObserver(this)
        activity.lifecycle.addObserver(app.touch)
        val missing = buildList {
            if (!allowed()) add(Manifest.permission.ACCESS_LOCAL_NETWORK)
            if (Build.VERSION.SDK_INT >= 33 &&
                activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
            ) add(Manifest.permission.POST_NOTIFICATIONS)
        }
        if (missing.isEmpty()) connect() else permissions.launch(missing.toTypedArray())
    }

    private fun allowed() = Build.VERSION.SDK_INT < 37 ||
        activity.checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED

    private fun retry(message: String, run: () -> Unit) {
        activity.setContentView(Button(activity).apply {
            text = message
            setOnClickListener { run() }
        })
    }

    private fun connect() {
        if (connecting || mounted) return
        if (!allowed()) {
            retry(activity.label("需要局域网权限才能发现设备，点此重试", "Allow local network access to find devices. Tap to retry.")) {
                permissions.launch(arrayOf(Manifest.permission.ACCESS_LOCAL_NETWORK))
            }
            return
        }
        connecting = true
        activity.lifecycleScope.launch {
            try {
                val owner = withContext(Dispatchers.IO) {
                    app.host().also { it.bindWorkspace(PanelClipboard(app), app.touch) }
                }
                app.alerts.observe(app, owner)
                if (activity.lifecycle.currentState.isAtLeast(androidx.lifecycle.Lifecycle.State.STARTED)) {
                    acquire()
                }
                activity.mount()
                mounted = true
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                retry(activity.label("无法启动设备服务，点此重试", "Could not start device services. Tap to retry.")) { connect() }
            } finally {
                connecting = false
            }
        }
    }

    private fun acquire() {
        if (multicast != null || !allowed()) return
        multicast = app.getSystemService(WifiManager::class.java)
            ?.createMulticastLock("synra-discovery")?.apply {
                setReferenceCounted(false)
                acquire()
            }
    }

    override fun onStart(owner: LifecycleOwner) {
        app.alerts.visible(true)
        if (mounted) acquire()
    }

    override fun onStop(owner: LifecycleOwner) {
        multicast?.release()
        multicast = null
        app.alerts.visible(activity.isChangingConfigurations)
    }
}

/** One read-only subscription survives surface loss. Notifications never carry a code or decision. */
internal class RequestObserver {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var alerts: RequestAlerts? = null
    private var foreground = false
    private var incoming: String? = null

    fun visible(value: Boolean) {
        foreground = value
        alerts?.update(if (foreground) null else incoming)
    }

    fun observe(app: SynraApplication, owner: MobileHost) {
        if (alerts != null) return
        alerts = RequestAlerts(app, MainActivity::class.java, R.drawable.synra_logo)
        scope.launch {
            val updates = owner.subscribe()
            try {
                while (true) {
                    val home = updates.nextSnapshot() ?: break
                    incoming = home.prompt
                    visible(foreground)
                }
            } finally {
                alerts?.update(null)
                updates.close()
                alerts = null
            }
        }
    }
}
