package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListItemInfo
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.DragHandle
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/** [list] with [from] put where [to] is, the ones between moved up to make room. */
fun <T> moved(list: List<T>, from: T, to: T): List<T> {
    val a = list.indexOf(from)
    val b = list.indexOf(to)
    if (a < 0 || b < 0 || a == b) return list
    return list.toMutableList().apply { add(b, removeAt(a)) }
}

/**
 * Rows of a lazy list put in another order by dragging a handle: the row follows the finger, the
 * others make way, and the list scrolls when the finger is near its edge. What is dragged and
 * what makes way are the items' keys; the list itself is changed by [onMove] as it goes, and
 * [onDone] keeps the order once the row is let go.
 */
@Stable
class ReorderState internal constructor(
    private val list: LazyListState,
    private val scope: CoroutineScope,
    private val movable: (Any) -> Boolean,
    private val onMove: (from: Any, to: Any) -> Unit,
    private val onDone: () -> Unit,
) {
    /** The key being dragged; null: none. */
    var dragged by mutableStateOf<Any?>(null)
        private set

    /** Where the dragged row's top is drawn, in the list's own coordinates. */
    private var top by mutableFloatStateOf(0f)
    private var scrolling: Job? = null

    private fun info(key: Any): LazyListItemInfo? = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == key }

    /** How far from its place the dragged row is drawn. */
    internal fun shift(): Float = dragged?.let(::info)?.let { top - it.offset } ?: 0f

    internal fun start(key: Any) {
        val i = info(key) ?: return
        top = i.offset.toFloat()
        dragged = key
        scrolling = scope.launch {
            while (isActive) {
                val step = edgeStep()
                if (step != 0f) {
                    list.scrollBy(step)
                    makeWay()
                }
                delay(16)
            }
        }
    }

    internal fun drag(by: Float) {
        if (dragged == null) return
        top += by
        makeWay()
    }

    internal fun stop() {
        scrolling?.cancel()
        scrolling = null
        if (dragged != null) {
            dragged = null
            onDone()
        }
    }

    /** The row under the dragged one's middle gives it its place. */
    private fun makeWay() {
        val key = dragged ?: return
        val me = info(key) ?: return
        val middle = top + me.size / 2f
        val other = list.layoutInfo.visibleItemsInfo.firstOrNull {
            it.key != key && movable(it.key) && middle >= it.offset && middle < it.offset + it.size &&
                // Past the other's middle, so that rows of different heights don't trade places back and forth.
                (if (it.index > me.index) middle > it.offset + it.size / 2f else middle < it.offset + it.size / 2f)
        } ?: return
        // The list keeps the first row shown in its place: moving that one would scroll it away.
        val first = list.firstVisibleItemIndex
        if (me.index == first || other.index == first) list.requestScrollToItem(first, list.firstVisibleItemScrollOffset)
        onMove(key, other.key)
    }

    private fun edgeStep(): Float {
        val me = dragged?.let(::info) ?: return 0f
        val view = list.layoutInfo
        val edge = me.size.coerceAtMost((view.viewportEndOffset - view.viewportStartOffset) / 4).toFloat()
        val above = view.viewportStartOffset + edge - top
        val below = top + me.size - (view.viewportEndOffset - edge)
        return when {
            above > 0 && list.canScrollBackward -> -(above / edge).coerceAtMost(1f) * STEP
            below > 0 && list.canScrollForward -> (below / edge).coerceAtMost(1f) * STEP
            else -> 0f
        }
    }

    private companion object {
        /** Pixels a frame at the very edge. */
        const val STEP = 18f
    }
}

@Composable
fun rememberReorderState(list: LazyListState, movable: (Any) -> Boolean, onMove: (from: Any, to: Any) -> Unit, onDone: () -> Unit): ReorderState {
    val scope = rememberCoroutineScope()
    val may by rememberUpdatedState(movable)
    val move by rememberUpdatedState(onMove)
    val done by rememberUpdatedState(onDone)
    return remember(list) { ReorderState(list, scope, { may(it) }, { a, b -> move(a, b) }, { done() }) }
}

/** The place of row [key] in a list put in order with [state]: over the others while it is dragged. */
@Composable
fun LazyItemScope.reorderable(state: ReorderState, key: Any): Modifier =
    if (state.dragged == key) Modifier.zIndex(1f).graphicsLayer { translationY = state.shift() } else Modifier.animateItem()

/** What TalkBack offers in place of dragging: one place up, one place down. */
fun Modifier.reorderActions(up: String, down: String, onUp: (() -> Unit)?, onDown: (() -> Unit)?): Modifier = semantics {
    customActions = listOfNotNull(
        onUp?.let { f ->
            CustomAccessibilityAction(up) {
                f()
                true
            }
        },
        onDown?.let { f ->
            CustomAccessibilityAction(down) {
                f()
                true
            }
        },
    )
}

/** The handle a row is dragged by. Said by TalkBack as the row's own actions ([reorderActions]), not here. */
@Composable
fun DragGrip(state: ReorderState, key: Any, modifier: Modifier = Modifier) {
    val haptics = LocalHapticFeedback.current
    Box(
        modifier.size(48.dp).testTag("grip-$key").pointerInput(state, key) {
            detectVerticalDragGestures(
                onDragStart = {
                    haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                    state.start(key)
                },
                onDragEnd = {
                    haptics.performHapticFeedback(HapticFeedbackType.GestureEnd)
                    state.stop()
                },
                onDragCancel = { state.stop() },
            ) { change, by ->
                change.consume()
                state.drag(by)
            }
        },
        contentAlignment = Alignment.Center,
    ) { Icon(Icons.Rounded.DragHandle, contentDescription = null, tint = Ddm.colors.textSecondary) }
}
