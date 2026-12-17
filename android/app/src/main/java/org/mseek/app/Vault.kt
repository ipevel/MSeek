package org.mseek.app

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties.*
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal class Vault(context: Context) {
    private val records = context.getSharedPreferences("credentials", Context.MODE_PRIVATE)
    private val key by lazy {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        val alias = "mseek.credentials"
        store.getKey(alias, null) as? SecretKey ?: KeyGenerator.getInstance(KEY_ALGORITHM_AES, "AndroidKeyStore").run {
            init(KeyGenParameterSpec.Builder(alias, PURPOSE_ENCRYPT or PURPOSE_DECRYPT)
                .setBlockModes(BLOCK_MODE_GCM).setEncryptionPaddings(ENCRYPTION_PADDING_NONE).build())
            generateKey()
        }
    }

    @Synchronized fun access(operation: String, name: String, value: String): String? {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        when (operation) {
            "delete" -> check(records.edit().remove(name).commit())
            "write" -> {
                cipher.init(Cipher.ENCRYPT_MODE, key)
                cipher.updateAAD(name.toByteArray())
                val encrypted = cipher.iv + cipher.doFinal(value.toByteArray())
                check(records.edit().putString(name, Base64.encodeToString(encrypted, Base64.NO_WRAP)).commit())
            }
            "read" -> {
                val encrypted = Base64.decode(records.getString(name, null) ?: return null, Base64.NO_WRAP)
                cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, encrypted, 0, 12))
                cipher.updateAAD(name.toByteArray())
                return cipher.doFinal(encrypted, 12, encrypted.size - 12).decodeToString()
            }
            else -> error("Unknown credential operation")
        }
        return null
    }
}
