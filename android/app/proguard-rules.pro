# R8 rules for Dannex Download Manager's release build. AndroidX, Media3, OkHttp and
# kotlinx.serialization bring their own rules; only what they can't know is here.

-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod

# The wire models (kotlinx.serialization): their generated serializers, found by name.
-keepclassmembers @kotlinx.serialization.Serializable class ke.co.kavangi.dannex.** {
    *** Companion;
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class ke.co.kavangi.dannex.**$$serializer { *; }

# The tunnel's native library (android/tunnel) finds its Kotlin side by class and method names.
-keep class ke.co.kavangi.dannex.remote.Tunnel { native <methods>; }
-keep class ke.co.kavangi.dannex.browser.ShieldNative { native <methods>; }

# libtorrent4j: SWIG's JNI calls back into its Java classes by name.
-keep class org.libtorrent4j.** { *; }
-dontwarn org.libtorrent4j.**

# OkHttp's optional TLS providers, absent on Android.
-dontwarn org.bouncycastle.**
-dontwarn org.conscrypt.**
-dontwarn org.openjsse.**
