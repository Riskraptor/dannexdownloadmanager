// Dannex Download Manager for Android: one standalone Gradle project (see README.md).

pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // What reads video pages on the phone: one file of one release, its version and SHA-256
        // pinned in app/build.gradle.kts. Nothing else comes from there, and it from nowhere else.
        exclusiveContent {
            forRepository {
                ivy {
                    name = "pageReader"
                    url = uri("https://github.com/")
                    patternLayout { artifact("[organisation]/[module]/releases/download/[revision]/[module]") }
                    metadataSources { artifact() }
                }
            }
            filter { includeModule("yt-dlp", "yt-dlp") }
        }
    }
}

rootProject.name = "Dannex Download Manager"
include(":app")
