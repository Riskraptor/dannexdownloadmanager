package ke.co.kavangi.dannex.browser

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/**
 * What the person chose for each site, at hand for the pages' own threads. What is chosen in a
 * private tab holds until the last private tab closes, and is never written down.
 */
class Sites(private val dao: SiteDao, private val scope: CoroutineScope) {
    private val kept = MutableStateFlow<Map<String, SiteEntity>>(emptyMap())
    private val privately = MutableStateFlow<Map<String, SiteEntity>>(emptyMap())

    /** Every site with something chosen. */
    val all: StateFlow<Map<String, SiteEntity>> = kept

    /** One after another: the last choice is the one that stays. */
    @OptIn(ExperimentalCoroutinesApi::class)
    private val writing = Dispatchers.IO.limitedParallelism(1)

    init {
        scope.launch { dao.observe().collect { l -> kept.value = l.associateBy { it.site } } }
    }

    /** What holds for [site] (a site, or an origin for what it may use). */
    fun of(site: String?, isPrivate: Boolean): SiteEntity {
        if (site == null) return SiteEntity("")
        if (!isPrivate) return kept.value[site] ?: SiteEntity(site)
        // How a site is shown holds in private tabs too; what it may use is asked again there.
        return privately.value[site] ?: kept.value[site]?.copy(location = null, camera = null, microphone = null, protectedVideo = null) ?: SiteEntity(site)
    }

    fun change(site: String?, isPrivate: Boolean, change: (SiteEntity) -> SiteEntity) {
        if (site.isNullOrEmpty()) return
        val now = change(of(site, isPrivate)).copy(site = site)
        if (isPrivate) {
            privately.update { it + (site to now) }
            return
        }
        kept.update { if (now.plain) it - site else it + (site to now) }
        scope.launch(writing) { if (now.plain) dao.delete(site) else dao.put(now) }
    }

    fun forgetPrivate() {
        privately.value = emptyMap()
    }

    fun clear() {
        kept.value = emptyMap()
        scope.launch(writing) { dao.clear() }
    }
}
