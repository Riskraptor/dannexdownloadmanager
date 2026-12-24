import java.security.MessageDigest
import java.util.zip.ZipEntry
import java.util.zip.ZipFile
import java.util.zip.ZipOutputStream

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
}

// The version all of DDM is at, from the one place it lives (the workspace's Cargo.toml): the
// phone app and the desktop it pairs with always say the same number. Read through Gradle, so a
// new version is never built from a configuration kept from before it.
val ddmVersion: String = Regex("""(?m)^\[workspace\.package][^\[]*?^version\s*=\s*"([^"]+)"""")
    .find(providers.fileContents(rootProject.layout.projectDirectory.file("../Cargo.toml")).asText.get())
    ?.groupValues?.get(1)
    ?: "0.0.0"

// 2.1.0 is 2010000 and its first fix (2.1.0.1) 2010001: Android installs a version over another
// only when this number grows.
val ddmVersionCode: Int = ddmVersion.split('.').map { it.toIntOrNull() ?: 0 }.let { p ->
    p[0] * 1_000_000 + p.getOrElse(1) { 0 } * 10_000 + p.getOrElse(2) { 0 } * 100 + p.getOrElse(3) { 0 }
}

// Where a release is signed from: the owner's own key, named by environment variables on the
// machine that builds releases (never in this repository, never on another machine).
// android/README.md, "Releases", says how to make it.
val releaseKey: String? = providers.environmentVariable("DDM_ANDROID_KEYSTORE").orNull

// What looks videos up on the phone (the part "Videos on the phone", packVideoTools below): the
// version of each and the SHA-256 of its file. The page reader is the same release for every
// processor; the engine it runs on comes built for each. -PddmVideoTools=false leaves them out
// (video pages then go to a paired computer, and the app says so).
val videoTools = providers.gradleProperty("ddmVideoTools").orNull != "false"
val videoReader = "2026.12.12"
val videoReaderSha = "64dc23fcd1838b1c085d20b4e60c63add7d8847f93348f58f28dc91ddf9a07cf"
val videoEngine = "0.18.1"
val videoEngineSha = "579b5fb480892b1abc2b218c2089699d52759cc8d7ba256bf876453f0365faef"

android {
    namespace = "ke.co.kavangi.dannex"
    // Compiled against Android 17 (what today's AndroidX wants); it runs as an Android 16 app
    // (targetSdk), so none of 17's new rules apply until they have been tried on a phone.
    compileSdk = 37

    defaultConfig {
        applicationId = "ke.co.kavangi.dannex"
        minSdk = 23
        targetSdk = 36
        versionCode = ddmVersionCode
        versionName = ddmVersion
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // The phone's processors libtorrent's native library is carried for: phones (arm64,
        // older 32-bit arm) and the emulator and Chromebooks (x86_64).
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64", "x86") }
        buildConfigField("boolean", "VIDEO_TOOLS", "$videoTools")
        buildConfigField("String", "VIDEO_READER", "\"$videoReader\"")
        // Which files the engine is made of: changed when packVideoTools packs it otherwise, too.
        buildConfigField("String", "VIDEO_ENGINE", "\"$videoEngine-${PackVideoTools.REVISION}\"")
    }

    signingConfigs {
        if (releaseKey != null) {
            create("release") {
                storeFile = file(releaseKey)
                storePassword = providers.environmentVariable("DDM_ANDROID_KEYSTORE_PASSWORD").orNull
                keyAlias = providers.environmentVariable("DDM_ANDROID_KEY_ALIAS").orNull ?: "dannex"
                keyPassword = providers.environmentVariable("DDM_ANDROID_KEY_PASSWORD").orNull
                    ?: providers.environmentVariable("DDM_ANDROID_KEYSTORE_PASSWORD").orNull
            }
        }
    }

    buildTypes {
        debug {
            // Beside the released app on the same phone, never in its place.
            applicationIdSuffix = ".debug"
            versionNameSuffix = "-debug"
        }
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // The owner's key when the release machine names it; a test build can be signed with
            // this computer's debug key (-PddmDebugSigned=true); else the APK is left unsigned.
            signingConfig = when {
                releaseKey != null -> signingConfigs.getByName("release")
                providers.gradleProperty("ddmDebugSigned").orNull == "true" -> signingConfigs.getByName("debug")
                else -> null
            }
        }
    }

    // The release build as it runs (R8, not debuggable), beside the others on a test phone, to
    // measure frame times: ke.co.kavangi.dannex.bench, signed with this computer's debug key.
    buildTypes.create("bench") {
        initWith(buildTypes.getByName("release"))
        applicationIdSuffix = ".bench"
        versionNameSuffix = "-bench"
        signingConfig = signingConfigs.getByName("debug")
        matchingFallbacks += listOf("release")
    }

    // One APK per processor for releases (each about a third of the universal one), and the
    // universal one beside them.
    splits {
        abi {
            isEnable = providers.gradleProperty("ddmAbiSplits").orNull != "false"
            reset()
            include("arm64-v8a", "armeabi-v7a", "x86_64", "x86")
            isUniversalApk = true
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    testOptions {
        unitTests {
            isIncludeAndroidResources = true
            isReturnDefaultValues = true
            // The screens' pictures (src/test/.../ui/shots): -PddmShots=<folder> draws them
            // there; without it those tests are skipped, so the everyday run stays fast.
            val shots = providers.gradleProperty("ddmShots").orNull
            all { test ->
                // One process runs them all, with the Androids they are tried on loaded beside each
                // other: Gradle's 512 MB aren't enough for that any more.
                test.maxHeapSize = "1536m"
                if (shots != null) {
                    test.systemProperty("ddm.shots", file(shots).absolutePath)
                    test.outputs.upToDateWhen { false }
                }
            }
        }
    }

    packaging {
        // The native libraries compressed in the APK and unpacked at install (the phone's own
        // processor's only): the universal APK is about half the download, and takes less room
        // on the phone than uncompressed libraries for four processors would. Their code is
        // aligned to 16 KB pages either way (libtorrent4j's 64-bit ones and the tunnel's).
        jniLibs {
            useLegacyPackaging = true
            // One of the video tools' files is a zip under a library's name: nothing to strip in it.
            keepDebugSymbols += "**/libddm_enginefiles.so"
        }
        resources {
            excludes += listOf("/META-INF/{AL2.0,LGPL2.1}", "/META-INF/versions/9/OSGI-INF/MANIFEST.MF")
        }
    }

    lint {
        abortOnError = true
        checkReleaseBuilds = true
        // Library versions are chosen to work together and to come from this computer's cache
        // (README: Toolchain); lint's "a newer version exists" says nothing about the app.
        disable += listOf("GradleDependency", "AndroidGradlePluginVersion", "NewerVersionAvailable")
        // A call newer than the oldest Android the app installs on stops the build: every one is
        // guarded by its version (Android 6 is minSdk 23).
        fatal += listOf("NewApi")
    }

    sourceSets {
        getByName("main") {
            // The tunnel's libraries, built by buildTunnel below (never kept in the repository).
            jniLibs.directories.add(layout.buildDirectory.dir("tunnel/jniLibs").get().asFile.path)
            if (videoTools) jniLibs.directories.add(layout.buildDirectory.dir("videotools/jniLibs").get().asFile.path)
        }
    }

    dependenciesInfo {
        // F-Droid and other stores refuse a blob only Google can read.
        includeInApk = false
        includeInBundle = false
    }
}

// The tunnel that reaches a paired computer from anywhere (android/tunnel, Rust and iroh), built
// for each processor the APK carries with cargo-ndk, 16 KB pages aligned. Needs Rust, cargo-ndk
// and the NDK (android/README.md: Toolchain); -PddmTunnel=false leaves it out (the app then
// reaches computers on the home network only, and says so).
val tunnelOut = layout.buildDirectory.dir("tunnel/jniLibs")
val buildTunnel = tasks.register<Exec>("buildTunnel") {
    description = "Builds the iroh tunnel's native library for every processor."
    val crate = rootProject.layout.projectDirectory.dir("tunnel")
    workingDir = crate.asFile
    inputs.dir(crate.dir("src"))
    inputs.file(crate.file("Cargo.toml"))
    inputs.file(crate.file("Cargo.lock")).optional()
    outputs.dir(tunnelOut)
    val ndk = providers.environmentVariable("ANDROID_NDK_HOME").orNull
        ?: androidComponents.sdkComponents.sdkDirectory.get().asFile.resolve("ndk/28.2.13676358").path
    environment("ANDROID_NDK_HOME", ndk)
    environment("CARGO_TARGET_DIR", rootProject.layout.projectDirectory.dir("../target/android-tunnel").asFile.path)
    environment("RUSTFLAGS", "-C link-arg=-Wl,-z,max-page-size=16384")
    commandLine(
        "cargo", "ndk",
        "-t", "arm64-v8a", "-t", "armeabi-v7a", "-t", "x86_64", "-t", "x86",
        "--platform", "23",
        "-o", tunnelOut.get().asFile.path,
        "build", "--release",
    )
    // cargo-ndk copies iroh's own dynamic libraries too; the tunnel's library holds all it needs.
    val out = tunnelOut.get().asFile
    doLast { out.walk().filter { it.isFile && it.name != "libddm_tunnel.so" }.forEach { it.delete() } }
}
if (providers.gradleProperty("ddmTunnel").orNull != "false") {
    tasks.matching { it.name.startsWith("merge") && it.name.endsWith("JniLibFolders") }.configureEach { dependsOn(buildTunnel) }
}

/**
 * The part that reads video pages, packed into the app. Android 10 and later run no program an
 * app wrote itself, only those installed with it, and it installs only files named lib*.so: the
 * engine's program and the JavaScript engine go in as they are, the engine's own files and the
 * reader as zips under such names, unpacked on first use (video/Tools.kt). The engine comes from
 * a published Android library, of which nothing but these files is taken; what DDM never uses of
 * it (its tests, its screen and database parts) is left out, which is a third of it.
 */
abstract class PackVideoTools : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.NONE)
    abstract val engine: ConfigurableFileCollection

    @get:InputFiles
    @get:PathSensitive(PathSensitivity.NONE)
    abstract val reader: ConfigurableFileCollection

    @get:Input
    abstract val engineSha: Property<String>

    @get:Input
    abstract val readerSha: Property<String>

    @get:Input
    val revision = REVISION

    /** What is each processor's own. */
    @get:OutputDirectory
    abstract val out: DirectoryProperty

    /** What is the same for all of them, once: assets (5.6 MB in an APK; the universal one is 17 MB smaller for it). */
    @get:OutputDirectory
    abstract val shared: DirectoryProperty

    @TaskAction
    fun pack() {
        val aar = checked(engine.singleFile, engineSha.get())
        val pages = checked(reader.singleFile, readerSha.get())
        val to = out.get().asFile
        to.deleteRecursively()
        val abis = listOf("arm64-v8a", "armeabi-v7a", "x86_64", "x86")
        val files = abis.associateWith { File(temporaryDir, "$it.zip") }
        ZipFile(aar).use { zip ->
            for (abi in abis) {
                val dir = File(to, abi).apply { mkdirs() }
                fun take(name: String, file: File) {
                    val e = zip.getEntry("jni/$abi/$name") ?: throw GradleException("$name for $abi isn't in the engine's library")
                    zip.getInputStream(e).use { s -> file.outputStream().use { s.copyTo(it) } }
                }
                take("libpython.so", File(dir, "libddm_engine.so"))
                take("libqjs.so", File(dir, "libddm_js.so"))
                take("libpython.zip.so", files.getValue(abi))
            }
        }
        val same = files.values.map(::plain).reduce { a, b -> a intersect b }.map { it.first }.toSet()
        for (abi in abis) slim(files.getValue(abi), File(to, "$abi/libddm_enginefiles.so")) { it !in same }
        val assets = File(shared.get().asFile, "video")
        assets.deleteRecursively()
        assets.mkdirs()
        slim(files.getValue(abis[0]), File(assets, "engine.zip")) { it in same }
        pages.copyTo(File(assets, "reader.zip"))
        files.values.forEach { it.delete() }
    }

    /** The files of [zip] that could be every processor's (its libraries and their links never are), each with what it holds. */
    private fun plain(zip: File): Set<Pair<String, String>> = ZipFile(zip).use { z ->
        z.entries().asSequence().filter { !it.isDirectory && wanted(it.name) && !it.name.startsWith("usr/lib/lib") && !it.name.endsWith(".so") }.map { e ->
            val d = MessageDigest.getInstance("SHA-256")
            z.getInputStream(e).use { d.update(it.readBytes()) }
            e.name to d.digest().joinToString("") { "%02x".format(it) }
        }.toSet()
    }

    private fun checked(file: File, sha: String): File {
        val d = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { s ->
            val buf = ByteArray(1 shl 16)
            while (true) {
                val n = s.read(buf)
                if (n < 0) break
                d.update(buf, 0, n)
            }
        }
        val got = d.digest().joinToString("") { "%02x".format(it) }
        if (got != sha) throw GradleException("${file.name} isn't the file pinned in app/build.gradle.kts: its SHA-256 is $got")
        return file
    }

    /** The engine's files that [take] says, without those never used, its libraries under the names they are asked for by (no links). */
    private fun slim(from: File, to: File, take: (String) -> Boolean) {
        ZipFile(from).use { zip ->
            val all = zip.entries().asSequence().filter { !it.isDirectory }.associateBy { it.name }
            ZipOutputStream(to.outputStream().buffered()).use { out ->
                out.setLevel(9)
                val kept = mutableSetOf<String>()
                for (name in all.keys.sorted()) {
                    if (!wanted(name) || !take(name)) continue
                    var bytes = zip.getInputStream(all.getValue(name)).use { it.readBytes() }
                    var target = name
                    // A link is a small file holding the name of another beside it.
                    while (bytes.size < 100 && name.startsWith("usr/lib/lib")) {
                        target = "usr/lib/" + bytes.toString(Charsets.UTF_8).trim()
                        bytes = zip.getInputStream(all[target] ?: break).use { it.readBytes() }
                    }
                    out.putNextEntry(ZipEntry(name).apply { time = 315_532_800_000L })
                    out.write(bytes)
                    out.closeEntry()
                    kept += name
                }
                val missing = LIBRARIES.map { "usr/lib/$it" }.filter(take) - kept
                if (missing.isNotEmpty()) throw GradleException("the engine's library has no $missing")
            }
        }
    }

    private fun wanted(name: String): Boolean {
        val lib = "usr/lib/"
        if (name.startsWith("usr/etc/")) return name == "usr/etc/tls/cert.pem"
        if (!name.startsWith(lib)) return false
        val rest = name.removePrefix(lib)
        if ('/' !in rest) return rest in LIBRARIES
        val py = "python3.12/"
        if (!rest.startsWith(py)) return false
        val module = rest.removePrefix(py)
        if (module.endsWith(".orig") || module.endsWith(".pyc") || module.endsWith(".a")) return false
        if (module.startsWith("lib-dynload/")) return module.removePrefix("lib-dynload/").substringBefore('.') !in UNUSED_PARTS
        return UNUSED.none { module.startsWith(it) } && "/SelfTest/" !in module
    }

    companion object {
        /** Raised when what is packed changes while the engine's version doesn't. */
        const val REVISION = 1

        /** What the engine's program and the parts of it kept ask the phone's linker for, by these names. */
        private val LIBRARIES = setOf(
            "libandroid-support.so", "libandroid-posix-semaphore.so", "libbz2.so.1.0", "libcrypto.so.3", "libexpat.so.1",
            "libffi.so", "liblzma.so.5", "libpython3.12.so.1.0", "libssl.so.3", "libz.so.1",
        )

        private val UNUSED_PARTS = setOf(
            "_curses", "_curses_panel", "readline", "_gdbm", "_dbm", "_crypt", "_sqlite3", "ossaudiodev", "audioop", "_lsprof",
            "_testcapi", "_testinternalcapi", "_testbuffer", "_testclinic", "_testimportmultiple", "_testmultiphase",
            "_testsinglephase", "_ctypes_test", "_xxtestfuzz", "_xxinterpchannels", "_xxsubinterpreters", "xxlimited", "xxlimited_35",
            "xxsubtype", "spwd", "nis",
        )

        private val UNUSED = listOf(
            "lib2to3/", "idlelib/", "tkinter/", "turtledemo/", "ensurepip/", "venv/", "pydoc_data/", "test/", "curses/", "dbm/",
            "sqlite3/", "wsgiref/", "config-3.12", "site-packages/mutagen",
        )
    }
}

if (videoTools) {
    val engineFiles = configurations.create("videoEngine") {
        isCanBeConsumed = false
        isCanBeResolved = true
        isTransitive = false
    }
    val readerFile = configurations.create("videoReader") {
        isCanBeConsumed = false
        isCanBeResolved = true
        isTransitive = false
    }
    dependencies {
        engineFiles("io.github.junkfood02.youtubedl-android:library:$videoEngine@aar")
        readerFile("yt-dlp:yt-dlp:$videoReader")
    }
    val packVideoTools = tasks.register<PackVideoTools>("packVideoTools") {
        description = "Packs what looks videos up on the phone, for every processor."
        engine.from(engineFiles)
        reader.from(readerFile)
        engineSha.set(videoEngineSha)
        readerSha.set(videoReaderSha)
        out.set(layout.buildDirectory.dir("videotools/jniLibs"))
    }
    tasks.matching { it.name.startsWith("merge") && it.name.endsWith("JniLibFolders") }.configureEach { dependsOn(packVideoTools) }
    androidComponents.onVariants { it.sources.assets?.addGeneratedSourceDirectory(packVideoTools, PackVideoTools::shared) }
}

ksp {
    arg("room.schemaLocation", "$projectDir/schemas")
    arg("room.generateKotlin", "true")
}

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.lifecycle.process)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.extended)
    implementation(libs.androidx.room.runtime)
    implementation(libs.androidx.room.ktx)
    ksp(libs.androidx.room.compiler)
    implementation(libs.androidx.work.runtime)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.androidx.documentfile)
    implementation(libs.androidx.webkit)
    implementation(libs.androidx.camera.camera2)
    implementation(libs.androidx.camera.lifecycle)
    implementation(libs.androidx.camera.view)
    implementation(libs.androidx.media3.exoplayer)
    implementation(libs.androidx.media3.session)
    implementation(libs.androidx.media3.ui)
    implementation(libs.androidx.media3.datasource.okhttp)
    implementation(libs.androidx.media3.muxer)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.okhttp)
    implementation(libs.zxing.core)
    implementation(libs.libtorrent4j)
    implementation(libs.libtorrent4j.android.arm64)
    implementation(libs.libtorrent4j.android.arm)
    implementation(libs.libtorrent4j.android.x8664)
    implementation(libs.libtorrent4j.android.x86)

    debugImplementation(libs.androidx.compose.ui.tooling)
    debugImplementation(libs.androidx.compose.ui.test.manifest)

    testImplementation(platform(libs.androidx.compose.bom))
    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.okhttp.mockwebserver)
    testImplementation(libs.okhttp.tls)
    testImplementation(libs.robolectric)
    testImplementation(libs.androidx.test.core)
    testImplementation(libs.androidx.test.ext.junit)
    testImplementation(libs.androidx.work.testing)
    testImplementation(libs.androidx.compose.ui.test.junit4)

    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.rules)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.uiautomator)
    // Compose's test rule drives Espresso; 3.5 calls an input API Android 16 and later removed.
    androidTestImplementation(libs.androidx.test.espresso)
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation(libs.okhttp.mockwebserver)
    androidTestImplementation(libs.okhttp.tls)
    androidTestImplementation(libs.kotlinx.coroutines.test)
}
