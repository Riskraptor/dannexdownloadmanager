package ke.co.kavangi.dannex.downloads

import android.net.Uri
import android.provider.DocumentsContract

/**
 * What a memory card's format means for a download. Cards and USB sticks come as FAT32 or exFAT:
 * neither leaves holes in a file (one given its size at once is filled with zeros first, minutes
 * for a film), and FAT32 ends a file just under 4 GB.
 */
internal object Cards {
    /** A FAT file is smaller than this. */
    const val FAT_LIMIT = 1L shl 32

    /** Android's own app for the phone's storage and its cards. */
    private const val STORAGE = "com.android.externalstorage.documents"

    /** The card's name (`1234-5678`) the picked folder [tree] is on; null: the phone's own storage, or another app's folder. */
    fun volume(tree: Uri): String? {
        if (tree.authority != STORAGE) return null
        val v = runCatching { DocumentsContract.getTreeDocumentId(tree) }.getOrNull()?.substringBefore(':', "").orEmpty()
        return v.takeIf { it.isNotEmpty() && !it.equals("primary", ignoreCase = true) && !it.equals("home", ignoreCase = true) }
    }

    /** The format of the card [volume] (`vfat`, `exfat`…) by the phone's list of disks [mounts]; null: not told. */
    fun format(mounts: String, volume: String): String? = mounts.lineSequence()
        .map { it.split(' ') }
        .firstOrNull { it.size > 2 && it[2] !in LAYERS && it[1].substringAfterLast('/').equals(volume, ignoreCase = true) }
        ?.get(2)

    /** Whether a card formatted [format] can't hold a file of [size] bytes. */
    fun tooBig(size: Long, format: String?): Boolean = size >= FAT_LIMIT && (format == "vfat" || format == "msdos")

    /** How apps are shown a card: not what it is formatted as. */
    private val LAYERS = setOf("fuse", "sdcardfs", "esdfs", "tmpfs")
}
