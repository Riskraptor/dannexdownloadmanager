package ke.co.kavangi.dannex.ui.phone

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.Android
import androidx.compose.material.icons.rounded.Archive
import androidx.compose.material.icons.rounded.AudioFile
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Hub
import androidx.compose.material.icons.rounded.Image
import androidx.compose.material.icons.rounded.Movie
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.data.DownloadEntity
import ke.co.kavangi.dannex.naming.MediaKinds
import ke.co.kavangi.dannex.ui.theme.Condensed
import ke.co.kavangi.dannex.ui.theme.Ddm

/** A file's kind: its icon and its colour (video, sound, app, archive…). */
fun kindLook(name: String, torrent: Boolean = false): Pair<ImageVector, Color> = when {
    torrent -> Icons.Rounded.Hub to Color(0xFF8B6CFF)
    else -> when (MediaKinds.kind(name)) {
        MediaKinds.Kind.VIDEO -> Icons.Rounded.Movie to Color(0xFFFF5A5F)
        MediaKinds.Kind.AUDIO -> Icons.Rounded.AudioFile to Color(0xFFFF9A3D)
        MediaKinds.Kind.IMAGE -> Icons.Rounded.Image to Color(0xFF2FBF7A)
        MediaKinds.Kind.ARCHIVE -> Icons.Rounded.Archive to Color(0xFFC9A04E)
        MediaKinds.Kind.DOCUMENT -> Icons.Rounded.Description to Color(0xFF4A8CFF)
        MediaKinds.Kind.APP -> Icons.Rounded.Android to Color(0xFF3DBA6F)
        MediaKinds.Kind.TORRENT -> Icons.Rounded.Hub to Color(0xFF8B6CFF)
        MediaKinds.Kind.OTHER -> Icons.AutoMirrored.Rounded.InsertDriveFile to Color(0xFF8A93B8)
    }
}

/**
 * The letters that say a file's type better than an icon does: a document's, an archive's and
 * any other file's extension ("PDF", "ZIP", "ISO"), when it is short enough to be read. Null for
 * kinds whose icon says it (video, sound, picture, app, torrent).
 */
fun typeLetters(name: String): String? = when (MediaKinds.kind(name)) {
    MediaKinds.Kind.DOCUMENT, MediaKinds.Kind.ARCHIVE, MediaKinds.Kind.OTHER ->
        MediaKinds.ext(name).takeIf { e -> e.length in 2..4 && e.all { it in 'a'..'z' || it in '0'..'9' } && e.any { it in 'a'..'z' } }?.uppercase()
    else -> null
}

/** A file's kind as a tile lit from above in its colour (a check on DDM's blue when ticked): its icon, or its type's letters. */
@Composable
fun KindIcon(name: String, torrent: Boolean = false, selected: Boolean = false, size: Dp = 48.dp, onSky: Boolean = false) {
    val c = Ddm.colors
    val (icon, tint) = kindLook(name, torrent)
    val shape = RoundedCornerShape(size * 0.3f)
    if (selected) {
        Box(Modifier.size(size).clip(shape).background(c.accent), contentAlignment = Alignment.Center) {
            Icon(Icons.Rounded.Check, contentDescription = null, tint = c.onAccent, modifier = Modifier.size(size * 0.54f))
        }
        return
    }
    // On the night band ([onSky]) it is drawn as on a dark page, whatever the look.
    val dark = c.dark || onSky
    val top = tint.copy(alpha = if (dark) 0.34f else 0.20f)
    val bottom = tint.copy(alpha = if (dark) 0.14f else 0.08f)
    val ink = if (dark) lerp(tint, Color.White, 0.18f) else lerp(tint, Color.Black, 0.12f)
    Box(
        Modifier.size(size).clip(shape).background(Brush.verticalGradient(listOf(top, bottom))),
        contentAlignment = Alignment.Center,
    ) {
        val letters = if (torrent) null else typeLetters(name)
        if (letters == null) {
            Icon(icon, contentDescription = null, tint = ink, modifier = Modifier.size(size * 0.52f))
        } else {
            // Part of the drawing, not text to read: the same size whatever the phone's text size, and not said.
            val letter = with(LocalDensity.current) { (size * if (letters.length > 3) 0.32f else 0.38f).toSp() }
            Text(
                letters, style = TextStyle(fontFamily = Condensed, fontSize = letter, color = if (dark) ink else lerp(tint, Color.Black, 0.28f)),
                maxLines = 1, softWrap = false, modifier = Modifier.clearAndSetSemantics {},
            )
        }
    }
}

/** A download's tile: the finished video's, picture's or song's own picture, else its kind. */
@Composable
fun FileTile(d: DownloadEntity, selected: Boolean = false, size: Dp = 48.dp, onSky: Boolean = false) {
    val context = LocalContext.current
    val pictures = LocalPictures.current
    val px = with(LocalDensity.current) { size.roundToPx() }
    val picture by produceState<ImageBitmap?>(pictures.known(d, px), d.id, d.state, d.fileName, px) { value = pictures.known(d, px) ?: pictures.of(context, d, px) }
    val own = picture
    if (selected || own == null) {
        KindIcon(d.fileName, selected = selected, size = size, onSky = onSky)
    } else {
        Image(own, contentDescription = null, contentScale = ContentScale.Crop, modifier = Modifier.size(size).clip(RoundedCornerShape(size * 0.3f)))
    }
}
