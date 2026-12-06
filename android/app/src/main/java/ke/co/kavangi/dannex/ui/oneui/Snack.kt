package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import ke.co.kavangi.dannex.ui.theme.Ddm

/** A short message over the screen's bottom, with at most one action (Undo). */
data class Snack(val text: String, val action: String? = null, val onAction: (() -> Unit)? = null, val id: Long = 0)

/**
 * What a screen's [SnackHost] shows: one message at a time, a newer one in the older one's
 * place. It floats over the content (nothing under it moves) and goes by itself.
 */
@Stable
class SnackState {
    var current by mutableStateOf<Snack?>(null)
        private set
    private var next = 1L

    fun show(text: String, action: String? = null, onAction: (() -> Unit)? = null) {
        current = Snack(text, action, onAction, next++)
    }

    fun dismiss(id: Long? = null) {
        if (id == null || current?.id == id) current = null
    }
}

@Composable
fun rememberSnackState() = remember { SnackState() }

/**
 * The messages of [state], over the bottom of the screen (above the navigation bar and
 * [above], a tab bar's room): a raised capsule that comes up from below (fades only with
 * reduced motion), goes after a few seconds (longer with an action), or at once swiped down.
 */
@Composable
fun SnackHost(state: SnackState, modifier: Modifier = Modifier, above: Dp = 0.dp) {
    val snack = state.current
    val reduced = reducedMotion()
    LaunchedEffect(snack?.id) {
        val s = snack ?: return@LaunchedEffect
        delay(if (s.action != null) 6_000 else 3_500)
        state.dismiss(s.id)
    }
    // Kept while it leaves, so its words don't vanish before it does.
    val shown = heldWhile(snack == null, snack)
    Box(modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.navigationBars).padding(bottom = above + 12.dp), contentAlignment = Alignment.BottomCenter) {
        AnimatedVisibility(
            visible = snack != null,
            enter = if (reduced) fadeIn(tween(120)) else fadeIn(tween(160)) + slideInVertically(tween(240)) { it },
            exit = if (reduced) fadeOut(tween(100)) else fadeOut(tween(140)) + slideOutVertically(tween(200)) { it },
        ) {
            shown?.let { SnackCapsule(it) { state.dismiss(it.id) } }
        }
    }
}

@Composable
private fun SnackCapsule(snack: Snack, dismiss: () -> Unit) {
    val c = Ddm.colors
    val haptics = LocalHapticFeedback.current
    val shape = RoundedCornerShape(22.dp)
    Row(
        Modifier
            .padding(horizontal = 16.dp)
            .widthIn(max = 560.dp)
            .fillMaxWidth()
            .shadow(10.dp, shape, ambientColor = c.text.copy(alpha = 0.25f), spotColor = c.text.copy(alpha = 0.25f))
            .clip(shape)
            .background(c.raised)
            .pointerInput(snack.id) { detectVerticalDragGestures { _, drag -> if (drag > 12f) dismiss() } }
            .heightIn(min = 52.dp)
            .padding(start = 20.dp, end = if (snack.action != null) 6.dp else 20.dp)
            .semantics { liveRegion = LiveRegionMode.Polite },
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            snack.text,
            style = MaterialTheme.typography.bodyMedium,
            color = c.text,
            modifier = Modifier.weight(1f).padding(vertical = 14.dp),
        )
        if (snack.action != null) {
            Text(
                snack.action,
                style = MaterialTheme.typography.labelLarge.copy(fontWeight = FontWeight.Bold),
                color = c.accent,
                modifier = Modifier
                    .clip(RoundedCornerShape(16.dp))
                    .clickable {
                        haptics.performHapticFeedback(HapticFeedbackType.Confirm)
                        snack.onAction?.invoke()
                        dismiss()
                    }
                    .heightIn(min = 48.dp)
                    .padding(horizontal = 16.dp, vertical = 14.dp),
            )
        }
    }
}
