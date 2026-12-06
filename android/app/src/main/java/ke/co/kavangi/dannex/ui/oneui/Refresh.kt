package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.ui.theme.Ddm
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The least time the refresh circle shows: long enough to read as an answer, never a flicker. */
private const val SHOWN_AT_LEAST_MS = 600L

/**
 * Pull down from the top of [content] (a list) to ask again: a tick under the finger, DDM's
 * circle under the status bar while [onRefresh] runs (it returns once the answers are in), then
 * gone. Nothing in the list moves for it.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Refreshable(onRefresh: suspend () -> Unit, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val scope = rememberCoroutineScope()
    val haptics = LocalHapticFeedback.current
    val ask by rememberUpdatedState(onRefresh)
    var refreshing by remember { mutableStateOf(false) }
    val state = rememberPullToRefreshState()
    val top = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()
    PullToRefreshBox(
        isRefreshing = refreshing,
        onRefresh = {
            haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
            refreshing = true
            scope.launch {
                val started = System.currentTimeMillis()
                try {
                    ask()
                } finally {
                    val left = SHOWN_AT_LEAST_MS - (System.currentTimeMillis() - started)
                    if (left > 0) delay(left)
                    refreshing = false
                }
            }
        },
        modifier = modifier,
        state = state,
        indicator = {
            PullToRefreshDefaults.Indicator(
                state = state,
                isRefreshing = refreshing,
                modifier = Modifier.align(Alignment.TopCenter).padding(top = top + 8.dp),
                containerColor = Ddm.colors.raised,
                color = Ddm.colors.accent,
            )
        },
    ) { content() }
}
