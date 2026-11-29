package com.example.ui.screens.settings

data class OpenSourceLibrary(
    val name: String,
    val author: String,
    val license: String,
    val compatibilityNote: String
)

/**
 * Complete inventory of FOSS libraries bundled in Dannex Download Manager.
 * All listed licenses are compatible with GPL-3.0-or-later.
 */
object BundledLicenses {
    val all: List<OpenSourceLibrary> = listOf(
        OpenSourceLibrary(
            name = "Kotlin Standard Library & Coroutines",
            author = "JetBrains s.r.o.",
            license = "Apache-2.0",
            compatibilityNote = "GPL-3.0-or-later compatible"
        ),
        OpenSourceLibrary(
            name = "Kotlinx Serialization",
            author = "JetBrains s.r.o.",
            license = "Apache-2.0",
            compatibilityNote = "GPL-3.0-or-later compatible"
        ),
        OpenSourceLibrary(
            name = "AndroidX Jetpack (Core, Activity, Lifecycle, Navigation, Room, DataStore, WorkManager, CameraX)",
            author = "The Android Open Source Project",
            license = "Apache-2.0",
            compatibilityNote = "GPL-3.0-or-later compatible"
        ),
        OpenSourceLibrary(
            name = "Jetpack Compose & Material 3",
            author = "The Android Open Source Project",
            license = "Apache-2.0",
            compatibilityNote = "GPL-3.0-or-later compatible"
        ),
        OpenSourceLibrary(
            name = "AndroidX Media3 (ExoPlayer, UI, Session, OkHttp DataSource)",
            author = "The Android Open Source Project",
            license = "Apache-2.0",
            compatibilityNote = "GPL-3.0-or-later compatible"
        ),
        OpenSourceLibrary(
            name = "OkHttp & Okio",
            author = "Square, Inc.",
            license = "Apache-2.0",
            compatibilityNote = "GPL-3.0-or-later compatible"
        ),
        OpenSourceLibrary(
            name = "ZXing (Zebra Crossing) Core",
            author = "ZXing Authors",
            license = "Apache-2.0",
            compatibilityNote = "GPL-3.0-or-later compatible"
        ),
        OpenSourceLibrary(
            name = "libtorrent4j",
            author = "Alden Torres & libtorrent4j contributors",
            license = "MIT",
            compatibilityNote = "GPL-3.0-or-later compatible (wraps arvidn/libtorrent, BSD-3-Clause)"
        ),
        OpenSourceLibrary(
            name = "Plus Jakarta Sans, Inter & JetBrains Mono Fonts",
            author = "Tokotype / Rasmus Andersson / JetBrains",
            license = "SIL Open Font License 1.1",
            compatibilityNote = "Bundled typography assets; GPL-3.0-or-later distribution compatible"
        )
    )
}
