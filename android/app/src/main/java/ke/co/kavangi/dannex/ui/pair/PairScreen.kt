package ke.co.kavangi.dannex.ui.pair

import android.Manifest
import android.content.ClipboardManager
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ContentPaste
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.FlashlightOff
import androidx.compose.material.icons.rounded.FlashlightOn
import androidx.compose.material.icons.rounded.Keyboard
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.remote.Failure
import ke.co.kavangi.dannex.remote.PairingLink
import ke.co.kavangi.dannex.ui.computers.PairSteps
import ke.co.kavangi.dannex.ui.failureText
import ke.co.kavangi.dannex.ui.oneui.ActionIcon
import ke.co.kavangi.dannex.ui.oneui.BackButton
import ke.co.kavangi.dannex.ui.oneui.Card
import ke.co.kavangi.dannex.ui.oneui.CometScene
import ke.co.kavangi.dannex.ui.oneui.LargeTitleScreen
import ke.co.kavangi.dannex.ui.oneui.PillButton
import ke.co.kavangi.dannex.ui.oneui.Readable
import ke.co.kavangi.dannex.ui.oneui.Scene
import ke.co.kavangi.dannex.ui.oneui.SoftButton
import ke.co.kavangi.dannex.ui.oneui.StageTrack
import ke.co.kavangi.dannex.ui.rememberGraph
import ke.co.kavangi.dannex.ui.oneui.spark
import ke.co.kavangi.dannex.ui.theme.Ddm
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics

/** Pair with a computer's DDM: scan its QR code, or type its address and code. */
@Composable
fun PairScreen(link: String?, onBack: () -> Unit, onPaired: (String) -> Unit) {
    val g = rememberGraph()
    val context = LocalContext.current
    val vm: PairViewModel = viewModel { PairViewModel(g, context.applicationContext) }
    val step by vm.step.collectAsStateWithLifecycle()
    val phoneName by vm.phoneName.collectAsStateWithLifecycle()
    var camera by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    var typing by remember { mutableStateOf(false) }
    var torch by remember { mutableStateOf(false) }
    var address by remember { mutableStateOf("") }
    var code by remember { mutableStateOf("") }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        camera = granted
        if (!granted) typing = true
    }
    LaunchedEffect(Unit) {
        link?.let(PairingLink::parse)?.let(vm::start) ?: if (!camera) ask.launch(Manifest.permission.CAMERA) else Unit
    }
    LaunchedEffect(step) {
        // Long enough to see the moment (the comet lands, a spark), then the computer's screen.
        (step as? PairStep.Done)?.let { kotlinx.coroutines.delay(2_200); onPaired(it.computerId) }
    }

    LargeTitleScreen(
        title = stringResource(R.string.pair_title),
        subtitle = stringResource(R.string.pair_subtitle),
        navigation = { BackButton(onBack) },
        actions = {
            if (step == PairStep.Scanning && camera && !typing) {
                ActionIcon(
                    if (torch) Icons.Rounded.FlashlightOff else Icons.Rounded.FlashlightOn,
                    stringResource(if (torch) R.string.action_torch_off else R.string.action_torch_on),
                ) { torch = !torch }
            }
        },
    ) {
        item(key = "main") {
            Column(Readable.padding(horizontal = 12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                when (val s = step) {
                    PairStep.Scanning -> if (camera && !typing) {
                        Box(
                            Modifier
                                .widthIn(max = 420.dp)
                                .fillMaxWidth()
                                .aspectRatio(1f)
                                .clip(RoundedCornerShape(30.dp))
                                .background(Ddm.colors.card)
                                .border(2.dp, Ddm.colors.amber, RoundedCornerShape(30.dp))
                                .testTag("pair-camera"),
                        ) {
                            QrScanner(Modifier.fillMaxWidth().aspectRatio(1f), torch) { text ->
                                PairingLink.parse(text)?.let(vm::start)
                            }
                        }
                        Spacer(Modifier.height(14.dp))
                        Text(
                            stringResource(R.string.pair_point_camera),
                            style = MaterialTheme.typography.bodyMedium,
                            color = Ddm.colors.textSecondary,
                            textAlign = TextAlign.Center,
                        )
                    } else {
                        Card {
                            Column(Modifier.padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                                OutlinedTextField(
                                    value = address, onValueChange = { address = it },
                                    label = { Text(stringResource(R.string.pair_address)) },
                                    placeholder = { Text("192.168.1.20:8463") },
                                    singleLine = true,
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                                    modifier = Modifier.fillMaxWidth().testTag("pair-address"),
                                )
                                OutlinedTextField(
                                    value = code, onValueChange = { code = it.filter { c -> c.isDigit() || c == ' ' }.take(9) },
                                    label = { Text(stringResource(R.string.pair_code)) },
                                    placeholder = { Text("1234 5678") },
                                    singleLine = true,
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                                    modifier = Modifier.fillMaxWidth().testTag("pair-code"),
                                )
                                val typed = PairingLink.typed(address, code)
                                PillButton(stringResource(R.string.action_pair), Modifier.fillMaxWidth().testTag("pair-go"), enabled = typed != null) {
                                    typed?.let(vm::start)
                                }
                            }
                        }
                    }
                    is PairStep.Working -> PairingMoment(s.host, s.stage)
                    is PairStep.Confirm -> Card {
                        Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            PairTrack(PairStep.CHECKING, Modifier.padding(bottom = 6.dp))
                            Text(stringResource(R.string.pair_confirm_title), style = MaterialTheme.typography.titleMedium)
                            Text(stringResource(R.string.pair_confirm_text), style = MaterialTheme.typography.bodyMedium, color = Ddm.colors.textSecondary)
                            Text(
                                s.fingerprint,
                                style = MaterialTheme.typography.bodyMedium.copy(fontFamily = FontFamily.Monospace),
                                modifier = Modifier.clip(RoundedCornerShape(14.dp)).background(Ddm.colors.page).padding(14.dp).testTag("pair-fingerprint"),
                            )
                            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                                PillButton(stringResource(R.string.pair_same), Modifier.weight(1f).testTag("pair-confirm")) { vm.confirm() }
                                SoftButton(stringResource(R.string.pair_different), Modifier.weight(1f)) { vm.reset() }
                            }
                        }
                    }
                    is PairStep.Done -> PairedMoment(s.name)
                    is PairStep.Failed -> Card {
                        Column(Modifier.padding(22.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            PairTrack(s.stage, Modifier.padding(bottom = 6.dp), failed = true)
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Icon(Icons.Rounded.ErrorOutline, contentDescription = null, tint = Ddm.colors.bad)
                                Spacer(Modifier.size(12.dp))
                                Text(
                                    if (s.failure == Failure.UNREACHABLE && s.link != null) stringResource(R.string.pair_unreachable, s.link.host + ":" + s.link.port)
                                    else failureText(s.failure, s.left),
                                    style = MaterialTheme.typography.bodyLarge,
                                )
                            }
                            PillButton(stringResource(R.string.action_try_again), Modifier.fillMaxWidth()) {
                                if (s.failure == Failure.WRONG_CODE && s.link != null && typing) vm.reset() else vm.reset()
                            }
                        }
                    }
                }
            }
        }
        if (step == PairStep.Scanning) {
            item(key = "name") {
                Card {
                    Column(Modifier.padding(20.dp)) {
                        OutlinedTextField(
                            value = phoneName, onValueChange = { vm.phoneName.value = it.take(60) },
                            label = { Text(stringResource(R.string.pair_phone_name)) },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                }
            }
            item(key = "other-ways") {
                Row(
                    Readable.padding(horizontal = 20.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    SoftButton(
                        stringResource(if (typing || !camera) R.string.pair_use_camera else R.string.pair_type_instead),
                        Modifier.weight(1f),
                        icon = Icons.Rounded.Keyboard,
                    ) {
                        if (!camera) ask.launch(Manifest.permission.CAMERA) else typing = !typing
                    }
                    SoftButton(stringResource(R.string.action_paste_link), Modifier.weight(1f), icon = Icons.Rounded.ContentPaste) {
                        val clip = context.getSystemService(ClipboardManager::class.java)?.primaryClip
                        val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString().orEmpty()
                        PairingLink.parse(text)?.let(vm::start)
                    }
                }
            }
            item(key = "steps") { PairSteps() }
        }
    }
}

/**
 * Pairing under way: the comet going round the computer while it is reached, checked and paired
 * (then it lands, [PairedMoment]); the step it is at in words and on its line.
 */
@Composable
fun PairingMoment(host: String, stage: Int) {
    Column(
        Readable.padding(horizontal = 24.dp, vertical = 12.dp).testTag("pair-working"),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        CometScene(Scene.COMPUTER, size = 180.dp, waiting = true)
        Text(
            stringResource(if (stage == PairStep.REACHING) R.string.pair_reaching else R.string.pair_working, host),
            style = MaterialTheme.typography.titleMedium,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite },
        )
        Spacer(Modifier.height(4.dp))
        PairTrack(stage, Modifier.widthIn(max = 360.dp))
    }
}

/** Pairing's way as stops on a line: reaching the computer, checking it is the one, pairing. */
@Composable
internal fun PairTrack(at: Int, modifier: Modifier = Modifier, failed: Boolean = false) {
    StageTrack(
        listOf(stringResource(R.string.pair_stage_reaching), stringResource(R.string.pair_stage_checking), stringResource(R.string.pair_stage_pairing)),
        at,
        failed,
        modifier,
    )
}

/** Pairing done: the comet lands on the computer, one spark, its name large, what comes next. */
@Composable
fun PairedMoment(name: String) {
    val c = Ddm.colors
    Column(
        Readable.padding(horizontal = 24.dp, vertical = 12.dp).testTag("pair-done"),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.spark(true, c.good)) { CometScene(Scene.DONE, size = 180.dp) }
        Text(
            stringResource(R.string.pair_done, name),
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { liveRegion = androidx.compose.ui.semantics.LiveRegionMode.Polite },
        )
        Text(stringResource(R.string.pair_done_text), style = MaterialTheme.typography.bodyMedium, color = c.textSecondary, textAlign = TextAlign.Center)
    }
}
