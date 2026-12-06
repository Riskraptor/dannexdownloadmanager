package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.absoluteOffset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlin.math.sign

/** What a row does swiped one way: its words (TalkBack offers them as the row's actions too), its icon and colour. */
class SwipeAction(
    val label: String,
    val icon: ImageVector,
    val color: Color,
    /** The row leaves the list (slides out) rather than springing back. */
    val leaves: Boolean = false,
    val onSwipe: () -> Unit,
)

/** How far a row is swiped before letting go does it: a third of its width. */
internal const val SWIPE_AT = 0.33f

/**
 * Which action a row swiped by [dx] pixels (positive: to the right) is showing: right is toward
 * the end in a left-to-right language, toward the start in a right-to-left one.
 */
internal fun <T> swipeSide(dx: Float, rtl: Boolean, toEnd: T?, toStart: T?): T? = when {
    dx > 0f -> if (rtl) toStart else toEnd
    dx < 0f -> if (rtl) toEnd else toStart
    else -> null
}

/**
 * A row that does something swiped sideways: toward the end [toEnd] (pause, resume), toward the
 * start [toStart] (remove). Past a third of its width it says so (its colour fills in, the icon
 * grows, a tick under the finger); let go there, it acts: a row that [SwipeAction.leaves] slides
 * out, the others spring back. Only a sideways drag takes it, so the list still scrolls under the
 * finger, and taps and long presses reach [content] as before. [surface] is the row's own colour,
 * drawn under [content] so the action's colour shows only beside it.
 */
@Composable
fun SwipeRow(
    toEnd: SwipeAction?,
    toStart: SwipeAction?,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    surface: Color = Ddm.colors.card,
    content: @Composable () -> Unit,
) {
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val haptics = LocalHapticFeedback.current
    val reduced = reducedMotion()
    val scope = rememberCoroutineScope()
    val offset = remember { Animatable(0f) }
    var width by remember { mutableIntStateOf(0) }
    val end by rememberUpdatedState(toEnd)
    val start by rememberUpdatedState(toStart)
    val at = width * SWIPE_AT
    val actions = listOfNotNull(toEnd, toStart)

    suspend fun letGo() {
        val dx = offset.value
        val action = swipeSide(dx, rtl, end, start)
        when {
            action == null || abs(dx) < at -> offset.animateTo(0f, if (reduced) tween(120) else spring(Spring.DampingRatioMediumBouncy, Spring.StiffnessMedium))
            action.leaves -> {
                offset.animateTo(sign(dx) * width, if (reduced) snap() else tween(180))
                action.onSwipe()
                // It leaves the list now; were it to stay (Undo, a removal that failed), it comes back in place.
                delay(700)
                offset.snapTo(0f)
            }
            else -> {
                action.onSwipe()
                offset.animateTo(0f, if (reduced) tween(120) else spring(Spring.DampingRatioLowBouncy, Spring.StiffnessMediumLow))
            }
        }
    }

    Box(
        modifier
            .onSizeChanged { width = it.width }
            .semantics {
                if (enabled && actions.isNotEmpty()) {
                    customActions = actions.map { a -> CustomAccessibilityAction(a.label) { a.onSwipe(); true } }
                }
            },
    ) {
        val dx = offset.value
        val shown = swipeSide(dx, rtl, toEnd, toStart)
        if (shown != null && dx != 0f && width > 0) {
            val reach = (abs(dx) / at).coerceIn(0f, 1f)
            val past = abs(dx) >= at
            Box(
                Modifier.matchParentSize().background(if (past) shown.color else lerp(Ddm.colors.cardPressed, shown.color, reach * 0.55f)),
                contentAlignment = if (dx > 0f) AbsoluteAlignment.CenterLeft else AbsoluteAlignment.CenterRight,
            ) {
                Icon(
                    shown.icon,
                    contentDescription = null,
                    tint = Color.White,
                    modifier = Modifier.padding(horizontal = 26.dp).size(26.dp).graphicsLayer {
                        val s = if (past) 1.15f else 0.75f + 0.25f * reach
                        scaleX = s
                        scaleY = s
                        alpha = 0.5f + 0.5f * reach
                    },
                )
            }
        }
        Box(
            Modifier
                .absoluteOffset { IntOffset(offset.value.roundToInt(), 0) }
                .background(surface)
                .pointerInput(enabled, rtl, toEnd != null, toStart != null) {
                    if (!enabled) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragEnd = { scope.launch { letGo() } },
                        onDragCancel = { scope.launch { offset.animateTo(0f) } },
                    ) { change, amount ->
                        val before = offset.value
                        val next = before + amount
                        // Only toward a side with an action; never past the row's own width.
                        val to = if (swipeSide(next, rtl, end, start) == null) 0f else next.coerceIn(-size.width.toFloat(), size.width.toFloat())
                        val limit = size.width * SWIPE_AT
                        if (abs(before) < limit && abs(to) >= limit) haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                        if (abs(before) >= limit && abs(to) < limit) haptics.performHapticFeedback(HapticFeedbackType.SegmentTick)
                        scope.launch { offset.snapTo(to) }
                        change.consume()
                    }
                },
        ) { content() }
    }
}
