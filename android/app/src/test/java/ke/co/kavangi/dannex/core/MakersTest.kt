package ke.co.kavangi.dannex.core

import android.app.Application
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ActivityInfo
import android.provider.Settings
import androidx.test.core.app.ApplicationProvider
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import java.io.File

/** Each maker's phones: whose they are, what to allow there, and the screen it is on. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = Application::class)
class MakersTest {
    private val context = ApplicationProvider.getApplicationContext<Context>()

    private fun steps(m: Maker, sdk: Int, restricted: Boolean = false) = Makers.steps(m, sdk, restricted, "ke.co.kavangi.dannex", "Dannex")
    private fun kinds(m: Maker, sdk: Int) = steps(m, sdk).map { it.kind }
    private fun classes(m: Maker, sdk: Int) = steps(m, sdk).flatMap { it.screens }.mapNotNull { it.cls }

    @Test
    fun the_brands_of_one_house_are_one_maker() {
        fun of(manufacturer: String, brand: String = manufacturer, sdk: Int = 34) = Maker.of(manufacturer, brand, sdk)
        assertEquals(Maker.TRANSSION, of("TECNO", "TECNO"))
        assertEquals(Maker.TRANSSION, of("TECNO MOBILE LIMITED", "TECNO"))
        assertEquals(Maker.TRANSSION, of("INFINIX", "Infinix"))
        assertEquals(Maker.TRANSSION, of("INFINIX MOBILITY LIMITED", "Infinix"))
        assertEquals(Maker.TRANSSION, of("itel", "Itel"))
        assertEquals(Maker.XIAOMI, of("Xiaomi", "Redmi"))
        assertEquals(Maker.XIAOMI, of("Xiaomi", "POCO"))
        assertEquals(Maker.OPPO, of("realme"))
        assertEquals(Maker.OPPO, of("OPPO"))
        assertEquals(Maker.VIVO, of("vivo", "iQOO"))
        assertEquals(Maker.HUAWEI, of("HUAWEI"))
        assertEquals(Maker.HONOR, of("HUAWEI", "HONOR"))
        assertEquals(Maker.HONOR, of("HONOR"))
        assertEquals(Maker.SAMSUNG, of("samsung"))
        assertEquals(Maker.OTHER, of("Google", "google"))
        assertEquals(Maker.OTHER, of("", ""))
        // OnePlus had screens of its own until Android 11, then Oppo's.
        assertEquals(Maker.ONEPLUS, of("OnePlus", sdk = 30))
        assertEquals(Maker.OPPO, of("OnePlus", sdk = 31))
    }

    @Test
    fun androids_own_question_comes_first_and_only_while_it_is_open() {
        for (m in Maker.entries) {
            assertEquals(m.name, MakerStep.Kind.ANDROID, steps(m, 34, restricted = true).first().kind)
            assertFalse(m.name, steps(m, 34).any { it.kind == MakerStep.Kind.ANDROID })
            assertTrue("$m has something to do", steps(m, 34).isNotEmpty())
            assertEquals("$m: each thing once", steps(m, 34).size, kinds(m, 34).toSet().size)
        }
    }

    @Test
    fun each_maker_leads_to_its_own_screens() {
        assertEquals("com.cyin.himgr.autostart.AutoStartActivity", classes(Maker.TRANSSION, 33).first())
        assertEquals("com.miui.permcenter.autostart.AutoStartManagementActivity", classes(Maker.XIAOMI, 34).first())
        assertEquals("com.vivo.permissionmanager.activity.BgStartUpManagerActivity", classes(Maker.VIVO, 34).first())
        assertEquals("com.coloros.safecenter.permission.startup.StartupAppListActivity", classes(Maker.OPPO, 29).first())
        assertEquals("from ColorOS 12 the app's own page has both", emptyList<String>(), classes(Maker.OPPO, 33))
        assertEquals("com.hihonor.systemmanager.startupmgr.ui.StartupNormalAppListActivity", classes(Maker.HONOR, 33).first())
        // Huawei's "App launch", and the older "Protected apps".
        assertEquals("com.huawei.systemmanager.startupmgr.ui.StartupNormalAppListActivity", classes(Maker.HUAWEI, 29).first())
        assertEquals("com.huawei.systemmanager.optimize.process.ProtectActivity", classes(Maker.HUAWEI, 24).first())
        val samsung = steps(Maker.SAMSUNG, 34).first().screens.first()
        assertEquals("com.samsung.android.sm.ACTION_OPEN_CHECKABLE_LISTACTIVITY", samsung.action)
        assertEquals("Never sleeping apps", 2, samsung.extras["activity_type"])
    }

    @Test
    fun the_battery_page_of_a_xiaomi_is_asked_for_this_app() {
        val s = steps(Maker.XIAOMI, 34).first { it.kind == MakerStep.Kind.BATTERY }.screens.single()
        val i = Makers.intent(s)
        assertEquals("ke.co.kavangi.dannex", i.getStringExtra("package_name"))
        assertEquals("Dannex", i.getStringExtra("package_label"))
    }

    @Test
    fun a_screen_the_phone_lacks_is_passed_over_for_the_next() {
        val step = steps(Maker.TRANSSION, 33).first { it.kind == MakerStep.Kind.AUTOSTART }
        // Only the second one is on this phone.
        install(step.screens[1])
        Makers.open(context, step)
        assertEquals(step.screens[1].cls, started()?.component?.className)
    }

    @Test
    fun a_screen_other_apps_may_not_open_is_passed_over() {
        val step = steps(Maker.TRANSSION, 33).first { it.kind == MakerStep.Kind.AUTOSTART }
        install(step.screens[0], exported = false)
        install(step.screens[1], permission = "com.example.MAKERS_ONLY")
        Makers.open(context, step)
        assertEquals(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, started()?.action)
    }

    @Test
    fun without_any_the_apps_own_settings_page_opens() {
        for (m in Maker.entries) for (step in steps(m, 34).filter { it.kind != MakerStep.Kind.RECENTS }) {
            Makers.open(context, step)
            val i = started()
            assertEquals("$m ${step.kind}", Settings.ACTION_APPLICATION_DETAILS_SETTINGS, i?.action)
            assertEquals("package:${context.packageName}", i?.dataString)
        }
        assertNull(started())
    }

    @Test
    fun android_is_told_of_every_app_asked_about() {
        // Android 11 and later hide other apps from one that doesn't name them in its manifest.
        val manifest = listOf("src/main/AndroidManifest.xml", "app/src/main/AndroidManifest.xml").map(::File).first { it.exists() }.readText()
        for (p in Makers.packages) assertTrue("$p in <queries>", manifest.contains("<package android:name=\"$p\" />"))
    }

    private fun started(): Intent? = shadowOf(context as Application).nextStartedActivity

    private fun install(s: MakerScreen, exported: Boolean = true, permission: String? = null) {
        val pm = shadowOf(context.packageManager)
        val name = ComponentName(s.pkg, s.cls!!)
        pm.addActivityIfNotPresent(name)
        pm.addIntentFilterForActivity(name, IntentFilter(Intent.ACTION_MAIN))
        pm.addOrUpdateActivity(
            ActivityInfo().apply {
                packageName = s.pkg
                this.name = s.cls
                this.exported = exported
                this.permission = permission
            },
        )
    }
}
