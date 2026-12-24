package ke.co.kavangi.dannex.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.PhotoLibrary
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
import androidx.compose.ui.res.stringResource
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.share.Sent
import ke.co.kavangi.dannex.ui.library.ContinueCard
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.IconBadge
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.pair.PairedMoment
import ke.co.kavangi.dannex.ui.pair.WelcomeScreen
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.phone.SetupCard
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.share.AwayNote
import ke.co.kavangi.dannex.ui.share.SentCard
import ke.co.kavangi.dannex.ui.share.ShareItem
import ke.co.kavangi.dannex.ui.share.ShareItems
import ke.co.kavangi.dannex.ui.share.TargetList
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.transfer.AwayQuestion
import ke.co.kavangi.dannex.ui.transfer.OutboxRow
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The flows after the 2.3 overhaul: sending, sharing, the first start, pairing, the player. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class FlowShotsTest {
    @get:Rule val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    @Test fun send() = rule.shoot("after", "send") {
        val fmt = rememberFormats()
        val names = mapOf("a1" to "Studio PC", "b2" to "Office laptop")
        LargeTitleScreen(title = "Send to computer", subtitle = "Files, photos and videos, a whole folder", navigation = {}) {
            item { SectionHeader("To") }
            item { TargetList(FakeData.computers.take(2), selected = "a1", onSelect = {}, showPhone = false) }
            item {
                Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    PillButton("Photos and videos", Modifier.fillMaxWidth(), icon = Icons.Rounded.PhotoLibrary) {}
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        SoftButton("Files", Modifier.weight(1f), icon = Icons.AutoMirrored.Rounded.InsertDriveFile) {}
                        SoftButton("A folder", Modifier.weight(1f), icon = Icons.Rounded.Folder) {}
                    }
                }
            }
            item { SectionHeader("Sent and sending") }
            FakeData.uploads.forEachIndexed { i, u ->
                item {
                    CardSegment(i, FakeData.uploads.size) {
                        OutboxRow(u, if (u.id == 1L) ke.co.kavangi.dannex.downloads.Live(u.sent, u.size, 1_300_000, 1) else null, names[u.computerId].orEmpty(), fmt, {}, {}, {})
                    }
                }
            }
        }
    }

    @Test fun send_away() = rule.shoot("after", "send-away") {
        Box(Modifier.fillMaxSize().background(Color(0x99000000)), contentAlignment = Alignment.BottomCenter) {
            AwayQuestion(FakeData.computers[1], 3, {}, {}, inDialog = false)
        }
    }

    @Composable
    private fun Sheet(content: @Composable () -> Unit) {
        Box(Modifier.fillMaxSize().background(Color(0x66000000)), contentAlignment = Alignment.BottomCenter) {
            Column(Modifier.padding(10.dp).fillMaxWidth().clip(RoundedCornerShape(28.dp)).background(Ddm.colors.raised).padding(vertical = 18.dp)) {
                content()
            }
        }
    }

    @Composable
    private fun SheetHead(title: String, sub: String) {
        Row(Modifier.padding(horizontal = 22.dp), verticalAlignment = Alignment.CenterVertically) {
            androidx.compose.foundation.Image(painterResource(R.drawable.ddm_comet_tile), contentDescription = null, modifier = Modifier.size(36.dp))
            Spacer(Modifier.size(12.dp))
            Column {
                Text(title, style = MaterialTheme.typography.titleMedium)
                Text(sub, style = MaterialTheme.typography.bodySmall, maxLines = 2)
            }
        }
        Spacer(Modifier.height(14.dp))
    }

    @Test fun share_link() = rule.shoot("after", "share-link") {
        Sheet {
            SheetHead("Download with DDM", "Big Buck Bunny (1080p)")
            ShareItems(
                listOf(ShareItem("link", "Big Buck Bunny (1080p)", "⁦https://example.org/videos/big_buck_bunny_1080p.mp4⁩", "big_buck_bunny_1080p.mp4")),
                setOf("link"), { _, _ -> },
            )
            Spacer(Modifier.height(12.dp))
            TargetList(FakeData.computers.take(2), selected = "b2", onSelect = {})
            AwayNote("Office laptop")
            PillButton("Send when it's back", Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {}
        }
    }

    @Test fun share_files() = rule.shoot("after", "share-files") {
        Sheet {
            SheetHead("Send to a computer", "4 files")
            ShareItems(
                listOf(
                    ShareItem("f0", "IMG_20261204_101533.jpg", "4.0 MB", "a.jpg"),
                    ShareItem("f1", "IMG_20261204_101602.jpg", "3.7 MB", "a.jpg"),
                    ShareItem("f2", "VID_20261204_101710.mp4", "88 MB", "a.mp4"),
                    ShareItem("f3", "Receipt.pdf", "220 KB", "a.pdf"),
                ),
                setOf("f0", "f2", "f3"), { _, _ -> },
            )
            Spacer(Modifier.height(12.dp))
            TargetList(FakeData.computers.take(1), selected = "a1", onSelect = {}, showPhone = false)
            Spacer(Modifier.height(10.dp))
            PillButton("Send all (3)", Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {}
        }
    }

    @Test fun share_post() = rule.shoot("after", "share-post", looks = listOf(Look.DARK, Look.LIGHT)) {
        Sheet {
            SheetHead("Download with DDM", "A post with 3 videos and photos")
            ShareItems(
                listOf(
                    ShareItem("m0", "Video 1 · 1080p", "0:42", "a.mp4"),
                    ShareItem("m1", "Photo 2", "1440 × 1800", "a.jpg"),
                    ShareItem("m2", "Video 3 · 720p", "1:05", "a.mp4"),
                ),
                setOf("m0", "m1", "m2"), { _, _ -> },
                title = "Found in this post",
            )
            Spacer(Modifier.height(12.dp))
            TargetList(FakeData.computers.take(1), selected = "phone", onSelect = {})
            Spacer(Modifier.height(10.dp))
            PillButton("Download all (3)", Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {}
        }
    }

    @Test fun share_sent() = rule.shoot("after", "share-sent", looks = listOf(Look.DARK, Look.LIGHT)) {
        Sheet {
            SheetHead("Download with DDM", "Big Buck Bunny (1080p)")
            SentCard(Sent.OnComputer("Studio PC"))
        }
    }

    @Test fun welcome() = rule.shoot("after", "welcome") {
        WelcomeScreen({}, {})
    }

    @Test fun pair_done() = rule.shoot("after", "pair-done", settleMs = 400) {
        LargeTitleScreen(title = "Pair a computer", subtitle = "With DDM's QR code", navigation = {}) {
            item { PairedMoment("Studio PC") }
        }
    }

    @Test fun setup_card() = rule.shoot("after", "setup-card", looks = listOf(Look.DARK, Look.LIGHT, Look.RTL)) {
        LargeTitleScreen(title = stringResource(R.string.tab_phone), subtitle = "") {
            item { SetupCard(onPair = {}, onHide = {}) }
        }
    }

    @Test fun library() = rule.shoot("after", "library") {
        LargeTitleScreen(title = "Player", subtitle = "Play what you downloaded") {
            item { Card { OneRow("Open a file", summary = "Video or music on this phone", leading = { IconBadge(Icons.Rounded.FolderOpen, Ddm.colors.accent) }, onClick = {}) } }
            item { SectionHeader("Continue") }
            item {
                LazyRow(contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    item { ContinueCard("Big_Buck_Bunny_1080p.mp4", "4:12 of 9:56", 0.42f, "Forget", {}, {}) }
                    item { ContinueCard("Kenyan jazz session.mp3", "21:40 of 58:03", 0.37f, "Forget", {}, {}) }
                    item { ContinueCard("Sintel-4k.mkv", "2:03 of 14:48", 0.14f, "Forget", {}, {}) }
                }
            }
            item { SectionHeader("On this phone") }
            val names = listOf("Big_Buck_Bunny_1080p.mp4", "Kenyan jazz session.mp3", "Tears_of_Steel_4k.mov")
            names.forEachIndexed { i, n ->
                item { CardSegment(i, names.size) { OneRow(n, summary = "691 MB", leading = { KindIcon(n) }, onClick = {}) } }
            }
        }
    }
}
