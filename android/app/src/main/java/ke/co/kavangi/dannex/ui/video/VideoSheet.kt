package ke.co.kavangi.dannex.ui.video

import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.video.PageMedia
import ke.co.kavangi.dannex.video.PageRef

/**
 * A video's page, or a stream found in a page, as choices to save: its qualities, its sound
 * alone, its subtitles. The browser, the share sheet and Add a download all open this one.
 */
@Composable
fun VideoSheet(page: PageRef, media: PageMedia? = null, onDismiss: () -> Unit) {
    Sheet(onDismiss) {
        Text(
            media?.title ?: page.title ?: page.url,
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.padding(horizontal = 24.dp, vertical = 12.dp),
        )
    }
}
