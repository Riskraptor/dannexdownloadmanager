package ke.co.kavangi.dannex.core

import android.content.Context
import ke.co.kavangi.dannex.R
import java.text.NumberFormat
import java.util.Locale

/**
 * Sizes, speeds and times as DDM writes them (1024-based, "MB", as the desktop), in the
 * phone's language: its decimal separator and its words, Latin digits as the desktop shows them.
 */
class Formats(private val context: Context) {

    private val locale: Locale get() = androidx.core.os.ConfigurationCompat.getLocales(context.resources.configuration)[0] ?: Locale.getDefault()

    private fun number(v: Double, digits: Int): String {
        val l = Locale.Builder().setLocale(locale).setUnicodeLocaleKeyword("nu", "latn").build()
        return NumberFormat.getNumberInstance(l).apply {
            minimumFractionDigits = digits
            maximumFractionDigits = digits
        }.format(v)
    }

    fun size(bytes: Long): String {
        val (value, unit) = Units.split(bytes)
        val digits = Units.digits(value, unit)
        val n = number(value, digits)
        return context.getString(
            when (unit) {
                0 -> R.string.unit_bytes
                1 -> R.string.unit_kb
                2 -> R.string.unit_mb
                3 -> R.string.unit_gb
                else -> R.string.unit_tb
            },
            n,
        )
    }

    /** A count with the phone's grouping (12,345), Latin digits. */
    fun count(n: Long): String = NumberFormat.getIntegerInstance(
        Locale.Builder().setLocale(locale).setUnicodeLocaleKeyword("nu", "latn").build(),
    ).format(n)

    fun speed(bytesPerSecond: Long): String = context.getString(R.string.unit_per_second, size(bytesPerSecond.coerceAtLeast(0)))

    /** "3 min 20 s", "1 h 05 min", "12 s". */
    fun duration(seconds: Long): String {
        val s = seconds.coerceAtLeast(0)
        return when {
            s >= 3600 -> context.getString(R.string.time_hours, s / 3600, (s % 3600) / 60)
            s >= 60 -> context.getString(R.string.time_minutes, s / 60, s % 60)
            else -> context.getString(R.string.time_seconds, s)
        }
    }

    /** "3 min 20 s left", or null when it can't be told. */
    fun timeLeft(size: Long, done: Long, speed: Long): String? {
        val s = Units.secondsLeft(size, done, speed) ?: return null
        return context.getString(R.string.time_left, duration(s))
    }

    fun percent(done: Long, size: Long): String =
        context.getString(R.string.unit_percent, number(if (size > 0) done * 100.0 / size else 0.0, 0))

    /** A player's clock: 1:02:03 or 2:03. */
    fun clock(ms: Long): String = Units.clock(ms)

    /** A time of day, [minute] after midnight, as the phone writes times (24-hour or AM/PM). */
    fun timeOfDay(minute: Int): String {
        val l = Locale.Builder().setLocale(locale).setUnicodeLocaleKeyword("nu", "latn").build()
        val pattern = if (android.text.format.DateFormat.is24HourFormat(context)) "HH:mm" else
            android.text.format.DateFormat.getBestDateTimePattern(l, "hmma")
        val c = java.util.Calendar.getInstance().apply {
            set(java.util.Calendar.HOUR_OF_DAY, minute / 60)
            set(java.util.Calendar.MINUTE, minute % 60)
        }
        return java.text.SimpleDateFormat(pattern, l).format(c.time)
    }
}

/** The arithmetic of [Formats], without Android: tested on its own. */
object Units {
    /** [bytes] as a value and its unit (0 B, 1 KB, 2 MB, 3 GB, 4 TB), 1024-based. */
    fun split(bytes: Long): Pair<Double, Int> {
        var v = bytes.coerceAtLeast(0).toDouble()
        var unit = 0
        while (v >= 1024 && unit < 4) {
            v /= 1024
            unit++
        }
        return v to unit
    }

    /** Decimals shown: none for bytes and for 100 and more, one otherwise (two for GB under 10). */
    fun digits(value: Double, unit: Int): Int = when {
        unit == 0 -> 0
        value >= 100 -> 0
        unit >= 3 && value < 10 -> 2
        else -> 1
    }

    fun secondsLeft(size: Long, done: Long, speed: Long): Long? {
        if (size <= 0 || speed <= 0) return null
        return ((size - done).coerceAtLeast(0) + speed - 1) / speed
    }

    fun clock(ms: Long): String {
        val t = (ms.coerceAtLeast(0) + 500) / 1000
        val h = t / 3600
        val m = (t / 60) % 60
        val s = t % 60
        return if (h > 0) "%d:%02d:%02d".format(Locale.ROOT, h, m, s) else "%d:%02d".format(Locale.ROOT, m, s)
    }
}
