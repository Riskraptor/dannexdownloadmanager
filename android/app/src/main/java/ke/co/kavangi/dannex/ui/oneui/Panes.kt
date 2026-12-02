package ke.co.kavangi.dannex.ui.oneui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Close
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import ke.co.kavangi.dannex.R
import ke.co.kavangi.dannex.ui.theme.CardShape
import ke.co.kavangi.dannex.ui.theme.Ddm

/**
 * The detail pane beside a list on wide screens (One UI's list and detail on a tablet or an
 * unfolded phone): a raised card the height of the window, its close button at the top.
 */
@Composable
fun DetailsPane(onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier
            .width(400.dp)
            .fillMaxHeight()
            .safeDrawingPadding()
            .padding(top = 12.dp, end = 12.dp, bottom = 12.dp)
            .clip(CardShape)
            .background(Ddm.colors.raised),
    ) {
        Row(Modifier.fillMaxWidth().padding(8.dp), horizontalArrangement = Arrangement.End) {
            ActionIcon(Icons.Rounded.Close, stringResource(R.string.action_close), onClick = onClose)
        }
        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 24.dp), content = content)
    }
}
