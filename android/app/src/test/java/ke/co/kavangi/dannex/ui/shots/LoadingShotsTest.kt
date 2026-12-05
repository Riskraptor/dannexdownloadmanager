package ke.co.kavangi.dannex.ui.shots

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.downloads.Live
import ke.co.kavangi.dannex.player.Pill
import ke.co.kavangi.dannex.remote.ComputerState
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.Hit
import ke.co.kavangi.dannex.remote.Link
import ke.co.kavangi.dannex.ui.computers.ComputerCard
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.library.LoadingSection
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.CometOrbit
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.LocalReducedMotion
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Progress
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SkeletonComputer
import ke.co.kavangi.dannex.ui.oneui.SkeletonFile
import ke.co.kavangi.dannex.ui.oneui.SkeletonHit
import ke.co.kavangi.dannex.ui.oneui.SkeletonRow
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.Waiting
import ke.co.kavangi.dannex.ui.pair.PairStep
import ke.co.kavangi.dannex.ui.pair.PairTrack
import ke.co.kavangi.dannex.ui.pair.PairingMoment
import ke.co.kavangi.dannex.ui.phone.TorrentLoading
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.search.AskingLine
import ke.co.kavangi.dannex.ui.search.HitRow
import ke.co.kavangi.dannex.ui.search.ResultLoading
import ke.co.kavangi.dannex.ui.search.SearchBox
import ke.co.kavangi.dannex.ui.share.ShareBusy
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.transfer.OutboxRow
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Every wait on the phone, pictured mid-motion: the shapes of what comes (shimmering), the comet
 * going round while a computer is asked, the comet crossing a bar whose end isn't known.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class LoadingShotsTest {
    @get:Rule val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    private val hits = listOf(
        Hit("08ada5a7a6183aae1e09d831df6748d566095a10", "Sintel (2010) 4K HDR", 1_800L shl 20, 41, 63, 1_764_000_000, null, "video", "magnet:?", 2),
        Hit("dd8255ecdc7ca55fb0bbf81323d87062db1f6d1c", "Big Buck Bunny 1080p", 691L shl 20, 120, 18, 1_763_000_000, null, "video", "magnet:?", 1),
        Hit("c9e15763f722f23e98a29decdfae341b98d53056", "Cosmos Laundromat", 1_200L shl 20, 9, 4, 1_762_000_000, null, "video", "magnet:?", 3),
    )

    @Composable
    private fun SearchPage(content: androidx.compose.foundation.lazy.LazyListScope.() -> Unit) {
        LargeTitleScreen(title = stringResource(R.string.search_title), subtitle = stringResource(R.string.search_on_which, "Studio PC"), content = content)
    }

    @Composable
    private fun Asking() = SearchPage {
        item { SearchBox("sintel", {}, {}, {}) }
        item { AskingLine("Studio PC") }
        repeat(6) { i -> item { CardSegment(i, 6) { SkeletonHit(index = i) } } }
    }

    // The first page asked of the computer: who is asked, then the rows' shapes.
    @Test fun search_asking() = rule.shoot("loading", "search-asking") { Asking() }

    // The light mid-way across the shapes (a third into its sweep: the frames' clock is at 2.78 s,
    // its cycle 2.3 s).
    @Test fun search_asking_sweep_light() = rule.shoot("loading", "search-asking-sweep", looks = listOf(Look.LIGHT), settleMs = 2_748) { Asking() }

    @Test fun search_asking_sweep_dark() = rule.shoot("loading", "search-asking-sweep", looks = listOf(Look.DARK), settleMs = 2_748) { Asking() }

    // The same with the system's animations removed: the shapes still, nothing moving.
    @Test fun search_asking_still() = rule.shoot("loading", "search-asking-still", looks = listOf(Look.DARK, Look.LIGHT)) {
        CompositionLocalProvider(LocalReducedMotion provides true) { Asking() }
    }

    // New words over the results shown: they stay, the comet runs along the box's foot; the next
    // page's first row's shape ends the card.
    @Test fun search_renewing() = rule.shoot("loading", "search-renewing") {
        val fmt = rememberFormats()
        SearchPage {
            item { SearchBox("sintel 4k", {}, {}, {}, renewing = true) }
            hits.forEachIndexed { i, h -> item { CardSegment(i, hits.size + 1) { HitRow(h, fmt) {} } } }
            item { CardSegment(hits.size, hits.size + 1) { SkeletonHit(index = hits.size) } }
        }
    }

    // The computer out of reach a moment: DDM asks it again by itself, the comet going round it
    // meanwhile.
    @Test fun search_away_retrying() = rule.shoot("loading", "search-away-retrying") {
        SearchPage {
            item { SearchBox("sintel", {}, {}, {}) }
            item {
                EmptyState(
                    stringResource(R.string.search_away_title, "Studio PC"),
                    failureText(Failure.UNREACHABLE) + "\n\n" + stringResource(R.string.search_asking_again),
                    scene = Scene.COMPUTER,
                    waiting = true,
                    action = { SoftButton(stringResource(R.string.action_try_again)) {} },
                )
            }
        }
    }

    // A magnet link asked of the DHT by the computer.
    @Test fun search_looking_up() = rule.shoot("loading", "search-looking-up") {
        SearchPage {
            item { SearchBox("magnet:?xt=urn:btih:08ada5a7a6183aae1e09d831df6748d566095a10", {}, {}, {}) }
            item {
                EmptyState(
                    stringResource(R.string.search_looking_up_title), stringResource(R.string.search_looking_up_text),
                    scene = Scene.SEARCH, waiting = true,
                )
            }
        }
    }

    // A result's page while the computer is asked for its files.
    @Test fun result_loading() = rule.shoot("loading", "result-loading") {
        LargeTitleScreen(title = stringResource(R.string.search_result_title), navigation = { BackButton {} }) {
            item { ResultLoading() }
        }
    }

    // Pairing: the comet round the computer, the step it is at in words and on its line.
    @Test fun pair_reaching() = rule.shoot("loading", "pair-reaching") {
        LargeTitleScreen(title = stringResource(R.string.pair_title), navigation = { BackButton {} }) {
            item { PairingMoment("192.168.1.20", PairStep.REACHING) }
        }
    }

    @Test fun pair_pairing() = rule.shoot("loading", "pair-pairing") {
        LargeTitleScreen(title = stringResource(R.string.pair_title), navigation = { BackButton {} }) {
            item { PairingMoment("192.168.1.20", PairStep.PAIRING) }
        }
    }

    // Failed while checking it is the one: the line stops red where it failed.
    @Test fun pair_failed() = rule.shoot("loading", "pair-failed") {
        LargeTitleScreen(title = stringResource(R.string.pair_title), navigation = { BackButton {} }) {
            item {
                Card {
                    Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                        PairTrack(PairStep.CHECKING, Modifier.padding(bottom = 6.dp), failed = true)
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(Icons.Rounded.ErrorOutline, contentDescription = null, tint = Ddm.colors.bad)
                            Spacer(Modifier.size(12.dp))
                            Text(failureText(Failure.CA_MISMATCH), style = MaterialTheme.typography.bodyLarge)
                        }
                        PillButton(stringResource(R.string.action_try_again), Modifier.fillMaxWidth()) {}
                    }
                }
            }
        }
    }

    // Computers being reached (just started) and looked for on the network: a ring goes out from
    // the dot, the figures' shapes until the list comes.
    @Test fun computers_connecting() = rule.shoot("loading", "computers-connecting") {
        val fmt = rememberFormats()
        LargeTitleScreen(title = stringResource(R.string.computers_title)) {
            item { ComputerCard(ComputerState(FakeData.pc, link = Link.CONNECTING), fmt, {}, {}, {}) }
            item { ComputerCard(ComputerState(FakeData.laptop, link = Link.LOOKING), fmt, {}, {}, {}) }
        }
    }

    // The paired computers not read yet (the app's first moments, slow storage).
    @Test fun computers_reading() = rule.shoot("loading", "computers-reading") {
        LargeTitleScreen(title = stringResource(R.string.computers_title)) {
            item { SkeletonComputer() }
        }
    }

    // The phone's list not read yet.
    @Test fun phone_reading() = rule.shoot("loading", "phone-reading") {
        LargeTitleScreen(title = stringResource(R.string.phone_title)) {
            repeat(4) { i -> item { CardSegment(i, 4) { SkeletonRow() } } }
        }
    }

    // The Player tab's sections not read yet.
    @Test fun library_reading() = rule.shoot("loading", "library-reading") {
        LargeTitleScreen(title = stringResource(R.string.player_title)) {
            item { LoadingSection() }
            item { LoadingSection(rows = 2) }
        }
    }

    // A torrent's page opened before the torrents are listed (from a notification).
    @Test fun torrent_reading() = rule.shoot("loading", "torrent-reading") {
        LargeTitleScreen(title = stringResource(R.string.torrent_title), navigation = { BackButton {} }) {
            item { TorrentLoading() }
        }
    }

    // A magnet's file list asked of its peers: the comet crosses its bar, the files' shapes below.
    @Test fun torrent_metadata() = rule.shoot("loading", "torrent-metadata") {
        LargeTitleScreen(title = "Sintel (2010) 4K", subtitle = "Getting the file list", navigation = { BackButton {} }) {
            item {
                Card {
                    Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Progress(null)
                        Text("0 B/s · 3 peers", style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
            item {
                Text(
                    stringResource(R.string.torrent_metadata_wait),
                    style = MaterialTheme.typography.bodyMedium,
                    color = Ddm.colors.textSecondary,
                    modifier = Modifier.padding(start = 28.dp, end = 28.dp, top = 16.dp, bottom = 4.dp),
                )
            }
            item { Waiting { Card { repeat(3) { i -> SkeletonFile(index = i) } } } }
        }
    }

    // A shared post being looked at by the computer.
    @Test fun share_looking() = rule.shoot("loading", "share-looking") {
        Column(Modifier.fillMaxWidth().padding(top = 24.dp)) {
            Card { Column(Modifier.padding(vertical = 14.dp)) { ShareBusy(stringResource(R.string.share_looking, "Studio PC")) } }
        }
    }

    // A file's checksum read before it goes (its share known: the comet fills), another sending.
    @Test fun send_checking() = rule.shoot("loading", "send-checking") {
        val fmt = rememberFormats()
        LargeTitleScreen(title = stringResource(R.string.send_title), navigation = { BackButton {} }) {
            item {
                Card {
                    OutboxRow(FakeData.uploads[1], null, "Office laptop", fmt, {}, {}, checking = 0.42f)
                    OutboxRow(FakeData.uploads[0], Live((2.6 * (1 shl 20)).toLong(), 4L shl 20, 1_300_000, 1), "Studio PC", fmt, {}, {})
                }
            }
        }
    }

    // A computer's video starting in the player: the comet round the middle, where it comes from.
    @Test fun player_starting() = rule.shoot("loading", "player-starting", looks = listOf(Look.DARK, Look.RTL, Look.LONG)) {
        Box(Modifier.fillMaxSize().background(Color.Black)) {
            CometOrbit(Modifier.align(Alignment.Center), size = 112.dp, track = Color.White.copy(alpha = 0.16f))
            Pill(stringResource(R.string.player_from, "Studio PC"), Modifier.align(Alignment.Center).padding(top = 190.dp))
        }
    }
}
