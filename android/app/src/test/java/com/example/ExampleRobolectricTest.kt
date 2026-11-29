package com.example

import android.content.Context
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.LayoutDirection
import androidx.test.core.app.ApplicationProvider
import com.example.ui.components.AddDownloadDialog
import com.example.ui.screens.settings.AboutScreen
import com.example.ui.screens.settings.LicensesScreen
import com.example.ui.theme.DannexTheme
import com.example.ui.theme.ThemePreference
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class ExampleRobolectricTest {

    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun `app_name and launcher_label match specification`() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        assertEquals("Dannex Download Manager", context.getString(R.string.app_name))
        assertEquals("DDM", context.getString(R.string.launcher_label))
    }

    @Test
    fun `about screen shows required copyright and GPL license`() {
        composeRule.setContent {
            DannexTheme(themePreference = ThemePreference.DARK) {
                AboutScreen(onBack = {})
            }
        }
        composeRule.waitForIdle()
        composeRule.onNodeWithText("Copyright © 2026 Riskraptor").assertIsDisplayed()
        composeRule.onNodeWithText("Licensed under GPL-3.0-or-later").assertIsDisplayed()
    }

    @Test
    fun `licenses screen lists libtorrent4j and media3 in RTL layout`() {
        composeRule.setContent {
            CompositionLocalProvider(LocalLayoutDirection provides LayoutDirection.Rtl) {
                DannexTheme(themePreference = ThemePreference.LIGHT) {
                    LicensesScreen(onBack = {})
                }
            }
        }
        composeRule.waitForIdle()
        composeRule.onNodeWithTag("licenses_list")
            .performScrollToNode(hasText("AndroidX Media3 (ExoPlayer, UI, Session, OkHttp DataSource)"))
        composeRule.onNodeWithText("AndroidX Media3 (ExoPlayer, UI, Session, OkHttp DataSource)").assertIsDisplayed()
        composeRule.onNodeWithTag("licenses_list").performScrollToNode(hasText("libtorrent4j"))
        composeRule.onNodeWithText("libtorrent4j").assertIsDisplayed()
        composeRule.onNodeWithTag("licenses_back_button").performClick()
    }

    @Test
    fun `add download dialog validates link and submits URL`() {
        var submittedUrl: String? = null
        composeRule.setContent {
            DannexTheme(themePreference = ThemePreference.DARK) {
                AddDownloadDialog(
                    pairedComputers = emptyList(),
                    onDismiss = {},
                    onSubmitUrl = { url, _, _ -> submittedUrl = url },
                    onPickTorrentFile = { _, _ -> }
                )
            }
        }
        composeRule.waitForIdle()
        // Empty input triggers validation error
        composeRule.onNodeWithTag("confirm_add_download_button").performClick()
        composeRule.waitForIdle()
        composeRule.onNodeWithText("Enter a valid HTTP, HTTPS, or magnet link.").assertIsDisplayed()

        // Valid HTTPS link submits cleanly
        composeRule.onNodeWithTag("add_url_input").performTextInput("https://example.org/archive.zip")
        composeRule.onNodeWithTag("confirm_add_download_button").performClick()
        composeRule.waitForIdle()
        assertEquals("https://example.org/archive.zip", submittedUrl)
    }
}
