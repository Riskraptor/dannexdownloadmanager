package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.node.LayoutModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.platform.InspectorInfo
import androidx.compose.ui.unit.Constraints
import kotlinx.coroutines.delay

/*
 * Nothing on screen jumps: what lives (a download's progress and speed, a computer's state) may
 * change the words in a row, never its height under the person's finger.
 */

/**
 * Grows when its content needs more room, never shrinks back while it is shown: a line that
 * wraps for a moment (a speed, a time left), a progress bar gone when a download finishes, a
 * button gone with it, leave their room in place. [key] is what it measures (a list item's key):
 * a row reused for another item starts again; so does a new width (the screen turned).
 */
fun Modifier.neverShrink(key: Any? = null): Modifier = this then NeverShrinkElement(key)

private data class NeverShrinkElement(val key: Any?) : ModifierNodeElement<NeverShrinkNode>() {
    override fun create() = NeverShrinkNode(key)

    override fun update(node: NeverShrinkNode) {
        if (node.key != key) {
            node.key = key
            node.tallest = 0
        }
    }

    override fun InspectorInfo.inspectableProperties() {
        name = "neverShrink"
        properties["key"] = key
    }
}

private class NeverShrinkNode(var key: Any?) : Modifier.Node(), LayoutModifierNode {
    var tallest = 0
    private var width = -1

    override fun MeasureScope.measure(measurable: Measurable, constraints: Constraints): MeasureResult {
        if (constraints.maxWidth != width) {
            width = constraints.maxWidth
            tallest = 0
        }
        val min = tallest.coerceIn(constraints.minHeight, constraints.maxHeight)
        val p = measurable.measure(constraints.copy(minHeight = min))
        if (p.height > tallest) tallest = p.height
        return layout(p.width, p.height) { p.place(0, 0) }
    }
}

/**
 * [on], once it has stayed so for [afterMs]; false at once. For a notice that would come and go
 * with a moment's hiccup (a computer that missed one answer) and push the list each time.
 */
@Composable
fun settled(on: Boolean, afterMs: Long = 2_500): Boolean {
    var shown by remember { mutableStateOf(false) }
    LaunchedEffect(on) {
        if (on) {
            delay(afterMs)
            shown = true
        } else {
            shown = false
        }
    }
    return on && shown
}

/**
 * [value] as it was when [hold] began, while it holds (the list as it was when the person started
 * ticking it); the current one otherwise.
 */
@Composable
fun <T> heldWhile(hold: Boolean, value: T): T {
    val kept = remember { arrayOfNulls<Any>(1).also { it[0] = value } }
    if (!hold) kept[0] = value
    @Suppress("UNCHECKED_CAST")
    return kept[0] as T
}
