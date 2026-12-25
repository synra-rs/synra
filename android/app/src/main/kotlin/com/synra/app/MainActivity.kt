package com.synra.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.ReportDrawnWhen
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle

class MainActivity : ComponentActivity() {
    private val model by viewModels<HomeViewModel>()
    private val plugins by viewModels<PluginViewModel>()
    private val requests by viewModels<RequestsViewModel>()
    private var allowed by mutableStateOf(false)
    private var multicast: WifiManager.MulticastLock? = null
    private val created = SystemClock.elapsedRealtime()
    private val permission = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { refreshPermission() }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        if (savedInstanceState == null) receive(intent)
        allowed = canDiscover()
        setContent {
            val screen by model.screen.collectAsStateWithLifecycle()
            ReportDrawnWhen { screen.home != null }
            SynraScreen(screen, allowed, plugins, requests, model) {
                if (Build.VERSION.SDK_INT >= 37) {
                    permission.launch(Manifest.permission.ACCESS_LOCAL_NETWORK)
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        receive(intent)
    }

    private fun receive(intent: Intent) {
        if (!model.links.receive(intent) && !plugins.shared.receive(intent)) {
            plugins.external.receive(intent)
        }
    }

    private fun canDiscover() = Build.VERSION.SDK_INT < 37 ||
        checkSelfPermission(Manifest.permission.ACCESS_LOCAL_NETWORK) == PackageManager.PERMISSION_GRANTED

    private fun refreshPermission() {
        allowed = canDiscover()
        if (!allowed) return
        if (multicast == null) {
            val wifi = applicationContext.getSystemService(WifiManager::class.java)
            multicast = wifi?.createMulticastLock("synra-discovery")?.apply {
                setReferenceCounted(false)
                acquire()
            }
        }
        model.connect()
        plugins.resume()
    }

    override fun onStart() {
        super.onStart()
        model.showing(true)
        refreshPermission()
    }

    override fun onStop() {
        model.showing(isChangingConfigurations)
        plugins.hide()
        multicast?.release()
        multicast = null
        super.onStop()
    }

    override fun reportFullyDrawn() {
        super.reportFullyDrawn()
        Log.i("SynraStartup", "homeReadyMs=" + (SystemClock.elapsedRealtime() - created))
    }
}
