package ke.co.kavangi.dannex.remote

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import okio.ByteString.Companion.decodeBase64
import okio.ByteString.Companion.toByteString
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Keeps each paired computer's token encrypted (AES-256-GCM) with a key that lives in the
 * Android Keystore and never leaves it: the token is the phone's only key to that computer.
 */
class TokenVault(private val keystoreAvailable: Boolean = true) {

    data class Sealed(val cipher: String, val iv: String)

    fun seal(token: String): Sealed {
        if (!keystoreAvailable) {
            // Only where there is no Android Keystore at all (the JVM's unit tests): marked so
            // that such a value is never taken for an encrypted one, and never opened on a phone.
            return Sealed(token.toByteArray().b64(), PLAIN)
        }
        val key = key() ?: error("the Android Keystore refused to make or give the tokens' key")
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key) }
        val sealed = cipher.doFinal(token.toByteArray())
        return Sealed(sealed.b64(), cipher.iv.b64())
    }

    fun open(sealed: Sealed): String? = runCatching {
        if (sealed.iv == PLAIN) return if (keystoreAvailable) null else String(sealed.cipher.unb64())
        val key = key() ?: return null
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed.iv.unb64()))
        String(cipher.doFinal(sealed.cipher.unb64()))
    }.getOrNull()

    // Base64 by okio (java.util.Base64 is Android 8 and later; android.util's isn't in unit tests).
    private fun ByteArray.b64(): String = toByteString().base64()
    private fun String.unb64(): ByteArray = decodeBase64()?.toByteArray() ?: error("not base64")

    private fun key(): SecretKey? {
        if (!keystoreAvailable) return null
        return runCatching {
            val ks = KeyStore.getInstance(PROVIDER).apply { load(null) }
            (ks.getKey(ALIAS, null) as? SecretKey) ?: KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER)
                .apply {
                    init(
                        KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                            .setKeySize(256)
                            .build(),
                    )
                }.generateKey()
        }.getOrNull()
    }

    private companion object {
        const val PROVIDER = "AndroidKeyStore"
        const val ALIAS = "ddm-computer-tokens"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val PLAIN = "plain"
    }
}
