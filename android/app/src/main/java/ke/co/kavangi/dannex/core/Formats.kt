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

    /** The phone's language, its numbers in Latin digits. */
    private val latin: Locale get() = Locale.Builder().setLocale(locale).setUnicodeLocaleKeyword("nu", "latn").build()

    private fun number(v: Double, digits: Int): String {
        return NumberFormat.getNumberInstance(latin).apply {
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
    fun count(n: Long): String = NumberFormat.getIntegerInstance(latin).format(n)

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
        val l = latin
        val pattern = if (android.text.format.DateFormat.is24HourFormat(context)) "HH:mm" else
            android.text.format.DateFormat.getBestDateTimePattern(l, "hmma")
        val c = java.util.Calendar.getInstance().apply {
            set(java.util.Calendar.HOUR_OF_DAY, minute / 60)
            set(java.util.Calendar.MINUTE, minute % 60)
        }
        return java.text.SimpleDateFormat(pattern, l).format(c.time)
    }

    /** The time of day [at] (a moment) falls on, on this phone's clock. */
    fun hour(at: Long): String = java.util.Calendar.getInstance().run {
        timeInMillis = at
        timeOfDay(get(java.util.Calendar.HOUR_OF_DAY) * 60 + get(java.util.Calendar.MINUTE))
    }

    /** The day of the week [at] falls on, in full. */
    fun weekday(at: Long): String = java.text.SimpleDateFormat("EEEE", latin).format(java.util.Date(at))

    /** A moment to come: its hour when it is less than a day away, else its day too ("Mon, 01:00"). */
    fun soon(at: Long, now: Long = System.currentTimeMillis()): String =
        if (at - now < 24 * 3_600_000L) hour(at)
        else context.getString(R.string.moment_day_time, java.text.SimpleDateFormat("EEE", latin).format(java.util.Date(at)), hour(at))

    /** A moment as a list writes it: its time when it was today, its day and time before. */
    fun moment(at: Long, now: Long = System.currentTimeMillis()): String {
        val then = java.util.Calendar.getInstance().apply { timeInMillis = at }
        val today = java.util.Calendar.getInstance().apply { timeInMillis = now }
        val sameYear = then.get(java.util.Calendar.YEAR) == today.get(java.util.Calendar.YEAR)
        if (sameYear && then.get(java.util.Calendar.DAY_OF_YEAR) == today.get(java.util.Calendar.DAY_OF_YEAR)) return hour(at)
        val pattern = android.text.format.DateFormat.getBestDateTimePattern(latin, if (sameYear) "dMMM" else "dMMMy")
        return context.getString(R.string.moment_day_time, java.text.SimpleDateFormat(pattern, latin).format(then.time), hour(at))
    }

    /** A moment in full, as a download's page writes it: its date with the year, and its time. */
    fun date(at: Long): String {
        val pattern = android.text.format.DateFormat.getBestDateTimePattern(latin, "dMMMy")
        return context.getString(R.string.moment_day_time, java.text.SimpleDateFormat(pattern, latin).format(java.util.Date(at)), hour(at))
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
