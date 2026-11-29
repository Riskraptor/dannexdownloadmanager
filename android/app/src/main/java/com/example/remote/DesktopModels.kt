package com.example.remote

import kotlinx.serialization.Serializable

/**
 * Exact JSON payload shapes matching DDM desktop remote API (`crates/remote` & `docs/automation-api.schema.json`).
 */
@Serializable
data class PairRequest(
    val code: String,
    val name: String
)

@Serializable
data class PairResponse(
    val token: String,
    val id: String,
    val name: String
)

@Serializable
data class ApiErrorBody(
    val error: String = "",
    val code: String = "",
    val left: Int? = null
)

@Serializable
data class ListAnswer(
    val downloads: List<DesktopDownloadInfo> = emptyList(),
    val speed: Long = 0L,
    val queues: List<DesktopQueueInfo> = emptyList(),
    val categories: List<DesktopCategoryInfo> = emptyList(),
    val free: Long = 0L,
    val sent: List<DesktopSentFileInfo> = emptyList()
)

@Serializable
data class DesktopDownloadInfo(
    val id: String,
    val file: String,
    val url: String = "",
    val path: String = "",
    val status: String,
    val size: Long = 0L,
    val downloaded: Long = 0L,
    val speed: Long = 0L,
    val added: Long = 0L,
    val category: String = "",
    val error: String? = null
)

@Serializable
data class DesktopQueueInfo(
    val name: String,
    val running: Boolean = false,
    val ids: List<String> = emptyList()
)

@Serializable
data class DesktopCategoryInfo(
    val name: String,
    val extensions: List<String> = emptyList(),
    val folder: String = ""
)

@Serializable
data class DesktopSentFileInfo(
    val id: String,
    val name: String,
    val size: Long = 0L,
    val url: String
)

@Serializable
data class AddDownloadRequest(
    val url: String,
    val category: String? = null,
    val queue: String? = null,
    val start: Boolean = true
)

@Serializable
data class ActRequest(
    val action: String,
    val ids: List<String>
)

@Serializable
data class QueueControlRequest(
    val name: String,
    val start: Boolean
)

@Serializable
data class ShareRequest(
    val title: String? = null,
    val text: String? = null,
    val url: String? = null,
    val quality: String? = null,
    val category: String? = null,
    val start: Boolean = true
)

@Serializable
data class ShareResponse(
    val video: Boolean = false,
    val ok: Boolean = true
)

@Serializable
data class SentDoneRequest(
    val id: String
)

enum class ComputerConnectionState {
    CONNECTED,
    LOOKING,
    UNREACHABLE_NO_WIFI,
    UNREACHABLE_CLOSED_OR_OFF,
    FORGOTTEN_NOT_PAIRED,
    BUSY_NO_ANSWER
}

enum class VideoQualityOption(val wireValue: String) {
    ASK("ask"),
    BEST("best"),
    Q1080("1080"),
    Q720("720"),
    Q480("480"),
    AUDIO("audio"),
    MP3("mp3")
}
