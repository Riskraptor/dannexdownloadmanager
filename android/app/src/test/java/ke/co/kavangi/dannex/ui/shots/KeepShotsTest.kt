package ke.co.kavangi.dannex.ui.shots

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.core.Maker
import ke.co.kavangi.dannex.core.Makers
import ke.co.kavangi.dannex.core.Stopped
import ke.co.kavangi.dannex.ui.phone.KeepRunningSteps
import ke.co.kavangi.dannex.ui.phone.StoppedCard
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The phone stopped the downloads: the card that says so, and the steps for each maker's phones. */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(sdk = [35], application = android.app.Application::class, qualifiers = "w400dp-h860dp-xhdpi")
class KeepShotsTest {
    @get:Rule val rule = createComposeRule()

    @Before fun on() = Shots.requireOn()

    @Test fun card() = rule.shoot("keep", "card") {
        Column(Modifier.padding(top = 40.dp)) {
            StoppedCard(Stopped(1_766_000_000_000, 1), {}, {})
            Spacer(Modifier.height(24.dp))
            StoppedCard(Stopped(1_766_000_000_000, 3), {}, {})
        }
    }

    @Composable
    private fun Steps(maker: Maker, sdk: Int = 35, restricted: Boolean = true, allowed: Boolean = false) {
        Column(Modifier.padding(top = 40.dp)) {
            KeepRunningSteps(maker, Makers.steps(maker, sdk, restricted, "ke.co.kavangi.dannex", "Dannex Download Manager"), allowed) {}
        }
    }

    @Test fun tecno() = rule.shoot("keep", "steps-tecno") { Steps(Maker.TRANSSION) }

    @Test fun tecno_allowed() = rule.shoot("keep", "steps-tecno-allowed", looks = listOf(Look.DARK, Look.LIGHT)) { Steps(Maker.TRANSSION, allowed = true) }

    @Test fun xiaomi() = rule.shoot("keep", "steps-xiaomi") { Steps(Maker.XIAOMI) }

    @Test fun samsung() = rule.shoot("keep", "steps-samsung") { Steps(Maker.SAMSUNG) }

    @Test fun huawei() = rule.shoot("keep", "steps-huawei", looks = listOf(Look.LIGHT, Look.LONG)) { Steps(Maker.HUAWEI, sdk = 29) }

    @Test fun oppo() = rule.shoot("keep", "steps-oppo", looks = listOf(Look.LIGHT, Look.LONG)) { Steps(Maker.OPPO) }

    @Test fun other() = rule.shoot("keep", "steps-other", looks = listOf(Look.DARK, Look.LIGHT)) { Steps(Maker.OTHER) }
}
