package ke.co.kavangi.dannex.ui.shots

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.DriveFileRenameOutline
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.queues.Standing
import ke.co.kavangi.dannex.queues.label
import ke.co.kavangi.dannex.queues.words
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.CardSegment
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.SectionHeader
import ke.co.kavangi.dannex.ui.oneui.rememberReorderState
import ke.co.kavangi.dannex.ui.phone.Entry
import ke.co.kavangi.dannex.ui.queues.InsideRow
import ke.co.kavangi.dannex.ui.queues.LateCard
import ke.co.kavangi.dannex.ui.queues.QueueCard
import ke.co.kavangi.dannex.ui.queues.QueueHero
import ke.co.kavangi.dannex.ui.queues.QueueRulesPart
import ke.co.kavangi.dannex.ui.queues.QueueView
import ke.co.kavangi.dannex.ui.rememberFormats
import ke.co.kavangi.dannex.ui.theme.Ddm
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The queues' screens: every queue's card, and one queue's page. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class QueueShotsTest {
    @get:Rule val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    @Composable
    private fun Queues(views: List<QueueView>, late: Boolean = false) {
        val fmt = rememberFormats()
        val list = rememberLazyListState()
        val drag = rememberReorderState(list, { true }, { _, _ -> }, {})
        LargeTitleScreen(title = stringResource(R.string.queues_title), navigation = { BackButton {} }, state = list) {
            item {
                Text(
                    stringResource(R.string.queues_about), style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary,
                    modifier = Readable.padding(horizontal = 28.dp, vertical = 8.dp),
                )
            }
            if (late) item { LateCard() }
            itemsIndexed(views) { i, v -> QueueCard(v, fmt, Modifier, drag.takeIf { i > 0 && views.size > 2 }, null, null, {}) {} }
            item {
                Box(Readable.padding(horizontal = 20.dp, vertical = 14.dp)) { PillButton(stringResource(R.string.queue_add), Modifier.fillMaxWidth(), icon = Icons.Rounded.Add) {} }
            }
        }
    }

    @Test fun queues() = rule.shoot("queues", "queues") { Queues(FakeQueues.views) }

    @Test fun queues_late() = rule.shoot("queues", "queues-late", looks = listOf(Look.LIGHT, Look.LONG)) { Queues(FakeQueues.views.take(2), late = true) }

    @Composable
    private fun Page(v: QueueView, from: Int = 0) {
        val fmt = rememberFormats()
        val context = LocalContext.current
        val list = rememberLazyListState(from)
        val drag = rememberReorderState(list, { true }, { _, _ -> }, {})
        LargeTitleScreen(
            title = v.q.label(context), navigation = { BackButton {} },
            actions = {
                ActionIcon(Icons.Rounded.DriveFileRenameOutline, "x") {}
                ActionIcon(Icons.Rounded.DeleteOutline, "x") {}
            },
            state = list, bottomSpace = 24.dp,
        ) {
            item { QueueHero(v, fmt) {} }
            item { Column { QueueRulesPart(v.q, fmt, {}, {}) } }
            item { SectionHeader(stringResource(R.string.queue_inside)) }
            itemsIndexed(v.items) { i, d ->
                CardSegment(i, v.items.size) { InsideRow(Entry.Download(d, null), fmt, { "" }, v.standing.words(context, fmt, v.q.timed, FakeQueues.now), drag, null, null) {} }
            }
        }
    }

    @Test fun queue() = rule.shoot("queues", "queue") { Page(FakeQueues.views[1]) }

    /** The whole page at once, as tall as it is. */
    @Test
    @Config(qualifiers = "w400dp-h1900dp-xhdpi")
    fun queue_whole() = rule.shoot("queues", "queue-whole") { Page(FakeQueues.views[1]) }

    @Test fun queue_stopped() = rule.shoot("queues", "queue-stopped", looks = listOf(Look.DARK, Look.LONG)) {
        Page(FakeQueues.views[1].let { it.copy(standing = Standing.Stopped((it.standing as Standing.Closed).opens)) })
    }

    @Test
    @Config(qualifiers = "w860dp-h400dp-land-xhdpi")
    fun queue_landscape() = rule.shoot("queues", "queue-landscape", looks = listOf(Look.DARK)) { Page(FakeQueues.views[1]) }

    @Test
    @Config(qualifiers = "w1100dp-h800dp-land-mdpi")
    fun queues_tablet() = rule.shoot("queues", "queues-tablet", looks = listOf(Look.DARK, Look.LIGHT)) { Queues(FakeQueues.views) }
}
