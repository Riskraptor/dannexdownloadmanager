package com.example.downloads

import android.content.Context
import androidx.core.net.toUri
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.workDataOf
import com.example.data.DownloadSourceType
import com.example.data.PairedComputerEntity
import com.example.data.PhoneDownloadDao
import com.example.data.PhoneDownloadEntity
import com.example.data.PhoneDownloadStatus
import com.example.data.SettingsRepository
import com.example.naming.FileTypes
import com.example.naming.TitleFormatter
import com.example.remote.DesktopSentFileInfo
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import java.io.File
import java.util.UUID
import java.util.concurrent.TimeUnit

/**
 * Coordinates the phone's download queue (`maxConcurrentFiles`), enqueueing HTTP/HTTPS downloads
 * and files sent from paired DDM computers into Room + WorkManager.
 */
class PhoneDownloadManager(
    private val context: Context,
    private val dao: PhoneDownloadDao,
    private val settingsRepository: SettingsRepository,
    private val scope: CoroutineScope
) {
    val downloads: StateFlow<List<PhoneDownloadEntity>> = dao.observeAll()
        .stateIn(scope, SharingStarted.Eagerly, emptyList())

    private val workManager: WorkManager by lazy { WorkManager.getInstance(context) }

    fun enqueueHttpDownload(
        url: String,
        title: String? = null,
        cookies: String = "",
        startImmediately: Boolean = true
    ) {
        scope.launch(Dispatchers.IO) {
            val settings = settingsRepository.settingsFlow.first()
            val fileName = FileTypes.resolveFileName(
                url = url,
                contentDisposition = null,
                contentType = null
            )
            val entity = PhoneDownloadEntity(
                id = UUID.randomUUID().toString(),
                url = url,
                finalUrl = url,
                fileName = fileName,
                title = TitleFormatter.niceTitle(title, fileName),
                status = if (startImmediately) PhoneDownloadStatus.QUEUED.name else PhoneDownloadStatus.PAUSED.name,
                connections = settings.connectionsPerFile,
                cookies = cookies,
                sourceType = DownloadSourceType.HTTP.name
            )
            dao.upsert(entity)
            if (startImmediately) {
                schedulePendingQueue()
            }
        }
    }

    fun enqueueSentFilesFromDesktop(
        computer: PairedComputerEntity,
        sentFiles: List<DesktopSentFileInfo>
    ) {
        scope.launch(Dispatchers.IO) {
            val settings = settingsRepository.settingsFlow.first()
            val baseUrl = if (computer.host.contains(':') && !computer.host.startsWith('[')) {
                "https://[${computer.host}]:${computer.port}"
            } else {
                "https://${computer.host}:${computer.port}"
            }

            var addedAny = false
            for (sent in sentFiles) {
                val existing = dao.findBySentId(computer.id, sent.id)
                if (existing != null) continue

                val fullUrl = if (sent.url.startsWith("http")) sent.url
                else "$baseUrl${if (sent.url.startsWith('/')) sent.url else "/${sent.url}"}"

                val cleanName = FileTypes.sanitizeFileName(sent.name).ifBlank { "sent_file" }
                val entity = PhoneDownloadEntity(
                    id = UUID.randomUUID().toString(),
                    url = fullUrl,
                    finalUrl = fullUrl,
                    fileName = cleanName,
                    title = TitleFormatter.niceTitle(null, cleanName),
                    totalBytes = sent.size,
                    status = PhoneDownloadStatus.QUEUED.name,
                    connections = settings.connectionsPerFile,
                    sourceType = DownloadSourceType.SENT_FROM_DESKTOP.name,
                    desktopId = computer.id,
                    sentId = sent.id
                )
                dao.upsert(entity)
                addedAny = true
            }
            if (addedAny) {
                schedulePendingQueue()
            }
        }
    }

    fun pause(id: String) {
        scope.launch(Dispatchers.IO) {
            dao.updateStatus(id, PhoneDownloadStatus.PAUSED.name)
            workManager.cancelUniqueWork(workNameFor(id))
            schedulePendingQueue()
        }
    }

    fun resume(id: String) {
        scope.launch(Dispatchers.IO) {
            val item = dao.getById(id) ?: return@launch
            dao.upsert(
                item.copy(
                    status = PhoneDownloadStatus.QUEUED.name,
                    errorMessage = null,
                    retryCount = 0,
                    updatedAtMs = System.currentTimeMillis()
                )
            )
            schedulePendingQueue()
        }
    }

    fun delete(id: String, deleteFile: Boolean) {
        scope.launch(Dispatchers.IO) {
            val item = dao.getById(id)
            workManager.cancelUniqueWork(workNameFor(id))
            if (item != null && item.localPartPath.isNotBlank()) {
                runCatching { File(item.localPartPath).delete() }
            }
            if (deleteFile && item != null && item.destinationUri.isNotBlank()) {
                runCatching {
                    val uri = item.destinationUri.toUri()
                    context.contentResolver.delete(uri, null, null)
                }
            }
            dao.deleteById(id)
            schedulePendingQueue()
        }
    }

    fun schedulePendingQueue() {
        scope.launch(Dispatchers.IO) {
            val settings = settingsRepository.settingsFlow.first()
            val items = dao.getRunnableOrWaiting()
            val activeCount = items.count {
                it.statusEnum == PhoneDownloadStatus.DOWNLOADING ||
                    it.statusEnum == PhoneDownloadStatus.CONNECTING
            }
            val slotsAvailable = (settings.maxConcurrentFiles - activeCount).coerceAtLeast(0)
            val queued = items.filter {
                it.statusEnum == PhoneDownloadStatus.QUEUED ||
                    it.statusEnum == PhoneDownloadStatus.WAITING_WIFI
            }

            val networkConstraint = if (settings.wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED
            val constraints = Constraints.Builder()
                .setRequiredNetworkType(networkConstraint)
                .build()

            queued.take(slotsAvailable).forEach { item ->
                val workRequest = OneTimeWorkRequestBuilder<PhoneDownloadWorker>()
                    .setInputData(workDataOf(PhoneDownloadWorker.KEY_DOWNLOAD_ID to item.id))
                    .setConstraints(constraints)
                    .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 5, TimeUnit.SECONDS)
                    .build()

                workManager.enqueueUniqueWork(
                    workNameFor(item.id),
                    ExistingWorkPolicy.KEEP,
                    workRequest
                )
            }
        }
    }

    private fun workNameFor(id: String) = "ddm_download_$id"
}
