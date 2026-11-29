package com.example

import android.app.Application
import com.example.data.AppDatabase
import com.example.data.SettingsRepository
import com.example.downloads.NotificationHelper
import com.example.downloads.PhoneDownloadManager
import com.example.downloads.SpeedLimiter
import com.example.remote.DesktopRemoteClient
import com.example.remote.DesktopRepository
import com.example.remote.NsdDiscoveryManager
import com.example.remote.TokenVault
import com.example.torrent.LibtorrentController
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob

class AppContainer(application: Application) {
    val appScope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    val database = AppDatabase.build(application)
    val settingsRepository = SettingsRepository(application)
    val notificationHelper = NotificationHelper(application).apply { ensureChannels() }
    val speedLimiter = SpeedLimiter()
    val tokenVault = TokenVault()
    val remoteClient = DesktopRemoteClient(tokenVault)

    val phoneDownloadManager = PhoneDownloadManager(
        context = application,
        dao = database.phoneDownloadDao(),
        settingsRepository = settingsRepository,
        scope = appScope
    )

    val nsdDiscovery = NsdDiscoveryManager(
        context = application,
        pairedComputerDao = database.pairedComputerDao(),
        scope = appScope
    )

    val desktopRepository = DesktopRepository(
        context = application,
        pairedComputerDao = database.pairedComputerDao(),
        remoteClient = remoteClient,
        tokenVault = tokenVault,
        nsdDiscovery = nsdDiscovery,
        scope = appScope,
        onSentFilesDiscovered = { computer, sentFiles ->
            phoneDownloadManager.enqueueSentFilesFromDesktop(computer, sentFiles)
        }
    )

    val torrentController = LibtorrentController(
        context = application,
        torrentDao = database.torrentRecordDao(),
        settingsRepository = settingsRepository,
        scope = appScope
    )
}

class DdmApplication : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        container = AppContainer(this)
        container.phoneDownloadManager.schedulePendingQueue()
    }
}
