package ke.co.kavangi.dannex.core

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.annotation.StringRes
import ke.co.kavangi.dannex.R

/**
 * Who made the phone, as far as its battery saver goes: several makers stop apps in the
 * background beyond what Android does, each with a settings screen of its own to allow one.
 * Brands of one house share their screens (Tecno, Infinix and itel; Xiaomi, Redmi and POCO;
 * Oppo, realme and, since Android 12, OnePlus; vivo and iQOO).
 */
enum class Maker {
    TRANSSION, XIAOMI, OPPO, ONEPLUS, VIVO, HUAWEI, HONOR, SAMSUNG, OTHER;

    companion object {
        /** The maker of a phone that calls itself [manufacturer] and [brand] (Build's words), on Android [sdk]. */
        fun of(manufacturer: String, brand: String, sdk: Int): Maker {
            val names = listOf(manufacturer, brand).map { it.trim().lowercase() }
            fun any(vararg known: String) = names.any { n -> known.any { n == it || n.startsWith("$it ") } }
            return when {
                any("tecno", "infinix", "itel", "transsion") -> TRANSSION
                any("xiaomi", "redmi", "poco", "blackshark") -> XIAOMI
                any("oneplus") -> if (sdk >= Build.VERSION_CODES.S) OPPO else ONEPLUS
                any("oppo", "realme") -> OPPO
                any("vivo", "iqoo") -> VIVO
                // Honor phones made before 2021 say Huawei and Honor, and have Huawei's screens.
                any("honor") -> HONOR
                any("huawei") -> HUAWEI
                any("samsung") -> SAMSUNG
                else -> OTHER
            }
        }
    }
}

/** A settings screen by name: another app's activity, or what an app of [pkg] answers to [action] with. */
data class MakerScreen(
    val pkg: String,
    val cls: String? = null,
    val action: String? = null,
    val extras: Map<String, Any> = emptyMap(),
)

/** One thing to allow: what to do ([text]), and the screens it may be on, the likeliest first (none: Dannex's page in the phone's settings). */
data class MakerStep(val kind: Kind, @get:StringRes val text: Int, val screens: List<MakerScreen> = emptyList()) {
    enum class Kind {
        /** Android's own question: no battery saving for Dannex. */
        ANDROID,

        /** Started again by itself, and left running, in the background. */
        AUTOSTART,

        /** The maker's own battery saver. */
        BATTERY,

        /** The padlock in the recent apps: nothing to open, the person does it there. */
        RECENTS,
    }
}

/**
 * The steps that let Dannex download with the screen off on each maker's phones, and the screens
 * they are on. The makers document none of these screens but Samsung; the names are those
 * publicly known among app developers, and differ between versions, so each is opened only when
 * the phone has it, and Dannex's own page in the phone's settings stands in for it otherwise.
 */
object Makers {
    /** The steps for a phone of [maker] on Android [sdk]; [restricted]: Android itself still saves battery on Dannex. */
    fun steps(maker: Maker, sdk: Int, restricted: Boolean, pkg: String, label: String): List<MakerStep> = buildList {
        if (restricted) add(MakerStep(MakerStep.Kind.ANDROID, R.string.keep_step_android))
        when (maker) {
            Maker.TRANSSION -> {
                add(autostart(R.string.keep_step_autostart_transsion, TRANSSION))
                add(battery(R.string.keep_step_battery_unrestricted))
            }
            Maker.XIAOMI -> {
                add(autostart(R.string.keep_step_autostart_xiaomi, XIAOMI))
                add(battery(R.string.keep_step_battery_xiaomi, xiaomiBattery(pkg, label)))
            }
            // From Android 12 on (ColorOS 12) both switches are on the app's own settings page.
            Maker.OPPO -> {
                if (sdk < Build.VERSION_CODES.S) add(autostart(R.string.keep_step_autostart_oppo, OPPO))
                add(battery(if (sdk < Build.VERSION_CODES.S) R.string.keep_step_battery_unrestricted else R.string.keep_step_battery_oppo))
            }
            Maker.ONEPLUS -> {
                add(autostart(R.string.keep_step_autostart_oppo, ONEPLUS))
                add(battery(R.string.keep_step_battery_unrestricted))
            }
            Maker.VIVO -> {
                add(autostart(R.string.keep_step_autostart_vivo, VIVO))
                add(battery(R.string.keep_step_battery_vivo))
            }
            // "App launch" from Android 8 (EMUI 8) on; "Protected apps" before.
            Maker.HUAWEI, Maker.HONOR -> {
                val screens = if (maker == Maker.HONOR) HONOR + HUAWEI else HUAWEI
                if (sdk >= Build.VERSION_CODES.O) {
                    add(autostart(R.string.keep_step_autostart_huawei, screens.filter { it.cls?.endsWith(PROTECTED) == false }))
                } else {
                    add(autostart(R.string.keep_step_protected_huawei, screens.sortedByDescending { it.cls?.endsWith(PROTECTED) == true }))
                }
            }
            Maker.SAMSUNG -> add(battery(R.string.keep_step_battery_samsung, SAMSUNG))
            Maker.OTHER -> add(battery(R.string.keep_step_battery_unrestricted))
        }
        if (maker != Maker.OTHER) add(MakerStep(MakerStep.Kind.RECENTS, R.string.keep_step_recents))
    }

    private fun autostart(text: Int, screens: List<MakerScreen>) = MakerStep(MakerStep.Kind.AUTOSTART, text, screens)
    private fun battery(text: Int, screens: List<MakerScreen> = emptyList()) = MakerStep(MakerStep.Kind.BATTERY, text, screens)

    private const val PROTECTED = ".ProtectActivity"

    private val TRANSSION = listOf(
        MakerScreen("com.transsion.phonemaster", "com.cyin.himgr.autostart.AutoStartActivity"),
        MakerScreen("com.transsion.phonemanager", "com.itel.autobootmanager.activity.AutoBootMgrActivity"),
    )
    private val XIAOMI = listOf(
        MakerScreen("com.miui.securitycenter", "com.miui.permcenter.autostart.AutoStartManagementActivity"),
        MakerScreen("com.miui.securitycenter", action = "miui.intent.action.OP_AUTO_START"),
    )

    /** MIUI's own page for one app's battery saver. */
    private fun xiaomiBattery(pkg: String, label: String) = listOf(
        MakerScreen(
            "com.miui.powerkeeper", "com.miui.powerkeeper.ui.HiddenAppsConfigActivity",
            extras = mapOf("package_name" to pkg, "package_label" to label),
        ),
    )
    private val OPPO = listOf(
        MakerScreen("com.coloros.safecenter", "com.coloros.safecenter.permission.startup.StartupAppListActivity"),
        MakerScreen("com.coloros.safecenter", "com.coloros.safecenter.startupapp.StartupAppListActivity"),
        MakerScreen("com.oppo.safe", "com.oppo.safe.permission.startup.StartupAppListActivity"),
    )
    private val ONEPLUS = listOf(
        MakerScreen("com.oneplus.security", "com.oneplus.security.chainlaunch.view.ChainLaunchAppListActivity"),
    )
    private val VIVO = listOf(
        MakerScreen("com.vivo.permissionmanager", "com.vivo.permissionmanager.activity.BgStartUpManagerActivity"),
        MakerScreen("com.iqoo.secure", "com.iqoo.secure.ui.phoneoptimize.AddWhiteListActivity"),
        MakerScreen("com.iqoo.secure", "com.iqoo.secure.ui.phoneoptimize.BgStartUpManager"),
    )
    private val HUAWEI = systemManager("com.huawei.systemmanager")
    private val HONOR = systemManager("com.hihonor.systemmanager").dropLast(1)

    private fun systemManager(pkg: String) = listOf(
        MakerScreen(pkg, "$pkg.startupmgr.ui.StartupNormalAppListActivity"),
        MakerScreen(pkg, "$pkg.appcontrol.activity.StartupAppControlActivity"),
        MakerScreen(pkg, "$pkg.optimize.process.ProtectActivity"),
    )

    /** Samsung's own documented way to its list "Never sleeping apps", then its battery page. */
    private val SAMSUNG = listOf(
        MakerScreen("com.samsung.android.lool", action = "com.samsung.android.sm.ACTION_OPEN_CHECKABLE_LISTACTIVITY", extras = mapOf("activity_type" to 2)),
        MakerScreen("com.samsung.android.lool", "com.samsung.android.sm.battery.ui.BatteryActivity"),
        MakerScreen("com.samsung.android.lool", "com.samsung.android.sm.ui.battery.BatteryActivity"),
    )

    /** Every app whose screens are named here: the manifest's <queries> lists them, or Android 11 and later hide them. */
    internal val packages: Set<String> = (TRANSSION + XIAOMI + xiaomiBattery("", "") + OPPO + ONEPLUS + VIVO + HUAWEI + HONOR + SAMSUNG)
        .map { it.pkg }.toSet()

    // ---- on this phone -----------------------------------------------------------------------

    fun thisPhone(): Maker = Maker.of(Build.MANUFACTURER.orEmpty(), Build.BRAND.orEmpty(), Build.VERSION.SDK_INT)

    /** The steps for this phone, the ones already done left out. */
    fun stepsHere(context: Context): List<MakerStep> = steps(
        thisPhone(), Build.VERSION.SDK_INT, SystemPages.batteryRestricted(context), context.packageName, context.getString(R.string.app_name),
    )

    fun intent(s: MakerScreen): Intent = Intent().apply {
        if (s.cls != null) setClassName(s.pkg, s.cls) else setPackage(s.pkg)
        s.action?.let { setAction(it) }
        for ((k, v) in s.extras) when (v) {
            is Int -> putExtra(k, v)
            else -> putExtra(k, v.toString())
        }
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }

    /** Whether the phone has [s] and lets another app open it. */
    fun has(context: Context, s: MakerScreen): Boolean = runCatching {
        val a = context.packageManager.resolveActivity(intent(s), PackageManager.MATCH_DEFAULT_ONLY.takeIf { s.cls == null } ?: 0)?.activityInfo
        a != null && a.exported && (a.permission == null || context.checkSelfPermission(a.permission) == PackageManager.PERMISSION_GRANTED)
    }.getOrDefault(false)

    /** Open where [step] is done: the first of its screens that opens, else Dannex's page in the phone's settings. */
    fun open(context: Context, step: MakerStep) {
        if (step.kind == MakerStep.Kind.ANDROID) return SystemPages.allowBackground(context)
        for (s in step.screens) {
            if (has(context, s) && runCatching { context.startActivity(intent(s)) }.isSuccess) return
        }
        SystemPages.appDetails(context)
    }
}
