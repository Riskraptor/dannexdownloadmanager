package ke.co.kavangi.dannex

import android.content.Context
import android.content.Intent
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import ke.co.kavangi.dannex.data.ShareTarget
import ke.co.kavangi.dannex.share.ShareActivity
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The share sheet on the phone, as another app's Share opens it. */
@RunWith(AndroidJUnit4::class)
class ShareOnPhoneTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val context: Context = ApplicationProvider.getApplicationContext()

    private fun shareText(text: String): Intent =
        Intent(context, ShareActivity::class.java).setAction(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)

    @Test
    fun a_link_among_the_words_shared_is_shown() {
        val text = "Watch this film on Open Films! https://example.org/ZMtest123/ #films"
        ActivityScenario.launch<ShareActivity>(shareText(text)).use {
            compose.waitUntil(10_000) { compose.onAllNodes(hasText("https://example.org/ZMtest123/", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            compose.onNodeWithText(context.getString(R.string.share_title)).assertExists()
        }
    }

    @Test
    fun ask_where_to_save_holds_for_a_shared_link_even_when_the_phone_is_remembered() {
        val g = context.graph
        val before = runBlocking { g.settings.current() }
        val count = runBlocking { g.db.downloads().observe().first().size }
        try {
            runBlocking {
                g.settings.update { it.copy(askFolder = true, targets = it.targets + (ShareTarget.KIND_LINK to ShareTarget.PHONE)) }
            }
            ActivityScenario.launch<ShareActivity>(shareText("https://example.org/files/report.pdf")).use {
                // The folder is offered, and nothing starts by itself while it hasn't been chosen.
                compose.waitUntil(10_000) { compose.onAllNodes(hasText(context.getString(R.string.add_folder))).fetchSemanticsNodes().isNotEmpty() }
                Thread.sleep(1_500)
                compose.onNodeWithText(context.getString(R.string.add_folder)).assertExists()
                assertEquals(count, runBlocking { g.db.downloads().observe().first().size })
            }
        } finally {
            runBlocking { g.settings.replace(before) }
        }
    }
}
