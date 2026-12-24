package ke.co.kavangi.dannex.downloads

import android.os.Build
import ke.co.kavangi.dannex.data.Settings

/**
 * The decisions behind keeping the app running for its transfers, apart from Android so each can
 * be checked: when its foreground service may start, how long it stays while something waits, and
 * what wakes the app again once it is gone.
 */
internal object Upkeep {
    /** Seconds without anything to do before the service ends (a new download starts it again). */
    const val IDLE = 3

    /**
     * Seconds it stays while something waits for a network. Between leaving the Wi-Fi and the
     * next one, or in a lift, there is nothing to do; but once it has ended, Android (12 and
     * later) doesn't let it start again before the app is opened.
     */
    const val LINGER = 10 * 60

    /** Seconds between two tries to come back in front once Android refused. */
    const val AGAIN = 60

    /** Seconds transfers run without the service before the person is told that they are held back. */
    const val BEHIND = 30

    private val COMES_BACK = setOf(Hold.NETWORK, Hold.WIFI, Hold.ROAMING, Hold.COMPUTER, Hold.SIGN_IN)

    /**
     * Whether Android lets the foreground service start now: with the app on the screen, always;
     * behind it, always before Android 12, and since only once the person let DDM run in the
     * background ([exempt]). [spent]: its six hours of the day are used up (Android 15 and
     * later), until the app is opened again.
     */
    fun mayStart(sdk: Int, onScreen: Boolean, exempt: Boolean, spent: Boolean): Boolean =
        onScreen || (!spent && (sdk < Build.VERSION_CODES.S || exempt))

    /** Seconds of nothing to do after which the service ends, [waiting] being what the transfers wait for. */
    fun patience(front: Boolean, waiting: Set<Hold>): Int = if (front && waiting.any { it in COMES_BACK }) LINGER else IDLE

    /** One thing the app is woken by while it is closed, each asked of Android by itself. */
    enum class Wake { NETWORK, WIFI, NOT_ROAMING, CHARGER, ROOM }

    /**
     * What wakes the app for [holds] under [s]: each wait by itself, so a file waiting for the
     * charger doesn't keep back one waiting for Wi-Fi. A queue wakes at its hour (QueueAlarm) or
     * when the person starts it; a memory card put back says so itself (BootReceiver).
     */
    fun wakes(holds: Set<Hold>, s: Settings): Set<Wake> = holds.mapNotNull {
        when (it) {
            Hold.NETWORK -> if (s.wifiOnly) Wake.WIFI else Wake.NETWORK
            Hold.WIFI, Hold.COMPUTER -> Wake.WIFI
            Hold.ROAMING -> Wake.NOT_ROAMING
            Hold.SIGN_IN -> Wake.NETWORK
            Hold.CHARGER -> Wake.CHARGER
            Hold.SPACE -> Wake.ROOM
            Hold.SCHEDULE, Hold.STOPPED, Hold.FOLDER -> null
        }
    }.toSet()
}
