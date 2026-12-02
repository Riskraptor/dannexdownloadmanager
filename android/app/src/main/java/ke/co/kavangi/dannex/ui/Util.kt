package ke.co.kavangi.dannex.ui

import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import ke.co.kavangi.dannex.Graph
import ke.co.kavangi.dannex.core.Formats
import ke.co.kavangi.dannex.graph
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

/** Launch [block] on the IO dispatcher in this scope. */
fun CoroutineScope.launchIo(block: suspend CoroutineScope.() -> Unit) = launch(Dispatchers.IO, block = block)

/** The app's graph, from a composable. */
@Composable
fun rememberGraph(): Graph = LocalContext.current.graph

/** Sizes, speeds and times in the phone's language. */
@Composable
fun rememberFormats(): Formats {
    val context = LocalContext.current
    return androidx.compose.runtime.remember(context) { Formats(context) }
}

/**
 * [text] read left to right whatever the language around it (Unicode's left-to-right isolate): an
 * address, a path or a file name in an Arabic, Persian or Hebrew line keeps its order, where its
 * first or last "/" would otherwise jump to the other end.
 */
fun ltr(text: String): String = "\u2066$text\u2069"
