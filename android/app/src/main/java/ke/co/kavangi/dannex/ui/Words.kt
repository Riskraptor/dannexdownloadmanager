package ke.co.kavangi.dannex.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.data.VideoQuality
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Link

/** Why something didn't go, in the person's words. */
@Composable
fun failureText(f: Failure, left: Int? = null): String = when (f) {
    Failure.WRONG_CODE -> if (left != null && left > 0) pluralStringResource(R.plurals.wrong_code_left, left, left)
    else stringResource(R.string.fail_wrong_code_none)
    Failure.NO_CODE -> stringResource(R.string.fail_no_code)
    Failure.TOO_SOON -> stringResource(R.string.fail_too_soon)
    Failure.NOT_PAIRED -> stringResource(R.string.fail_not_paired)
    Failure.BUSY -> stringResource(R.string.fail_busy)
    Failure.REMOTE_OFF -> stringResource(R.string.fail_remote_off)
    Failure.UNSUPPORTED -> stringResource(R.string.fail_unsupported)
    Failure.NO_LINK -> stringResource(R.string.fail_no_link)
    Failure.NOT_A_TORRENT -> stringResource(R.string.fail_not_torrent)
    Failure.TOO_LARGE -> stringResource(R.string.fail_too_large)
    Failure.UNREACHABLE -> stringResource(R.string.fail_unreachable)
    Failure.REFUSED -> stringResource(R.string.fail_refused)
    Failure.UNTRUSTED -> stringResource(R.string.fail_untrusted)
    Failure.CA_MISMATCH -> stringResource(R.string.fail_ca_mismatch)
    Failure.SEARCH_OFF -> stringResource(R.string.search_off_text)
    Failure.NO_SPACE -> stringResource(R.string.fail_no_space)
    Failure.NOT_SUPPORTED -> stringResource(R.string.fail_not_supported)
    Failure.WAITING_FOR_OK -> stringResource(R.string.fail_waiting_ok)
    Failure.SAID_NO -> stringResource(R.string.fail_said_no)
    Failure.DAMAGED -> stringResource(R.string.fail_damaged)
    Failure.OTHER -> stringResource(R.string.fail_other)
}

/** A computer's state in a few words: connected, looking for it, or why it isn't there. */
@Composable
fun linkText(s: ComputerState): String = when {
    s.link == Link.CONNECTED -> when (s.via) {
        ke.co.kavangi.dannex.remote.Via.HOME -> stringResource(R.string.link_connected)
        ke.co.kavangi.dannex.remote.Via.ANYWHERE_DIRECT -> stringResource(R.string.link_anywhere_direct)
        ke.co.kavangi.dannex.remote.Via.ANYWHERE_RELAYED -> stringResource(R.string.link_anywhere_relayed)
    }
    s.link == Link.CONNECTING -> stringResource(R.string.link_connecting)
    s.link == Link.LOOKING -> stringResource(R.string.link_looking)
    s.noLocalNetwork -> stringResource(R.string.link_no_wifi)
    s.failure == Failure.NOT_PAIRED -> stringResource(R.string.link_forgotten)
    s.failure == Failure.REMOTE_OFF -> stringResource(R.string.fail_remote_off)
    s.failure == Failure.BUSY -> stringResource(R.string.fail_busy)
    s.failure == Failure.REFUSED -> stringResource(R.string.link_refused)
    s.failure == Failure.UNTRUSTED -> stringResource(R.string.link_untrusted)
    else -> stringResource(R.string.link_unreachable)
}

@Composable
fun qualityText(q: VideoQuality): String = stringResource(
    when (q) {
        VideoQuality.ASK -> R.string.quality_ask
        VideoQuality.BEST -> R.string.quality_best
        VideoQuality.Q1080 -> R.string.quality_1080
        VideoQuality.Q720 -> R.string.quality_720
        VideoQuality.Q480 -> R.string.quality_480
        VideoQuality.MP3 -> R.string.quality_mp3
        VideoQuality.AUDIO -> R.string.quality_audio
        VideoQuality.ON_COMPUTER -> R.string.quality_on_computer
    },
)
