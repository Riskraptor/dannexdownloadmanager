package ke.co.kavangi.dannex.ui.video

import ke.co.kavangi.dannex.core.Units

/**
 * A time typed with digits alone, as a kitchen timer takes it: `130` is 1:30, `10203` 1:02:03
 * (number keyboards have no colon).
 */
object PartTimes {
    /** What the field shows for what was [typed] (its digits; the last six). */
    fun shown(typed: String): String {
        val d = digits(typed)
        if (d.isEmpty()) return ""
        val s = d.takeLast(2).padStart(2, '0')
        val m = d.dropLast(2).takeLast(2)
        val h = d.dropLast(4)
        return if (h.isNotEmpty()) "$h:${m.padStart(2, '0')}:$s" else "${m.ifEmpty { "0" }}:$s"
    }

    /** In ms; null when nothing is typed. */
    fun ms(typed: String): Long? {
        val d = digits(typed)
        if (d.isEmpty()) return null
        val s = d.takeLast(2).toLong()
        val m = d.dropLast(2).takeLast(2).ifEmpty { "0" }.toLong()
        val h = d.dropLast(4).ifEmpty { "0" }.toLong()
        return (h * 3600 + m * 60 + s) * 1000
    }

    /** [ms] as it would have been typed. */
    fun of(ms: Long): String = Units.clock(ms)

    // Digits of any script (an Arabic keyboard's ٣ is a 3).
    private fun digits(s: String) = buildString { for (c in s) if (c.isDigit()) append(Character.digit(c, 10)) }.trimStart('0').takeLast(6)
}
