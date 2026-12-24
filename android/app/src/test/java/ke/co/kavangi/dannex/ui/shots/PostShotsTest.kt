package ke.co.kavangi.dannex.ui.shots

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.share.PostTexts
import ke.co.kavangi.dannex.remote.PostLook
import ke.co.kavangi.dannex.remote.PostLooks
import ke.co.kavangi.dannex.remote.PostReason
import ke.co.kavangi.dannex.remote.PostState
import ke.co.kavangi.dannex.remote.ShareBody
import ke.co.kavangi.dannex.ui.share.PostResult
import ke.co.kavangi.dannex.ui.theme.Ddm
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The share sheet after a post went to a computer: looking, found, nothing to save and why. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class PostShotsTest {
    @get:Rule val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    private val share = ShareBody(title = "Weekend in the hills", url = "https://www.facebook.com/someone/posts/pfbid02abc")

    private fun followed(answer: PostLook) = PostLooks.Followed("a1", "Studio PC", "ab12", share, answer.copy(look = "ab12"))

    /** The sheet as ShareScreen draws it after sending (its head, the result, Close). */
    @Composable
    private fun Sheet(f: PostLooks.Followed) {
        Box(Modifier.fillMaxSize().background(Color(0x66000000)), contentAlignment = Alignment.BottomCenter) {
            Column(Modifier.padding(10.dp).fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(Ddm.colors.raised).padding(vertical = 18.dp)) {
                Row(Modifier.padding(horizontal = 22.dp), verticalAlignment = Alignment.CenterVertically) {
                    Image(painterResource(R.drawable.ddm_comet_tile), contentDescription = null, modifier = Modifier.size(36.dp))
                    Spacer(Modifier.size(12.dp))
                    Column {
                        Text("Download with DDM", style = MaterialTheme.typography.titleMedium)
                        Text(f.share.title, style = MaterialTheme.typography.bodySmall, maxLines = 2)
                    }
                }
                Spacer(Modifier.height(14.dp))
                PostResult(f, onRetry = {}, onOpen = PostTexts.page(f)?.let { {} })
                Spacer(Modifier.height(8.dp))
                Text(
                    "Close", color = Ddm.colors.accent, style = MaterialTheme.typography.labelLarge,
                    modifier = Modifier.align(Alignment.End).padding(horizontal = 36.dp, vertical = 10.dp),
                )
            }
        }
    }

    private val looks = listOf(Look.DARK, Look.LIGHT)

    @Test fun looking() = rule.shoot("post", "post-looking", looks) { Sheet(followed(PostLook())) }

    @Test fun found() = rule.shoot("post", "post-found", looks) {
        Sheet(followed(PostLook(state = PostState.FOUND, items = 5, photos = 4, videos = 1, started = true, title = "Amani K - Weekend in the hills")))
    }

    @Test fun sign_in() = rule.shoot("post", "post-nothing-sign-in", looks) {
        Sheet(followed(PostLook(state = PostState.NOTHING, reason = PostReason.SIGN_IN)))
    }

    @Test fun removed() = rule.shoot("post", "post-nothing-removed", looks) {
        Sheet(followed(PostLook(state = PostState.NOTHING, reason = PostReason.REMOVED)))
    }

    @Test fun empty() = rule.shoot("post", "post-nothing-empty", looks) {
        Sheet(followed(PostLook(state = PostState.NOTHING, reason = PostReason.EMPTY, title = "Amani K - Weekend in the hills")))
    }

    @Test fun refused() = rule.shoot("post", "post-failed-refused", looks) {
        Sheet(followed(PostLook(state = PostState.FAILED, reason = PostReason.REFUSED)))
    }

    @Test fun stopped() = rule.shoot("post", "post-failed-stopped", looks) {
        Sheet(followed(PostLook(state = PostState.FAILED, reason = PostReason.STOPPED)))
    }

    private fun torrent(answer: PostLook) = followed(answer).copy(share = ShareBody(title = "sintel.torrent"), torrent = true)

    @Test fun torrent_found() = rule.shoot("post", "torrent-found", looks) {
        Sheet(torrent(PostLook(state = PostState.FOUND, items = 1, started = true, title = "Sintel (2010) 1080p")))
    }

    @Test fun torrent_there() = rule.shoot("post", "torrent-there", looks) {
        Sheet(torrent(PostLook(state = PostState.NOTHING, reason = PostReason.EXISTS, title = "Sintel (2010) 1080p")))
    }

    @Test fun torrent_alone() = rule.shoot("post", "torrent-alone", looks) {
        Sheet(torrent(PostLook(state = PostState.FAILED, reason = PostReason.TIMEOUT)))
    }
}
