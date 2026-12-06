package ke.co.kavangi.dannex.ui

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.SeekableTransitionState
import androidx.compose.animation.core.rememberTransition
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.snapshots.SnapshotStateList
import kotlinx.coroutines.launch
import kotlin.coroutines.cancellation.CancellationException

/**
 * The app's screens over its tabs: a small back stack of routes (plain strings, kept across
 * rotation and process death), the system's back gesture going back through it. DDM's own, so
 * the app runs from Android 6 on (Navigation Compose asks for 7).
 */
@Stable
class Navigator(private val stack: SnapshotStateList<String>) {
    val current: String get() = stack.last()
    val depth: Int get() = stack.size

    /** The route back would show (null on the tabs). */
    val below: String? get() = stack.getOrNull(stack.lastIndex - 1)

    /** Open [route] on top (the same route already on top: nothing). */
    fun open(route: String) {
        if (stack.last() != route) stack.add(route)
    }

    fun back(): Boolean {
        if (stack.size <= 1) return false
        stack.removeAt(stack.lastIndex)
        return true
    }

    /** Back to the tabs. */
    fun home() {
        while (stack.size > 1) stack.removeAt(stack.lastIndex)
    }

    /** Back to the tabs, then [route]. */
    fun replaceAll(route: String) {
        home()
        open(route)
    }

    companion object {
        const val HOME = "home"
    }
}

@Composable
fun rememberNavigator(): Navigator {
    val stack = rememberSaveable(saver = listSaver<SnapshotStateList<String>, String>({ it.toList() }, { mutableStateListOf(*it.toTypedArray()) })) {
        mutableStateListOf(Navigator.HOME)
    }
    return androidx.compose.runtime.remember(stack) { Navigator(stack) }
}

/**
 * Shows the route on top: a new screen slides in from the end (the start in right-to-left
 * languages, as Compose mirrors it), going back slides it out. Each route keeps its own state.
 *
 * The back gesture is predictive: while it is held the screen on top shrinks and slides away
 * with the finger, the screen below showing through; let go, it finishes; changed mind, the
 * screen settles back. Before Android 14 back simply goes back.
 */
@Composable
fun NavDisplay(nav: Navigator, content: @Composable (String) -> Unit) {
    val holder = rememberSaveableStateHolder()
    val target = nav.current to nav.depth
    val state = remember { SeekableTransitionState(target) }
    val scope = rememberCoroutineScope()
    PredictiveBackHandler(enabled = nav.depth > 1) { gesture ->
        val below = nav.below
        try {
            if (below != null) gesture.collect { e -> state.seekTo(e.progress.coerceIn(0f, 1f), below to nav.depth - 1) }
            else gesture.collect {}
            nav.back()
        } catch (e: CancellationException) {
            // Changed mind: the gesture's job is cancelled, so the screen settles back from
            // a scope of its own.
            scope.launch { state.animateTo(state.currentState) }
            throw e
        }
    }
    LaunchedEffect(target) { state.animateTo(target) }
    // Reduced motion: screens cross-fade, nothing slides or shrinks.
    val still = ke.co.kavangi.dannex.ui.oneui.reducedMotion()
    rememberTransition(state, label = "screens").AnimatedContent(
        transitionSpec = {
            val forward = targetState.second >= initialState.second
            if (still) {
                fadeIn(tween(150)) togetherWith fadeOut(tween(120))
            } else if (forward) {
                (slideInHorizontally(tween(300)) { it / 3 } + fadeIn(tween(220))) togetherWith fadeOut(tween(160))
            } else {
                fadeIn(tween(200)) togetherWith
                    (slideOutHorizontally(tween(280)) { it / 3 } + scaleOut(tween(280), targetScale = 0.9f) + fadeOut(tween(220)))
            }
        },
    ) { (route, _) ->
        holder.SaveableStateProvider(route) { content(route) }
    }
}
