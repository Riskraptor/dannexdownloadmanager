package com.example.ui.navigation

import kotlinx.serialization.Serializable

/**
 * Type-safe Navigation Compose route keys (`@Serializable`).
 */
sealed interface AppRoute {
    @Serializable
    data object PhoneDownloads : AppRoute

    @Serializable
    data object Computers : AppRoute

    @Serializable
    data object PlayerHub : AppRoute

    @Serializable
    data object Settings : AppRoute

    @Serializable
    data class PairComputer(val prefillLink: String? = null) : AppRoute

    @Serializable
    data class Player(val mediaKey: String) : AppRoute

    @Serializable
    data object About : AppRoute

    @Serializable
    data object Licenses : AppRoute
}
