package ke.co.kavangi.dannex.video

import android.content.Context
import android.hardware.display.DisplayManager
import android.media.MediaCodecList
import android.os.Build
import android.view.Display
import java.util.concurrent.ConcurrentHashMap

/** Whether this phone shows a picture of a kind at a size: what its decoders say, and for HDR its screen. */
class Plays(private val context: Context) {
    private val known = ConcurrentHashMap<String, Boolean>()

    private val hdrScreen: Boolean by lazy {
        if (Build.VERSION.SDK_INT < 24) return@lazy false
        val display = (context.getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager)?.getDisplay(Display.DEFAULT_DISPLAY)
        @Suppress("DEPRECATION")
        display?.hdrCapabilities?.supportedHdrTypes?.isNotEmpty() == true
    }

    fun shows(family: Codec.Family, width: Int, height: Int, hdr: Boolean): Boolean {
        if (hdr && !hdrScreen) return false
        val mime = when (family) {
            Codec.Family.H264 -> "video/avc"
            Codec.Family.H265, Codec.Family.DOLBY_VISION -> "video/hevc"
            Codec.Family.VP8 -> "video/x-vnd.on2.vp8"
            Codec.Family.VP9 -> "video/x-vnd.on2.vp9"
            Codec.Family.AV1 -> "video/av01"
            // Not told, or every phone's: found out when it plays.
            else -> return true
        }
        // A picture standing up is as hard to show as the same one lying down.
        val w = maxOf(width, height).coerceAtLeast(16)
        val h = minOf(width, height).coerceAtLeast(16)
        return known.getOrPut("$mime $w $h") {
            runCatching {
                MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.any { c ->
                    !c.isEncoder && c.supportedTypes.any { it.equals(mime, true) } && runCatching {
                        val v = c.getCapabilitiesForType(mime).videoCapabilities
                        v == null || width <= 0 || height <= 0 || v.isSizeSupported(w, h) || v.isSizeSupported(h, w)
                    }.getOrDefault(false)
                }
            }.getOrDefault(true)
        }
    }
}
