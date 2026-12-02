package ke.co.kavangi.dannex.ui.settings

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.documentfile.provider.DocumentFile
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.Settings
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.DialogButton
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.NavRow
import ke.co.kavangi.dannex.ui.oneui.OneDialog
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SwitchRow
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.launch

/**
 * Where files go, each picked with Android's folder picker (a memory card among the places it
 * offers): the phone's downloads, the files computers send, and videos, music and apps apart
 * when the person wants them apart. A folder that can't be written to any more says so here.
 */
@Composable
fun FoldersCard(s: Settings) {
    val g = rememberGraph()
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var picking by rememberSaveable { mutableStateOf<String?>(null) }
    var choosing by remember { mutableStateOf<String?>(null) }
    val lost = remember(s) { g.storage.lostFolders(s) }
    val sameAsDownloads = stringResource(R.string.folder_same_as_downloads)
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        val which = picking
        picking = null
        if (uri == null || which == null) return@rememberLauncherForActivityResult
        runCatching {
            context.contentResolver.takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        }
        val label = DocumentFile.fromTreeUri(context, uri)?.name ?: uri.lastPathSegment.orEmpty()
        scope.launch {
            when (which) {
                "downloads" -> g.settings.setFolder(uri.toString(), label)
                "received" -> g.settings.setReceived(uri.toString(), label)
                else -> g.settings.setKindFolder(which, uri.toString(), label)
            }
        }
    }
    fun pick(which: String, at: Uri? = null) {
        picking = which
        picker.launch(at)
    }
    // A memory card in the phone: offered by name, the picker opening on it (Android 8 and later).
    val card = remember { memoryCard(context) }
    val default = stringResource(R.string.setting_folder_default)
    Card {
        if (lost.isNotEmpty()) {
            OneRow(
                title = stringResource(R.string.folder_lost_title, lost.joinToString(", ")),
                summary = stringResource(R.string.folder_lost_text),
                leading = { IconBadge(Icons.Rounded.Warning, Ddm.colors.bad) },
            )
        }
        NavRow(
            stringResource(R.string.setting_folder),
            s.folderLabel.ifEmpty { default },
            leading = { IconBadge(Icons.Rounded.Download, Ddm.colors.accent) },
        ) { choosing = "downloads" }
        NavRow(stringResource(R.string.setting_received_folder), s.receivedLabel.ifEmpty { sameAsDownloads }) { choosing = "received" }
        NavRow(stringResource(R.string.setting_videos_folder), s.kindFolders["video"]?.second ?: sameAsDownloads) { choosing = "video" }
        NavRow(stringResource(R.string.setting_music_folder), s.kindFolders["music"]?.second ?: sameAsDownloads) { choosing = "music" }
        NavRow(stringResource(R.string.setting_apps_folder), s.kindFolders["apps"]?.second ?: sameAsDownloads) { choosing = "apps" }
        SwitchRow(stringResource(R.string.setting_ask_folder), s.askFolder, { v -> scope.launch { g.settings.setAskFolder(v) } },
            summary = stringResource(R.string.setting_ask_folder_summary))
    }
    choosing?.let { which ->
        OneDialog(
            onDismiss = { choosing = null },
            title = stringResource(R.string.folder_choose_title),
            buttons = listOf(
                DialogButton(stringResource(if (which == "downloads") R.string.folder_use_default else R.string.folder_use_same)) {
                    choosing = null
                    scope.launch {
                        when (which) {
                            "downloads" -> g.settings.setFolder("", "")
                            "received" -> g.settings.setReceived("", "")
                            else -> g.settings.setKindFolder(which, "", "")
                        }
                    }
                },
                DialogButton(stringResource(R.string.folder_pick)) {
                    choosing = null
                    pick(which)
                },
            ) + listOfNotNull(
                card?.let { (name, root) ->
                    DialogButton(name) {
                        choosing = null
                        pick(which, root)
                    }
                },
            ),
            text = stringResource(R.string.folder_choose_text),
        )
    }
}

/** The phone's memory card when one is in (its name, and its root for the picker), or null. */
private fun memoryCard(context: android.content.Context): Pair<String, Uri?>? {
    if (android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.N) return null
    val sm = context.getSystemService(android.os.storage.StorageManager::class.java) ?: return null
    val v = sm.storageVolumes.firstOrNull { it.isRemovable && it.state == android.os.Environment.MEDIA_MOUNTED } ?: return null
    val uuid = v.uuid ?: return null
    val root = android.provider.DocumentsContract.buildDocumentUri("com.android.externalstorage.documents", "$uuid:")
    return v.getDescription(context) to root
}
