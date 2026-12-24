package ke.co.kavangi.dannex.ui.phone

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.core.Maker
import ke.co.kavangi.dannex.core.MakerStep
import ke.co.kavangi.dannex.core.Makers
import ke.co.kavangi.dannex.core.SystemPages
import ke.co.kavangi.dannex.ui.oneui.Sheet
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.theme.Ddm

/**
 * How to let DDM go on downloading on this phone with its screen off: what its maker's battery
 * saver and Android want allowed, step by step, each opening the screen it is on.
 */
@Composable
fun KeepRunningSheet(onDismiss: () -> Unit) {
    val context = LocalContext.current
    // The steps stay while the sheet is open (Android's question, once allowed, gets its tick).
    val steps = remember { Makers.stepsHere(context) }
    var allowed by remember { mutableStateOf(!SystemPages.batteryRestricted(context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { allowed = !SystemPages.batteryRestricted(context) }
    Sheet(onDismiss) { KeepRunningSteps(Makers.thisPhone(), steps, allowed) { Makers.open(context, it) } }
}

/** The sheet's content: [steps] for a phone of [maker]; [allowed]: Android's own question is answered. */
@Composable
internal fun ColumnScope.KeepRunningSteps(maker: Maker, steps: List<MakerStep>, allowed: Boolean, onOpen: (MakerStep) -> Unit) {
    val c = Ddm.colors
    val app = stringResource(R.string.app_name)
    Text(
        stringResource(R.string.keep_title),
        style = MaterialTheme.typography.titleLarge,
        color = c.text,
        modifier = Modifier.padding(horizontal = 24.dp).semantics { heading() },
    )
    Spacer(Modifier.height(6.dp))
    Text(
        stringResource(if (maker == Maker.OTHER) R.string.keep_intro else R.string.keep_intro_maker),
        style = MaterialTheme.typography.bodyMedium,
        color = c.textSecondary,
        modifier = Modifier.padding(horizontal = 24.dp),
    )
    Spacer(Modifier.height(14.dp))
    steps.forEachIndexed { i, step ->
        val done = step.kind == MakerStep.Kind.ANDROID && allowed
        Row(Modifier.fillMaxWidth().padding(horizontal = 24.dp, vertical = 10.dp)) {
            Box(Modifier.size(28.dp).clip(CircleShape).background(if (done) c.good else c.accentSoft), contentAlignment = Alignment.Center) {
                if (done) {
                    Icon(Icons.Rounded.Check, stringResource(R.string.keep_done), tint = androidx.compose.ui.graphics.Color.White, modifier = Modifier.size(18.dp))
                } else {
                    Text((i + 1).toString(), style = MaterialTheme.typography.labelLarge, color = c.accent)
                }
            }
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    stringResource(step.text, app),
                    style = MaterialTheme.typography.bodyLarge,
                    color = if (done) c.textSecondary else c.text,
                    modifier = Modifier.padding(top = 3.dp),
                )
                // The padlock in the recent apps has no screen to open.
                if (step.kind != MakerStep.Kind.RECENTS) SoftButton(stringResource(R.string.action_open), enabled = !done) { onOpen(step) }
            }
        }
    }
    Spacer(Modifier.height(8.dp))
    Text(
        stringResource(R.string.keep_note),
        style = MaterialTheme.typography.bodySmall,
        color = c.textSecondary,
        modifier = Modifier.padding(horizontal = 24.dp, vertical = 4.dp),
    )
}
