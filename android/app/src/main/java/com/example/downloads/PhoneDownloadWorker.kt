package com.example.downloads

import android.content.ContentValues
import android.content.Context
import android.content.pm.ServiceInfo
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.PowerManager
import android.provider.DocumentsContract
import android.provider.MediaStore
import androidx.core.content.FileProvider
import androidx.core.net.toUri
import androidx.work.CoroutineWorker
import androidx.work.ForegroundInfo
import androidx.work.WorkerParameters
import com.example.DdmApplication
import com.example.data.DownloadSourceType
import com.example.data.PhoneDownloadEntity
import com.example.data.PhoneDownloadStatus
import com.example.naming.FileTypes
import com.example.naming.TitleFormatter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.RandomAccessFile
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicLong

/**
 * WorkManager worker running a single phone download as a `dataSync` foreground service.
 * Supports multi-connection byte-range transfers, segment-level crash/reboot resume,
 * cooperative global speed limiting, Wi-Fi-only gating, battery-saver awareness,
 * exponential retry backoff, and scoped-storage MediaStore / SAF output.
 */
class PhoneDownloadWorker(
    appContext: Context,
    params: WorkerParameters
) : CoroutineWorker(appContext, params) {

    private val json = Json { ignoreUnknownKeys = true }

    override suspend fun doWork(): Result = withContext(Dispatchers.IO) {
        val downloadId = inputData.getString(KEY_DOWNLOAD_ID) ?: return@withContext Result.failure()
        val app = applicationContext as? DdmApplication ?: return@withContext Result.failure()
        val container = app.container
        val dao = container.database.phoneDownloadDao()
        val settings = container.settingsRepository.settingsFlow.first()
        container.speedLimiter.setLimitKbps(settings.speedLimitKbps)

        var entity = dao.getById(downloadId) ?: return@withContext Result.failure()
        if (entity.statusEnum == PhoneDownloadStatus.PAUSED ||
            entity.statusEnum == PhoneDownloadStatus.COMPLETED
        ) {
            return@withContext Result.success()
        }

        // Check Wi-Fi-only rule before acquiring foreground service
        if (settings.wifiOnly && !isUnmeteredOrWifi()) {
            dao.updateStatus(downloadId, PhoneDownloadStatus.WAITING_WIFI.name)
            return@withContext Result.retry()
        }

        val notifId = downloadId.hashCode() and 0x7FFFFFFF
        setForeground(
            createForegroundInfo(
                notifId,
                container.notificationHelper.buildDownloadProgressNotification(
                    fileName = entity.fileName,
                    downloadedBytes = entity.downloadedBytes,
                    totalBytes = entity.totalBytes,
                    speedBytesPerSec = 0L
                )
            )
        )

        val desktopComputer = entity.desktopId?.let { container.database.pairedComputerDao().getById(it) }
        val httpClient = if (entity.sourceType == DownloadSourceType.SENT_FROM_DESKTOP.name && desktopComputer != null) {
            container.remoteClient.pinnedClientFor(desktopComputer)
        } else {
            defaultHttpClient
        }

        val partDir = File(applicationContext.filesDir, "downloads/parts").apply { mkdirs() }
        val partFile = if (entity.localPartPath.isNotBlank()) {
            File(entity.localPartPath)
        } else {
            File(partDir, "${entity.id}.part")
        }

        // Probe server metadata on first start or if totalBytes unknown
        dao.updateStatus(downloadId, PhoneDownloadStatus.CONNECTING.name)
        val probe = probeRemote(httpClient, entity)
        if (probe == null) {
            return@withContext handleFailureOrRetry(entity, dao, container.notificationHelper, notifId, "Unable to reach server")
        }

        val resolvedName = FileTypes.resolveFileName(
            url = probe.finalUrl,
            contentDisposition = probe.contentDisposition,
            contentType = probe.contentType,
            explicitName = if (entity.sourceType == DownloadSourceType.SENT_FROM_DESKTOP.name) entity.fileName else null
        )
        val resolvedTitle = TitleFormatter.niceTitle(entity.title.takeIf { it.isNotBlank() }, resolvedName)

        val powerManager = applicationContext.getSystemService(Context.POWER_SERVICE) as? PowerManager
        val isPowerSave = powerManager?.isPowerSaveMode == true
        val effectiveConnections = if (isPowerSave) 1 else settings.connectionsPerFile

        val existingSegments = runCatching {
            json.decodeFromString<List<DownloadSegment>>(entity.segmentsJson)
        }.getOrDefault(emptyList())

        val segments = if (existingSegments.isNotEmpty() &&
            probe.totalBytes == entity.totalBytes &&
            partFile.exists()
        ) {
            existingSegments
        } else {
            DownloadPlanner.planSegments(
                totalBytes = probe.totalBytes,
                requestedConnections = effectiveConnections,
                acceptsRanges = probe.acceptsRanges
            )
        }

        entity = entity.copy(
            finalUrl = probe.finalUrl,
            fileName = resolvedName,
            title = resolvedTitle,
            mimeType = probe.contentType.orEmpty(),
            localPartPath = partFile.absolutePath,
            totalBytes = probe.totalBytes,
            acceptsRanges = probe.acceptsRanges,
            etagOrLastModified = probe.etagOrLastModified.orEmpty(),
            connections = segments.size,
            segmentsJson = json.encodeToString(segments),
            status = PhoneDownloadStatus.DOWNLOADING.name,
            errorMessage = null,
            updatedAtMs = System.currentTimeMillis()
        )
        dao.upsert(entity)

        if (probe.totalBytes > 0L) {
            RandomAccessFile(partFile, "rw").use { raf ->
                if (raf.length() != probe.totalBytes) {
                    raf.setLength(probe.totalBytes)
                }
            }
        }

        // Execute multi-connection range download
        val mutableSegments = segments.toMutableList()
        val totalDownloadedCounter = AtomicLong(mutableSegments.sumOf { it.downloadedBytes })
        val windowBytes = AtomicLong(0L)
        var lastReportMs = System.currentTimeMillis()
        var currentSpeed = 0L

        val transferResult = runCatching {
            coroutineScope {
                val jobs = mutableSegments.indices.map { idx ->
                    async(Dispatchers.IO) {
                        val seg = mutableSegments[idx]
                        if (seg.isComplete) return@async

                        val reqBuilder = Request.Builder().url(entity.finalUrl)
                        if (entity.cookies.isNotBlank()) {
                            reqBuilder.header("Cookie", entity.cookies)
                        }
                        if (entity.acceptsRanges && seg.endByte >= seg.startByte) {
                            reqBuilder.header("Range", "bytes=${seg.currentOffset}-${seg.endByte}")
                            if (entity.etagOrLastModified.isNotBlank()) {
                                reqBuilder.header("If-Range", entity.etagOrLastModified)
                            }
                        }

                        httpClient.newCall(reqBuilder.build()).execute().use { resp ->
                            if (!resp.isSuccessful && resp.code != 206) {
                                throw IllegalStateException("HTTP ${resp.code}")
                            }
                            val body = resp.body ?: throw IllegalStateException("Empty response body")
                            val stream = body.byteStream()
                            val buffer = ByteArray(16 * 1024)
                            var segDownloaded = seg.downloadedBytes
                            var writeOffset = seg.startByte + segDownloaded

                            RandomAccessFile(partFile, "rw").use { raf ->
                                raf.seek(writeOffset)
                                while (true) {
                                    // Check pause / cancellation / Wi-Fi-only dynamically
                                    val latest = dao.getById(downloadId)
                                    if (latest == null || latest.statusEnum == PhoneDownloadStatus.PAUSED || isStopped) {
                                        throw PauseSignalException()
                                    }
                                    if (settings.wifiOnly && !isUnmeteredOrWifi()) {
                                        throw WifiRequiredException()
                                    }

                                    val read = stream.read(buffer)
                                    if (read == -1) break
                                    container.speedLimiter.acquire(read)
                                    raf.write(buffer, 0, read)
                                    writeOffset += read
                                    segDownloaded += read
                                    mutableSegments[idx] = seg.copy(downloadedBytes = segDownloaded)
                                    val totalNow = totalDownloadedCounter.addAndGet(read.toLong())
                                    val winNow = windowBytes.addAndGet(read.toLong())

                                    val nowMs = System.currentTimeMillis()
                                    val elapsed = nowMs - lastReportMs
                                    if (elapsed >= 500L) {
                                        synchronized(this@PhoneDownloadWorker) {
                                            val innerNow = System.currentTimeMillis()
                                            val innerElapsed = innerNow - lastReportMs
                                            if (innerElapsed >= 500L) {
                                                currentSpeed = (winNow * 1000L) / innerElapsed.coerceAtLeast(1L)
                                                windowBytes.set(0L)
                                                lastReportMs = innerNow
                                                // Persist segment offsets periodically so crash/reboot resume is exact
                                                val segJson = json.encodeToString(mutableSegments.toList())
                                                kotlinx.coroutines.runBlocking {
                                                    dao.updateProgress(
                                                        id = downloadId,
                                                        downloaded = totalNow,
                                                        total = entity.totalBytes,
                                                        speed = currentSpeed,
                                                        segmentsJson = segJson,
                                                        updatedAtMs = innerNow
                                                    )
                                                    if (settings.notificationsEnabled) {
                                                        setForegroundAsync(
                                                            createForegroundInfo(
                                                                notifId,
                                                                container.notificationHelper.buildDownloadProgressNotification(
                                                                    fileName = entity.fileName,
                                                                    downloadedBytes = totalNow,
                                                                    totalBytes = entity.totalBytes,
                                                                    speedBytesPerSec = currentSpeed
                                                                )
                                                            )
                                                        )
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                jobs.awaitAll()
            }
        }

        val finalTotalDownloaded = totalDownloadedCounter.get()
        dao.updateProgress(
            id = downloadId,
            downloaded = finalTotalDownloaded,
            total = if (entity.totalBytes > 0L) entity.totalBytes else finalTotalDownloaded,
            speed = 0L,
            segmentsJson = json.encodeToString(mutableSegments.toList())
        )

        transferResult.exceptionOrNull()?.let { ex ->
            return@withContext when (ex) {
                is PauseSignalException -> {
                    dao.updateStatus(downloadId, PhoneDownloadStatus.PAUSED.name)
                    Result.success()
                }
                is WifiRequiredException -> {
                    dao.updateStatus(downloadId, PhoneDownloadStatus.WAITING_WIFI.name)
                    Result.retry()
                }
                else -> handleFailureOrRetry(
                    entity.copy(downloadedBytes = finalTotalDownloaded),
                    dao,
                    container.notificationHelper,
                    notifId,
                    ex.message ?: "Download failed"
                )
            }
        }

        // Move completed file into MediaStore Downloads or user SAF folder
        val destUri = saveCompletedFile(
            partFile = partFile,
            fileName = entity.fileName,
            mimeType = entity.mimeType.ifBlank { "application/octet-stream" },
            customFolderUri = settings.downloadFolderUri
        )

        val completedEntity = entity.copy(
            downloadedBytes = partFile.length().takeIf { it > 0L } ?: finalTotalDownloaded,
            totalBytes = partFile.length().takeIf { it > 0L } ?: entity.totalBytes,
            speedBytesPerSec = 0L,
            destinationUri = destUri?.toString().orEmpty(),
            status = PhoneDownloadStatus.COMPLETED.name,
            errorMessage = null,
            updatedAtMs = System.currentTimeMillis()
        )
        dao.upsert(completedEntity)
        if (destUri != null && !destUri.toString().contains(partFile.absolutePath)) {
            partFile.delete()
        }

        // Acknowledge sent file completion to desktop DDM
        if (completedEntity.sourceType == DownloadSourceType.SENT_FROM_DESKTOP.name &&
            desktopComputer != null &&
            !completedEntity.sentId.isNullOrBlank()
        ) {
            container.remoteClient.markSentDone(desktopComputer, completedEntity.sentId)
        }

        if (settings.notificationsEnabled) {
            container.notificationHelper.notifyDownloadComplete(
                notificationId = notifId,
                fileName = completedEntity.fileName,
                isFromDesktop = completedEntity.sourceType == DownloadSourceType.SENT_FROM_DESKTOP.name,
                computerName = desktopComputer?.name,
                isApk = FileTypes.isApkFile(completedEntity.fileName),
                contentUri = destUri
            )
        }

        container.phoneDownloadManager.schedulePendingQueue()
        Result.success()
    }

    private suspend fun handleFailureOrRetry(
        entity: PhoneDownloadEntity,
        dao: com.example.data.PhoneDownloadDao,
        notificationHelper: NotificationHelper,
        notifId: Int,
        message: String
    ): Result {
        val nextAttempt = entity.retryCount + 1
        return if (nextAttempt <= MAX_RETRIES) {
            dao.upsert(
                entity.copy(
                    status = PhoneDownloadStatus.QUEUED.name,
                    retryCount = nextAttempt,
                    speedBytesPerSec = 0L,
                    errorMessage = message,
                    updatedAtMs = System.currentTimeMillis()
                )
            )
            delay(DownloadPlanner.retryDelayMillis(nextAttempt))
            Result.retry()
        } else {
            dao.upsert(
                entity.copy(
                    status = PhoneDownloadStatus.FAILED.name,
                    speedBytesPerSec = 0L,
                    errorMessage = message,
                    updatedAtMs = System.currentTimeMillis()
                )
            )
            notificationHelper.notifyDownloadFailed(notifId, entity.fileName)
            Result.failure()
        }
    }

    private data class RemoteProbe(
        val finalUrl: String,
        val totalBytes: Long,
        val acceptsRanges: Boolean,
        val contentDisposition: String?,
        val contentType: String?,
        val etagOrLastModified: String?
    )

    private fun probeRemote(client: OkHttpClient, entity: PhoneDownloadEntity): RemoteProbe? {
        val headReq = Request.Builder().url(entity.url).head().apply {
            if (entity.cookies.isNotBlank()) header("Cookie", entity.cookies)
        }.build()

        runCatching {
            client.newCall(headReq).execute().use { resp ->
                if (resp.isSuccessful) {
                    val len = resp.header("Content-Length")?.toLongOrNull() ?: -1L
                    val acceptRanges = resp.header("Accept-Ranges").equals("bytes", ignoreCase = true)
                    return RemoteProbe(
                        finalUrl = resp.request.url.toString(),
                        totalBytes = len,
                        acceptsRanges = acceptRanges,
                        contentDisposition = resp.header("Content-Disposition"),
                        contentType = resp.header("Content-Type"),
                        etagOrLastModified = resp.header("ETag") ?: resp.header("Last-Modified")
                    )
                }
            }
        }

        // Fallback GET with Range: bytes=0-0 for servers that reject HEAD
        val rangeReq = Request.Builder().url(entity.url).get().header("Range", "bytes=0-0").apply {
            if (entity.cookies.isNotBlank()) header("Cookie", entity.cookies)
        }.build()

        return runCatching {
            client.newCall(rangeReq).execute().use { resp ->
                if (!resp.isSuccessful && resp.code != 206) return@use null
                val contentRange = resp.header("Content-Range")
                val totalFromRange = contentRange?.substringAfterLast('/')?.toLongOrNull()
                val totalBytes = totalFromRange ?: resp.header("Content-Length")?.toLongOrNull() ?: -1L
                RemoteProbe(
                    finalUrl = resp.request.url.toString(),
                    totalBytes = totalBytes,
                    acceptsRanges = resp.code == 206 || resp.header("Accept-Ranges").equals("bytes", ignoreCase = true),
                    contentDisposition = resp.header("Content-Disposition"),
                    contentType = resp.header("Content-Type"),
                    etagOrLastModified = resp.header("ETag") ?: resp.header("Last-Modified")
                )
            }
        }.getOrNull()
    }

    private fun saveCompletedFile(
        partFile: File,
        fileName: String,
        mimeType: String,
        customFolderUri: String
    ): Uri? {
        if (!partFile.exists()) return null

        // Custom SAF folder selected by user
        if (customFolderUri.isNotBlank()) {
            runCatching {
                val treeUri = customFolderUri.toUri()
                val docId = DocumentsContract.getTreeDocumentId(treeUri)
                val parentDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
                val createdUri = DocumentsContract.createDocument(
                    applicationContext.contentResolver,
                    parentDocUri,
                    mimeType,
                    fileName
                )
                if (createdUri != null) {
                    applicationContext.contentResolver.openOutputStream(createdUri)?.use { out ->
                        partFile.inputStream().use { input -> input.copyTo(out) }
                    }
                    return createdUri
                }
            }
        }

        // Scoped Storage MediaStore.Downloads on Android 10+ (zero storage permissions needed)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, fileName)
                put(MediaStore.Downloads.MIME_TYPE, mimeType)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/DDM")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val resolver = applicationContext.contentResolver
            val inserted = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            if (inserted != null) {
                resolver.openOutputStream(inserted)?.use { out ->
                    partFile.inputStream().use { input -> input.copyTo(out) }
                }
                values.clear()
                values.put(MediaStore.Downloads.IS_PENDING, 0)
                resolver.update(inserted, values, null, null)
                return inserted
            }
        }

        // App-private fallback with FileProvider URI
        val finishedDir = File(applicationContext.filesDir, "downloads/completed").apply { mkdirs() }
        val finalFile = File(finishedDir, fileName)
        partFile.copyTo(finalFile, overwrite = true)
        return FileProvider.getUriForFile(
            applicationContext,
            "${applicationContext.packageName}.fileprovider",
            finalFile
        )
    }

    private fun isUnmeteredOrWifi(): Boolean {
        val cm = applicationContext.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            ?: return true
        val network = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(network) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) ||
            caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) ||
            caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
    }

    private fun createForegroundInfo(notifId: Int, notification: android.app.Notification): ForegroundInfo {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ForegroundInfo(notifId, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            ForegroundInfo(notifId, notification)
        }
    }

    private class PauseSignalException : Exception()
    private class WifiRequiredException : Exception()

    companion object {
        const val KEY_DOWNLOAD_ID = "download_id"
        private const val MAX_RETRIES = 4

        private val defaultHttpClient: OkHttpClient by lazy {
            OkHttpClient.Builder()
                .followRedirects(true)
                .followSslRedirects(true)
                .connectTimeout(15, TimeUnit.SECONDS)
                .readTimeout(30, TimeUnit.SECONDS)
                .build()
        }
    }
}
