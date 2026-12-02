package ke.co.kavangi.dannex.ui

import android.Manifest
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import kotlinx.coroutines.launch

/**
 * What the first download on the phone needs from Android, asked once, at that moment (when the
 * reason is plain): notifications on Android 13 and later (to say when it's done), and the
 * Download folder on Android 6 to 10 (else files go to DDM's own folder). Whatever the answer,
 * the download goes ahead; Settings and the Phone tab say how to change it later.
 *
 * Returns `before(then)`: runs [then] at once, or after Android's question.
 */
@Composable
fun rememberPhoneAsks(): (then: () -> Unit) -> Unit {
    val g = rememberGraph()
    val scope = rememberCoroutineScope()
    var after by remember { mutableStateOf<(() -> Unit)?>(null) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        scope.launch { g.settings.setAskedPhone() }
        after?.invoke()
        after = null
    }
    return remember(g) {
        { then ->
            val wanted = buildList {
                if (Build.VERSION.SDK_INT >= 33 && !g.notices.allowed()) add(Manifest.permission.POST_NOTIFICATIONS)
                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R && !g.storage.publicWritable()) add(Manifest.permission.WRITE_EXTERNAL_STORAGE)
            }
            if (wanted.isEmpty() || g.settings.flow.value.askedPhone) {
                then()
            } else {
                after = then
                runCatching { launcher.launch(wanted.toTypedArray()) }.onFailure {
                    after = null
                    then()
                }
            }
        }
    }
}
