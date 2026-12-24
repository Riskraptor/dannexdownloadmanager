package ke.co.kavangi.dannex.browser

import android.annotation.SuppressLint
import android.content.Context
import android.content.MutableContextWrapper
import android.os.SystemClock
import android.view.MotionEvent
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.webkit.WebView
import androidx.core.view.inputmethod.EditorInfoCompat

/**
 * A tab's web view. It is made with a context of its own whose base is changed to the window it
 * shows in (and back to the app's): so a turned phone, or a walk through the app's other tabs,
 * loses nothing of the page. It tells of its scrolling, and whether a finger was in it.
 */
@SuppressLint("ViewConstructor", "SetJavaScriptEnabled")
class PageView(val window: MutableContextWrapper) : WebView(window) {
    constructor(context: Context) : this(MutableContextWrapper(context))

    /** `dy`, where it is now, how far it can go, whether a finger did it. */
    var onScroll: ((Int, Int, Int, Boolean) -> Unit)? = null
    var onSize: (() -> Unit)? = null
    var onTouch: (() -> Unit)? = null

    /** A private tab's: the keyboard learns nothing from what is typed. */
    var quietKeyboard = false

    private var down = false
    private var liftAtDown = 0f
    private var flungUntil = 0L

    /** How far the page can be scrolled, in pixels. */
    val range: Int get() = (computeVerticalScrollRange() - computeVerticalScrollExtent()).coerceAtLeast(0)

    /** The page's whole height, in pixels. */
    val pageHeight: Int get() = computeVerticalScrollRange()

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                down = true
                liftAtDown = translationY
                onTouch?.invoke()
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                down = false
                // It runs on for a moment after a quick swipe.
                flungUntil = SystemClock.uptimeMillis() + FLING_MS
                onTouch?.invoke()
            }
        }
        // The page slides with the bars while a finger is on it: the finger is told from where the
        // page was when it came down, else the sliding itself would count as scrolling.
        event.offsetLocation(0f, translationY - liftAtDown)
        return super.onTouchEvent(event)
    }

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? = super.onCreateInputConnection(outAttrs).also {
        if (quietKeyboard) outAttrs.imeOptions = outAttrs.imeOptions or EditorInfoCompat.IME_FLAG_NO_PERSONALIZED_LEARNING
    }

    override fun onScrollChanged(l: Int, t: Int, oldl: Int, oldt: Int) {
        super.onScrollChanged(l, t, oldl, oldt)
        onScroll?.invoke(t - oldt, t, range, down || SystemClock.uptimeMillis() < flungUntil)
    }

    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) {
        super.onSizeChanged(w, h, ow, oh)
        onSize?.invoke()
    }

    private companion object {
        const val FLING_MS = 2_500L
    }
}
