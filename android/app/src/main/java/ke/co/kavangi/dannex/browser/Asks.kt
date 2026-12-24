package ke.co.kavangi.dannex.browser

import android.net.Uri
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** What a site may ask to use. */
enum class Use { LOCATION, CAMERA, MICROPHONE, PROTECTED_VIDEO }

/**
 * Something the browser asks the person, one after another. Whatever happens, each is answered
 * once: a page waits for it.
 */
sealed class BrowserAsk(val tab: Tab?) {
    private var answered = false

    /** Runs [f] unless this was answered already. */
    protected fun once(f: () -> Unit) {
        if (!answered) {
            answered = true
            f()
        }
    }

    /** Closed without an answer (the sheet swept away, the tab closed). */
    abstract fun dismissed()
}

/** Save this file? (its name, size, folder) [nameless]: its page made it, and hasn't said what it is called. */
class AskSave(tab: Tab?, val file: PendingFile, private val nameless: Boolean = false, private val onDropped: () -> Unit = {}) : BrowserAsk(tab) {
    /** What its page called it after all, once the person was asked already. */
    var called by mutableStateOf<String?>(null)
        private set

    val name: String get() = called ?: file.name

    /** The page's name for the file at [url]; false when it isn't this one, or this one has a name. */
    fun calls(url: String, name: String): Boolean {
        if (!nameless || called != null || file.url != url) return false
        called = name
        return true
    }

    fun taken() = once {}
    override fun dismissed() = once(onDropped)
}

/** May [origin] use these? [by]: the page's own question, which it may take back; [remember]: keep the answer for the site. */
class AskUse(tab: Tab?, val origin: String, val uses: Set<Use>, val by: Any? = null, private val answer: (allowed: Boolean, remember: Boolean) -> Unit) : BrowserAsk(tab) {
    fun reply(allowed: Boolean, remember: Boolean) = once { answer(allowed, remember) }
    override fun dismissed() = reply(false, false)
}

/** A link leaves for another app ([app]: its name when the phone tells it). */
class AskLeave(tab: Tab?, val from: String?, val app: String?, val link: String, private val go: () -> Unit, private val stay: () -> Unit) : BrowserAsk(tab) {
    fun leave() = once(go)
    override fun dismissed() = once(stay)
}

/** A magnet link was tapped ([name]: what it calls its torrent). */
class AskMagnet(tab: Tab?, val link: String, val name: String?) : BrowserAsk(tab) {
    override fun dismissed() = Unit
}

/** The page at [host] says something, or wants an answer. */
class AskPage(tab: Tab?, val host: String?, val text: String, val kind: Kind, val given: String = "", val again: Boolean = false, private val answer: (String?) -> Unit) :
    BrowserAsk(tab) {
    enum class Kind { SAYS, CONFIRM, PROMPT, LEAVE }

    /** [text]: the answer (empty for a plain yes); null: no. */
    fun reply(text: String?) = once { answer(text) }
    override fun dismissed() = reply(null)
}

/** A site wants a name and a password before it shows anything (never kept by Dannex). */
class AskSignIn(tab: Tab?, val host: String, val secure: Boolean, private val answer: (name: String, password: String) -> Unit, private val no: () -> Unit) : BrowserAsk(tab) {
    fun reply(name: String, password: String) = once { answer(name, password) }
    override fun dismissed() = once(no)
}

/** The page asks for files of the phone: Android's own picker answers. */
class AskFiles(tab: Tab?, val params: WebChromeClient.FileChooserParams, private val answer: ValueCallback<Array<Uri>>) : BrowserAsk(tab) {
    fun reply(files: Array<Uri>?) = once { answer.onReceiveValue(files) }
    override fun dismissed() = reply(null)
}

/** What was held down in a page: a link, a picture, or both. */
class AskHeld(tab: Tab, val held: Held) : BrowserAsk(tab) {
    override fun dismissed() = Unit
}

data class Held(val link: String? = null, val text: String? = null, val picture: String? = null)
