package ke.co.kavangi.dannex.ui.pair

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.SwapHoriz
import androidx.compose.material.icons.rounded.Visibility
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.oneui.CometScene
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.theme.Ddm
import ke.co.kavangi.dannex.ui.theme.skyBrush

/**
 * The first start: a night sky (in both themes), the comet crossing to a computer, what DDM does
 * on the phone and with the computer, and the setup's one step: pair with your computer (scan its
 * QR code), or skip for now (the Phone tab keeps a card to come back to it, and the Computers tab
 * always can). Back is Skip.
 */
@Composable
fun WelcomeScreen(onPair: () -> Unit, onSkip: () -> Unit) {
    val c = Ddm.colors
    BackHandler(onBack = onSkip)
    Box(
        Modifier.fillMaxSize().background(c.skyBrush()).testTag("welcome"),
        contentAlignment = Alignment.TopCenter,
    ) {
        // Stars across the whole sky.
        Canvas(Modifier.fillMaxSize()) {
            val stars = listOf(
                0.08f to 0.06f, 0.30f to 0.11f, 0.62f to 0.05f, 0.88f to 0.12f, 0.16f to 0.28f, 0.92f to 0.33f,
                0.05f to 0.52f, 0.95f to 0.58f, 0.12f to 0.78f, 0.86f to 0.84f, 0.48f to 0.93f, 0.70f to 0.22f,
            )
            stars.forEachIndexed { i, (x, y) ->
                drawCircle(c.onSky.copy(alpha = if (i % 3 == 0) 0.55f else 0.28f), (if (i % 4 == 0) 2f else 1.3f).dp.toPx(), Offset(size.width * x, size.height * y))
            }
        }
        Column(
            Modifier
                .widthIn(max = 560.dp)
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.safeDrawing)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 28.dp, vertical = 20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Spacer(Modifier.height(24.dp))
            CometScene(Scene.SEND, size = 196.dp)
            Spacer(Modifier.height(20.dp))
            Text(
                stringResource(R.string.welcome_title),
                style = MaterialTheme.typography.headlineMedium,
                color = c.onSky,
                textAlign = TextAlign.Center,
                modifier = Modifier.semantics { heading() },
            )
            Spacer(Modifier.height(24.dp))
            Column(verticalArrangement = Arrangement.spacedBy(16.dp), modifier = Modifier.fillMaxWidth()) {
                Point(Icons.Rounded.Download, stringResource(R.string.welcome_point_phone))
                Point(Icons.Rounded.SwapHoriz, stringResource(R.string.welcome_point_send))
                Point(Icons.Rounded.Visibility, stringResource(R.string.welcome_point_watch))
            }
            Spacer(Modifier.height(36.dp))
            PillButton(
                stringResource(R.string.welcome_pair),
                Modifier.fillMaxWidth().testTag("welcome-pair"),
                icon = Icons.Rounded.QrCodeScanner,
                onClick = onPair,
            )
            Spacer(Modifier.height(6.dp))
            Text(
                stringResource(R.string.welcome_skip),
                style = MaterialTheme.typography.labelLarge,
                color = c.onSky,
                textAlign = TextAlign.Center,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(24.dp))
                    .clickable(role = Role.Button, onClick = onSkip)
                    .heightIn(min = 48.dp)
                    .padding(vertical = 14.dp)
                    .testTag("welcome-skip"),
            )
            Text(
                stringResource(R.string.welcome_skip_note),
                style = MaterialTheme.typography.bodySmall,
                color = c.onSkySecondary,
                textAlign = TextAlign.Center,
            )
        }
    }
}

@Composable
private fun Point(icon: ImageVector, text: String) {
    val c = Ddm.colors
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(c.onSky.copy(alpha = 0.12f)), contentAlignment = Alignment.Center) {
            Icon(icon, contentDescription = null, tint = c.amber, modifier = Modifier.size(22.dp))
        }
        Spacer(Modifier.width(14.dp))
        Text(text, style = MaterialTheme.typography.bodyLarge, color = c.onSky, modifier = Modifier.weight(1f))
    }
}
