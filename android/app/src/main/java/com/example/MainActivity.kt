package com.example

import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.example.remote.PairingLink
import com.example.ui.DannexApp
import com.example.ui.viewmodels.IncomingSharePayload

class MainActivity : ComponentActivity() {

    private var pendingShare by mutableStateOf<IncomingSharePayload?>(null)
    private var pendingPairLink by mutableStateOf<String?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        handleIncomingIntent(intent)

        val appContainer = (application as DdmApplication).container
        setContent {
            DannexApp(
                container = appContainer,
                incomingShare = pendingShare,
                onClearIncomingShare = { pendingShare = null },
                incomingPairLink = pendingPairLink,
                onClearIncomingPairLink = { pendingPairLink = null }
            )
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingIntent(intent)
    }

    private fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_SEND -> {
                val subject = intent.getStringExtra(Intent.EXTRA_SUBJECT)
                val text = intent.getStringExtra(Intent.EXTRA_TEXT)
                val streamUri = readParcelableUri(intent, Intent.EXTRA_STREAM)

                if (text != null && PairingLink.parse(text) != null) {
                    pendingPairLink = text
                    return
                }

                if (streamUri != null) {
                    val bytes = readTorrentBytes(streamUri)
                    if (bytes != null) {
                        pendingShare = IncomingSharePayload(
                            title = subject,
                            torrentBytes = bytes,
                            torrentFileName = streamUri.lastPathSegment?.substringAfterLast('/') ?: "download.torrent"
                        )
                        return
                    }
                }

                if (!text.isNullOrBlank()) {
                    pendingShare = IncomingSharePayload(
                        title = subject,
                        text = text,
                        url = extractFirstUrl(text)
                    )
                }
            }

            Intent.ACTION_VIEW -> {
                val data = intent.data ?: return
                val raw = data.toString()
                if (PairingLink.parse(raw) != null) {
                    pendingPairLink = raw
                    return
                }

                if (data.scheme.equals("magnet", ignoreCase = true)) {
                    pendingShare = IncomingSharePayload(
                        title = data.getQueryParameter("dn"),
                        url = raw
                    )
                    return
                }

                val bytes = readTorrentBytes(data)
                if (bytes != null) {
                    pendingShare = IncomingSharePayload(
                        torrentBytes = bytes,
                        torrentFileName = data.lastPathSegment?.substringAfterLast('/') ?: "download.torrent"
                    )
                }
            }
        }
    }

    private fun readParcelableUri(intent: Intent, key: String): Uri? {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            intent.getParcelableExtra(key, Uri::class.java)
        } else {
            @Suppress("DEPRECATION")
            intent.getParcelableExtra(key)
        }
    }

    private fun readTorrentBytes(uri: Uri): ByteArray? {
        return runCatching {
            contentResolver.openInputStream(uri)?.use { stream ->
                val bytes = stream.readBytes()
                if (bytes.size <= 10 * 1024 * 1024) bytes else null
            }
        }.getOrNull()
    }

    private fun extractFirstUrl(text: String): String? {
        val regex = Regex("""(https?://\S+|magnet:\?xt=\S+)""", RegexOption.IGNORE_CASE)
        return regex.find(text)?.value
    }
}
