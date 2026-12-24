package ke.co.kavangi.dannex.core

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Process
import androidx.core.content.FileProvider
import ke.co.kavangi.dannex.BuildConfig
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.DownloadState
import ke.co.kavangi.dannex.data.SettingsFile
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withContext
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Settings → Privacy and data → Share a report: what someone helping needs (the app's and
 * Android's versions, the settings, counts of downloads by state, what Android allows DDM, and
 * what DDM logged in this run), with what would say who the person is or what they download
 * taken out ([strip]): web addresses keep only their site, files their folder, keys and tokens,
 * network addresses, e-mail addresses and long ids go. The person picks where it goes.
 */
object SupportReport {
    private const val HIDDEN = "[hidden]"

    private val url = Regex("""\b(https?|ftp|wss?)://([^/\s"'<>?#]+)[^\s"'<>]*""", RegexOption.IGNORE_CASE)
    private val magnet = Regex("""magnet:\?[^\s"'<>]+""", RegexOption.IGNORE_CASE)
    private val content = Regex("""content://([^/\s"']+)/[^\s"']+""")
    private val bearer = Regex("""(?i)(bearer\s+)[A-Za-z0-9._~+/=-]+""")
    // A "Bearer" after the name is left to [bearer], which hides what follows it.
    private val secret = Regex("""(?i)\b(token|api[_-]?key|key|secret|password|passwd|pass|sig|signature|auth|authorization|cookie|session)(\s*[=:]\s*)(?!bearer\s)[^\s&;,"']+""")
    private val email = Regex("""[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}""")
    private val ipv4 = Regex("""\b(?!127\.0\.0\.1\b)(?:\d{1,3}\.){3}\d{1,3}\b""")
    private val ipv6 = Regex("""\[[0-9A-Fa-f:]{2,}(?:%\w+)?]|\b(?:[0-9A-Fa-f]{1,4}:){4,7}[0-9A-Fa-f]{1,4}\b""")
    // Names (and folders) may have spaces: everything up to the last slash, then the name to its extension.
    private val file = Regex("""(/(?:storage|sdcard|mnt|data)/[^"'\n]*/)[^/"'\n]+?\.[A-Za-z0-9]{1,8}\b""")
    private val hex = Regex("""\b[0-9A-Fa-f]{32,}\b""")
    private val longToken = Regex("""\b[A-Za-z0-9_+/=-]{40,}""")

    /** [line] with what could identify the person or their downloads taken out. */
    fun strip(line: String): String {
        var s = line
        s = magnet.replace(s, "magnet:$HIDDEN")
        s = url.replace(s) { m -> "${m.groupValues[1].lowercase()}://${m.groupValues[2].substringAfterLast('@').let { host -> if (ipv4.matches(host.substringBefore(':'))) "[address]" else host }}/…" }
        s = content.replace(s) { m -> "content://${m.groupValues[1]}/$HIDDEN" }
        s = bearer.replace(s) { m -> "${m.groupValues[1]}$HIDDEN" }
        s = secret.replace(s) { m -> "${m.groupValues[1]}${m.groupValues[2]}$HIDDEN" }
        s = email.replace(s, "[e-mail]")
        s = ipv6.replace(s, "[address]")
        s = ipv4.replace(s, "[address]")
        s = file.replace(s) { m -> "${m.groupValues[1]}[file]" }
        s = hex.replace(s, "[id]")
        s = longToken.replace(s, HIDDEN)
        return s
    }

    /** The report's text. */
    suspend fun build(g: Graph): String = withContext(Dispatchers.IO) {
        val c = g.context
        val s = g.settings.current()
        val downloads = g.db.downloads().observe().first()
        val byState = DownloadState.entries.associateWith { st -> downloads.count { it.state == st } }.filterValues { it > 0 }
        val net = g.network.state.value
        val free = runCatching { g.storage.free(g.storage.folder(s).dir) }.getOrDefault(-1)
        buildString {
            appendLine("Dannex for Android: report for support")
            appendLine("Made ${SimpleDateFormat("yyyy-MM-dd HH:mm Z", Locale.ROOT).format(Date())}")
            appendLine("Version ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE}), Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT}), ${Build.MANUFACTURER} ${Build.MODEL}")
            appendLine()
            appendLine("Downloads: " + byState.entries.joinToString(", ") { "${it.key.name.lowercase()} ${it.value}" }.ifEmpty { "none" })
            appendLine("Torrents: ${g.torrents.torrents.value.size}, computers paired: ${g.computers.list.value.size}")
            appendLine("Notifications allowed: ${g.notices.allowed()}, background allowed: ${!SystemPages.batteryRestricted(c)}")
            appendLine("Network: connected ${net.connected}, unmetered ${net.unmetered}, roaming ${net.roaming}, local ${net.local}, vpn ${net.vpn}")
            appendLine("Free where downloads go: ${if (free >= 0) Formats(c).size(free) else "unknown"}")
            appendLine()
            appendLine("Settings:")
            appendLine(SettingsFile.export(s, g.browserSettings.current()))
            appendLine()
            appendLine("Log of this run (newest last):")
            log().forEach { appendLine(strip(it)) }
        }
    }

    /** What DDM's own process logged (an app may read its own lines without any permission). */
    private fun log(): List<String> = runCatching {
        val p = ProcessBuilder("logcat", "-d", "-v", "time", "-t", "3000", "--pid=${Process.myPid()}").redirectErrorStream(true).start()
        p.inputStream.bufferedReader().use { it.readLines() }.also { p.waitFor() }
    }.getOrDefault(emptyList())

    /** Write the report and hand it to the app the person picks (mail, a chat, a file). */
    fun share(context: Context, text: String) {
        val dir = File(context.cacheDir, "reports").apply { mkdirs() }
        dir.listFiles()?.forEach { it.delete() }
        val f = File(dir, "dannex-report.txt").apply { writeText(text) }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.files", f)
        val send = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_STREAM, uri)
            putExtra(Intent.EXTRA_SUBJECT, context.getString(R.string.report_subject, BuildConfig.VERSION_NAME))
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        context.startActivity(Intent.createChooser(send, context.getString(R.string.setting_report)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }
}
