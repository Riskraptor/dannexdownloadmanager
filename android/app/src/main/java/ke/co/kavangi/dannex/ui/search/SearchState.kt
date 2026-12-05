package ke.co.kavangi.dannex.ui.search

import ke.co.kavangi.dannex.remote.Failure

/** Asking the computer to turn its torrent search on (`POST /api/search/ask-on`). */
enum class AskOn { NOT_ASKED, ASKING, ASKED, ALREADY_ON, FAILED }

/**
 * What the Search tab shows under its box. Every outcome of a search is one of these, and each
 * says what it is and what to do: the screen draws them all (a `when` over this, no `else`), so
 * a search never ends in an empty screen.
 */
sealed interface Shown {
    /** No computer paired: pair one. */
    data object NoComputer : Shown

    /** Nothing typed yet (or one letter): what this searches. */
    data object Hint : Shown

    /** The first page is coming. */
    data object Loading : Shown

    data object Results : Shown

    /** Torrent search is off on the computer: ask it to turn it on, or the steps there. */
    data class Off(val asked: AskOn) : Shown

    /** The computer's DDM has no torrent search (older). */
    data object Old : Shown

    /**
     * The computer isn't there (asleep, another network, DDM closed or busy). [retrying]: DDM
     * asks it again by itself in a moment (busy, or out of reach a moment): it says so and waits.
     */
    data class Away(val failure: Failure, val retrying: Boolean = false) : Shown

    /** Anything else that failed: what, and Try again. */
    data class Failed(val failure: Failure) : Shown

    /** A magnet link or hash being asked of the DHT by the computer. */
    data object LookingUp : Shown

    data object LookupFailed : Shown

    /** The computer's index holds nothing yet: what its look for torrents does. */
    data class Empty(val state: String) : Shown

    /** Nothing matched: how big the index is, how fast it grows, what to try. */
    data class Nothing(val indexed: Long, val perHour: Int, val state: String, val lookingMore: Int?) : Shown
}

/** Failures that mean the computer isn't there now (rather than a search that went wrong). */
val AWAY = setOf(Failure.UNREACHABLE, Failure.REFUSED, Failure.BUSY, Failure.REMOTE_OFF, Failure.UNTRUSTED, Failure.CA_MISMATCH, Failure.NOT_PAIRED)

/** What [ui] shows ([hasComputers]: a computer is paired). */
fun shown(ui: SearchUi, hasComputers: Boolean): Shown {
    val f = ui.failure
    return when {
        !hasComputers -> Shown.NoComputer
        f == Failure.SEARCH_OFF -> Shown.Off(ui.askOn)
        f == Failure.NOT_SUPPORTED -> Shown.Old
        f != null && f in AWAY -> Shown.Away(f, ui.retrying)
        f != null -> Shown.Failed(f)
        ui.lookup == Lookup.LOOKING -> Shown.LookingUp
        ui.lookup == Lookup.NOT_FOUND -> Shown.LookupFailed
        ui.hits.isNotEmpty() -> Shown.Results
        ui.loading -> Shown.Loading
        ui.query.trim().length < 2 || !ui.searchedOnce -> Shown.Hint
        (ui.indexed ?: 0L) == 0L -> Shown.Empty(ui.state)
        else -> Shown.Nothing(ui.indexed ?: 0L, ui.perHour, ui.state, ui.lookingMore)
    }
}
