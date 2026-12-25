package com.synra.app

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.synra.app.bindings.*
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

data class RequestState(
    val deciding: Boolean = false,
    val failedRequest: String? = null,
)

class RequestsViewModel(app: Application) : AndroidViewModel(app) {
    private val owner = getApplication<SynraApplication>()
    private val state = MutableStateFlow(RequestState())
    val screen = state.asStateFlow()

    fun decide(epoch: String, row: IncomingTransfer, action: ReceiveAction) {
        if (state.value.deciding) return
        state.update { it.copy(deciding = true, failedRequest = null) }
        viewModelScope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val host = owner.host()
                    if (row.packageOffer) host.incomingPackage(epoch, row.token, action)
                    else host.incomingFile(epoch, row.token, action)
                }
            } catch (e: CancellationException) {
                throw e
            } catch (_: Exception) {
                state.update { it.copy(failedRequest = row.token) }
            } finally {
                state.update { it.copy(deciding = false) }
            }
        }
    }
}
