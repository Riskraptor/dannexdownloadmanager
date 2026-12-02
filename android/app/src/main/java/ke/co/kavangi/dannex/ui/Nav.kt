package ke.co.kavangi.dannex.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.snapshots.SnapshotStateList

/**
 * The app's screens over its tabs: a small back stack of routes (plain strings, kept across
 * rotation and process death), the system's back gesture going back through it. DDM's own, so
 * the app runs from Android 6 on (Navigation Compose asks for 7).
 */
@Stable
class Navigator(private val stack: SnapshotStateList<String>) {
    val current: String get() = stack.last()
    val depth: Int get() = stack.size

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
 */
@Composable
fun NavDisplay(nav: Navigator, content: @Composable (String) -> Unit) {
    val holder = rememberSaveableStateHolder()
    BackHandler(enabled = nav.depth > 1) { nav.back() }
    AnimatedContent(
        targetState = nav.current to nav.depth,
        transitionSpec = {
            val forward = targetState.second >= initialState.second
            if (forward) {
                (slideInHorizontally(tween(300)) { it / 3 } + fadeIn(tween(220))) togetherWith fadeOut(tween(160))
            } else {
                fadeIn(tween(200)) togetherWith (slideOutHorizontally(tween(280)) { it / 3 } + fadeOut(tween(200)))
            }
        },
        label = "screens",
    ) { (route, _) ->
        holder.SaveableStateProvider(route) { content(route) }
    }
}
