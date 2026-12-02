package ke.co.kavangi.dannex

import android.content.Context
import android.content.Intent
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.test.core.app.ActivityScenario
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import ke.co.kavangi.dannex.share.ShareActivity
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** The share sheet on the phone, as another app's Share opens it. */
@RunWith(AndroidJUnit4::class)
class ShareOnPhoneTest {
    @get:Rule
    val compose = createEmptyComposeRule()

    private val context: Context = ApplicationProvider.getApplicationContext()

    @Test
    fun a_tiktok_share_shows_its_link() {
        val text = "Watch this video on TikTok Lite! https://vm.tiktok.com/ZMtest123/ #fyp"
        val i = Intent(context, ShareActivity::class.java).setAction(Intent.ACTION_SEND).setType("text/plain")
            .putExtra(Intent.EXTRA_TEXT, text)
        ActivityScenario.launch<ShareActivity>(i).use {
            compose.waitUntil(10_000) { compose.onAllNodes(hasText("vm.tiktok.com", substring = true)).fetchSemanticsNodes().isNotEmpty() }
            compose.onNodeWithText(context.getString(R.string.share_title)).assertExists()
        }
    }

}
