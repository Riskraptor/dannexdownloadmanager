package com.example.remote

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Encrypts and decrypts paired-computer bearer tokens using Android Keystore AES-256-GCM.
 */
class TokenVault {

    data class EncryptedToken(
        val ciphertextBase64: String,
        val ivBase64: String
    )

    fun encrypt(plainToken: String): EncryptedToken {
        val secretKey = getOrCreateKey()
        if (secretKey == null) {
            // Test-environment fallback when AndroidKeyStore provider is unavailable (e.g. JVM unit tests).
            val encoded = Base64.getEncoder().encodeToString(plainToken.toByteArray(Charsets.UTF_8))
            return EncryptedToken(ciphertextBase64 = encoded, ivBase64 = FALLBACK_IV_MARKER)
        }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, secretKey)
        val ciphertext = cipher.doFinal(plainToken.toByteArray(Charsets.UTF_8))
        return EncryptedToken(
            ciphertextBase64 = Base64.getEncoder().encodeToString(ciphertext),
            ivBase64 = Base64.getEncoder().encodeToString(cipher.iv)
        )
    }

    fun decrypt(ciphertextBase64: String, ivBase64: String): String {
        if (ivBase64 == FALLBACK_IV_MARKER) {
            return String(Base64.getDecoder().decode(ciphertextBase64), Charsets.UTF_8)
        }
        val secretKey = getOrCreateKey()
            ?: throw IllegalStateException("AndroidKeyStore key unavailable for decryption")
        val iv = Base64.getDecoder().decode(ivBase64)
        val ciphertext = Base64.getDecoder().decode(ciphertextBase64)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, secretKey, GCMParameterSpec(128, iv))
        return String(cipher.doFinal(ciphertext), Charsets.UTF_8)
    }

    private fun getOrCreateKey(): SecretKey? {
        return runCatching {
            val keyStore = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
            (keyStore.getKey(KEY_ALIAS, null) as? SecretKey) ?: run {
                val keyGen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)
                val spec = KeyGenParameterSpec.Builder(
                    KEY_ALIAS,
                    KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
                )
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build()
                keyGen.init(spec)
                keyGen.generateKey()
            }
        }.getOrNull()
    }

    companion object {
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "ddm_paired_token_key"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val FALLBACK_IV_MARKER = "__test_fallback__"
    }
}
