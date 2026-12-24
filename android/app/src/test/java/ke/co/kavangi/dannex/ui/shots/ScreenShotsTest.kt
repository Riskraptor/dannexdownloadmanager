package ke.co.kavangi.dannex.ui.shots

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.mainTabs
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.OneRow
import ke.co.kavangi.dannex.ui.oneui.SkeletonComputer
import ke.co.kavangi.dannex.ui.computers.ComputerCard
import ke.co.kavangi.dannex.ui.computers.PairSteps
import ke.co.kavangi.dannex.ui.computers.PlumBadge
import androidx.compose.material.icons.rounded.Upload
import ke.co.kavangi.dannex.ui.oneui.EmptyState
import ke.co.kavangi.dannex.ui.oneui.FloatingAction
import ke.co.kavangi.dannex.ui.oneui.FloatingBarActionSpace
import ke.co.kavangi.dannex.ui.oneui.FloatingNav
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SkeletonRow
import ke.co.kavangi.dannex.ui.phone.KindIcon
import ke.co.kavangi.dannex.ui.rememberFormats
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The phone app's screens after the 2.3 overhaul, drawn from the parts the screens use. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class ScreenShotsTest {
    @get:Rule val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    @Composable
    private fun Tabs(selected: Int, action: Boolean) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
            FloatingNav(
                items = mainTabs(),
                selected = selected,
                onSelect = {},
                action = if (action) ({ FloatingAction(Icons.Rounded.Add, "Add", {}) }) else null,
            )
        }
    }

    @Test fun phone_empty() = rule.shoot("after", "phone-empty") {
        LargeTitleScreen(title = stringResource(R.string.tab_phone), subtitle = "") {
            item {
                EmptyState(
                    stringResource(R.string.empty_phone_title),
                    stringResource(R.string.empty_phone_text),
                    scene = Scene.PHONE,
                    action = { PillButton(stringResource(R.string.action_add_download)) {} },
                )
            }
        }
        Tabs(0, true)
    }

    @Test fun phone_loading() = rule.shoot("after", "phone-loading", looks = listOf(Look.DARK, Look.LIGHT)) {
        LargeTitleScreen(title = stringResource(R.string.tab_phone), subtitle = "") {
            items(5) { i -> CardSegment(i, 5) { SkeletonRow() } }
        }
        Tabs(0, true)
    }

    @Test fun computers() = rule.shoot("after", "computers", settleMs = 3_000) {
        val fmt = rememberFormats()
        LargeTitleScreen(title = stringResource(R.string.tab_computers), subtitle = "1 connected", bottomSpace = FloatingBarActionSpace) {
            FakeData.computers.forEach { s -> item { ComputerCard(s, fmt, {}, {}, {}) } }
            item {
                Card {
                    OneRow("Sending 2 files", summary = "Wedding video.mp4", leading = { PlumBadge(Icons.Rounded.Upload) }, onClick = {})
                }
            }
        }
        Tabs(3, true)
    }

    @Test fun computers_empty() = rule.shoot("after", "computers-empty") {
        LargeTitleScreen(title = stringResource(R.string.tab_computers), subtitle = "None paired") {
            item {
                EmptyState(
                    "Pair a computer",
                    "Watch and control the downloads of DDM on your computer, send it links, and receive the files it sends you.",
                    scene = Scene.COMPUTER,
                    action = { PillButton("Pair") {} },
                )
            }
            item { PairSteps() }
        }
        Tabs(3, false)
    }

    @Test fun computers_loading() = rule.shoot("after", "computers-loading", looks = listOf(Look.DARK, Look.LIGHT)) {
        LargeTitleScreen(title = stringResource(R.string.tab_computers), subtitle = "") {
            items(2) { SkeletonComputer() }
        }
        Tabs(3, false)
    }

    @Test fun kinds() =rule.shoot("after", "kind-icons", looks = listOf(Look.DARK, Look.LIGHT)) {
        Row(Modifier.padding(24.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            listOf("a.mp4", "a.mp3", "a.jpg", "a.zip", "a.pdf", "a.apk", "a.bin").forEach { Box(Modifier.size(48.dp)) { KindIcon(it) } }
        }
    }
}
