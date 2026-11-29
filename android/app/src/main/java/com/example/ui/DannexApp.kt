package com.example.ui

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CloudDownload
import androidx.compose.material.icons.filled.Computer
import androidx.compose.material.icons.filled.PlayCircle
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.outlined.CloudDownload
import androidx.compose.material.icons.outlined.Computer
import androidx.compose.material.icons.outlined.PlayCircle
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.windowsizeclass.ExperimentalMaterial3WindowSizeClassApi
import androidx.compose.material3.windowsizeclass.WindowWidthSizeClass
import androidx.compose.material3.windowsizeclass.calculateWindowSizeClass
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavDestination.Companion.hasRoute
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import androidx.navigation.toRoute
import com.example.AppContainer
import com.example.R
import com.example.data.DdmSettings
import com.example.ui.navigation.AppRoute
import com.example.ui.screens.computers.ComputersScreen
import com.example.ui.screens.pair.PairComputerScreen
import com.example.ui.screens.phone.PhoneDownloadsScreen
import com.example.ui.screens.player.DannexPlayerScreen
import com.example.ui.screens.player.PlayerHubScreen
import com.example.ui.screens.settings.AboutScreen
import com.example.ui.screens.settings.LicensesScreen
import com.example.ui.screens.settings.SettingsScreen
import com.example.ui.screens.share.ShareSheetOverlay
import com.example.ui.theme.DannexTheme
import com.example.ui.viewmodels.ComputersViewModel
import com.example.ui.viewmodels.IncomingSharePayload
import com.example.ui.viewmodels.PairComputerViewModel
import com.example.ui.viewmodels.PhoneDownloadsViewModel
import com.example.ui.viewmodels.PlayerViewModel
import com.example.ui.viewmodels.SettingsViewModel
import com.example.ui.viewmodels.ShareSheetViewModel

private data class TopTab(
    val route: AppRoute,
    val labelRes: Int,
    val selectedIcon: ImageVector,
    val unselectedIcon: ImageVector,
    val testTag: String
)

private val topTabs = listOf(
    TopTab(
        route = AppRoute.PhoneDownloads,
        labelRes = R.string.nav_phone,
        selectedIcon = Icons.Filled.CloudDownload,
        unselectedIcon = Icons.Outlined.CloudDownload,
        testTag = "nav_tab_phone"
    ),
    TopTab(
        route = AppRoute.Computers,
        labelRes = R.string.nav_computers,
        selectedIcon = Icons.Filled.Computer,
        unselectedIcon = Icons.Outlined.Computer,
        testTag = "nav_tab_computers"
    ),
    TopTab(
        route = AppRoute.PlayerHub,
        labelRes = R.string.nav_player,
        selectedIcon = Icons.Filled.PlayCircle,
        unselectedIcon = Icons.Outlined.PlayCircle,
        testTag = "nav_tab_player"
    ),
    TopTab(
        route = AppRoute.Settings,
        labelRes = R.string.nav_settings,
        selectedIcon = Icons.Filled.Settings,
        unselectedIcon = Icons.Outlined.Settings,
        testTag = "nav_tab_settings"
    )
)

@OptIn(ExperimentalMaterial3WindowSizeClassApi::class)
@Composable
fun DannexApp(
    container: AppContainer,
    incomingShare: IncomingSharePayload?,
    onClearIncomingShare: () -> Unit,
    incomingPairLink: String?,
    onClearIncomingPairLink: () -> Unit
) {
    val context = LocalContext.current
    val settings by container.settingsRepository.settingsFlow
        .collectAsStateWithLifecycle(initialValue = DdmSettings())

    // Request POST_NOTIFICATIONS on Android 13+ when notifications are enabled
    val notifPermLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission()
    ) { }
    LaunchedEffect(settings.notificationsEnabled) {
        if (settings.notificationsEnabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val granted = ContextCompat.checkSelfPermission(
                context,
                Manifest.permission.POST_NOTIFICATIONS
            ) == PackageManager.PERMISSION_GRANTED
            if (!granted) {
                notifPermLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
        }
    }

    val widthClass = (context as? Activity)?.let { activity ->
        calculateWindowSizeClass(activity).widthSizeClass
    } ?: WindowWidthSizeClass.Compact
    val useRail = widthClass != WindowWidthSizeClass.Compact

    DannexTheme(themePreference = settings.theme) {
        val navController = rememberNavController()
        val navBackStackEntry by navController.currentBackStackEntryAsState()
        val currentDestination = navBackStackEntry?.destination

        LaunchedEffect(incomingPairLink) {
            if (!incomingPairLink.isNullOrBlank()) {
                navController.navigate(AppRoute.PairComputer(prefillLink = incomingPairLink))
                onClearIncomingPairLink()
            }
        }

        val showChrome = currentDestination?.let { dest ->
            topTabs.any { dest.hasRoute(it.route::class) }
        } ?: true

        val phoneVm: PhoneDownloadsViewModel = viewModel(
            factory = PhoneDownloadsViewModel.Factory(container)
        )
        val computersVm: ComputersViewModel = viewModel(
            factory = ComputersViewModel.Factory(container)
        )
        val playerVm: PlayerViewModel = viewModel(
            factory = PlayerViewModel.Factory(context, container)
        )
        val settingsVm: SettingsViewModel = viewModel(
            factory = SettingsViewModel.Factory(container)
        )

        fun navigateToTab(route: AppRoute) {
            navController.navigate(route) {
                popUpTo(navController.graph.findStartDestination().id) {
                    saveState = true
                }
                launchSingleTop = true
                restoreState = true
            }
        }

        Scaffold(
            bottomBar = {
                if (showChrome && !useRail) {
                    NavigationBar {
                        topTabs.forEach { tab ->
                            val selected = currentDestination?.hasRoute(tab.route::class) == true
                            val label = stringResource(tab.labelRes)
                            NavigationBarItem(
                                selected = selected,
                                onClick = { navigateToTab(tab.route) },
                                icon = {
                                    Icon(
                                        imageVector = if (selected) tab.selectedIcon else tab.unselectedIcon,
                                        contentDescription = label
                                    )
                                },
                                label = { Text(label) },
                                modifier = Modifier.testTag(tab.testTag)
                            )
                        }
                    }
                }
            }
        ) { innerPadding ->
            Row(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(innerPadding)
            ) {
                if (showChrome && useRail) {
                    NavigationRail {
                        topTabs.forEach { tab ->
                            val selected = currentDestination?.hasRoute(tab.route::class) == true
                            val label = stringResource(tab.labelRes)
                            NavigationRailItem(
                                selected = selected,
                                onClick = { navigateToTab(tab.route) },
                                icon = {
                                    Icon(
                                        imageVector = if (selected) tab.selectedIcon else tab.unselectedIcon,
                                        contentDescription = label
                                    )
                                },
                                label = { Text(label) },
                                modifier = Modifier.testTag(tab.testTag)
                            )
                        }
                    }
                }

                NavHost(
                    navController = navController,
                    startDestination = AppRoute.PhoneDownloads,
                    modifier = Modifier.weight(1f)
                ) {
                    composable<AppRoute.PhoneDownloads> {
                        PhoneDownloadsScreen(
                            viewModel = phoneVm,
                            onPlayMediaKey = { key ->
                                navController.navigate(AppRoute.Player(mediaKey = key))
                            }
                        )
                    }
                    composable<AppRoute.Computers> {
                        ComputersScreen(
                            viewModel = computersVm,
                            onPairComputer = {
                                navController.navigate(AppRoute.PairComputer())
                            },
                            onPlayRemoteMediaKey = { key ->
                                navController.navigate(AppRoute.Player(mediaKey = key))
                            }
                        )
                    }
                    composable<AppRoute.PlayerHub> {
                        PlayerHubScreen(
                            viewModel = playerVm,
                            onPlayMedia = { key ->
                                navController.navigate(AppRoute.Player(mediaKey = key))
                            }
                        )
                    }
                    composable<AppRoute.Settings> {
                        SettingsScreen(
                            viewModel = settingsVm,
                            onOpenPair = { navController.navigate(AppRoute.PairComputer()) },
                            onOpenAbout = { navController.navigate(AppRoute.About) },
                            onOpenLicenses = { navController.navigate(AppRoute.Licenses) }
                        )
                    }
                    composable<AppRoute.PairComputer> { backStackEntry ->
                        val args = backStackEntry.toRoute<AppRoute.PairComputer>()
                        val pairVm: PairComputerViewModel = viewModel(
                            factory = PairComputerViewModel.Factory(container)
                        )
                        PairComputerScreen(
                            viewModel = pairVm,
                            prefillLink = args.prefillLink,
                            onBack = { navController.popBackStack() },
                            onPaired = {
                                navController.popBackStack()
                                navigateToTab(AppRoute.Computers)
                            }
                        )
                    }
                    composable<AppRoute.Player> { backStackEntry ->
                        val args = backStackEntry.toRoute<AppRoute.Player>()
                        DannexPlayerScreen(
                            mediaKey = args.mediaKey,
                            viewModel = playerVm,
                            onPlayNext = { nextKey ->
                                navController.navigate(AppRoute.Player(mediaKey = nextKey)) {
                                    popUpTo(AppRoute.Player(mediaKey = args.mediaKey)) { inclusive = true }
                                }
                            },
                            onBack = { navController.popBackStack() }
                        )
                    }
                    composable<AppRoute.About> {
                        AboutScreen(onBack = { navController.popBackStack() })
                    }
                    composable<AppRoute.Licenses> {
                        LicensesScreen(onBack = { navController.popBackStack() })
                    }
                }
            }
        }

        incomingShare?.let { payload ->
            val shareVm: ShareSheetViewModel = viewModel(
                factory = ShareSheetViewModel.Factory(container)
            )
            ShareSheetOverlay(
                payload = payload,
                viewModel = shareVm,
                onDismiss = onClearIncomingShare
            )
        }
    }
}
