package android.webkit

/** An error as the web view tells of one; only its own package may make them. */
class PageError(private val code: Int, private val words: String = "net::ERR") : WebResourceError() {
    override fun getErrorCode() = code
    override fun getDescription(): CharSequence = words
}
