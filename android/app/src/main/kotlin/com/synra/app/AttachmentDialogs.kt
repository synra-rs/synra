package com.synra.app

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import com.synra.app.bindings.FileOffer
import com.synra.app.bindings.FilePicker

@Composable
internal fun SelectAttachment(picker: FilePicker, result: (FilePicker, android.net.Uri?) -> Unit) {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        result(picker, it)
    }
    var launched by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(picker.token) {
        if (!launched) {
            launched = true
            try {
                launcher.launch(arrayOf("*/*"))
            } catch (_: android.content.ActivityNotFoundException) {
                result(picker, null)
            }
        }
    }
}

@Composable
internal fun ConfirmAttachment(offer: FileOffer, error: String?, decide: (FileOffer, Boolean) -> Unit) {
    OutgoingDialog(
        offer.token, "允许插件发送此文件？", "发送文件",
        offer.peerName, offer.peerId, error, { decide(offer, it) }, encrypted = true,
    ) {
        Text(offer.pluginId, style = MaterialTheme.typography.bodySmall)
        Text(offer.label, style = MaterialTheme.typography.titleMedium)
        Text("${offer.size} 字节")
        Text("仅允许此次发送，对方仍需确认接收。")
    }
}
