package app.raffdrive.login

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Locks the key of this phone. Only the phone's own safe can open it, so a copy of our files is worth nothing. */
class Safe {
    private val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    fun lock(text: String): String {
        val cipher = Cipher.getInstance(KIND).apply { init(Cipher.ENCRYPT_MODE, key()) }
        return Base64.encodeToString(cipher.iv + cipher.doFinal(text.toByteArray()), Base64.NO_WRAP)
    }

    /** Some phones fail here now and then, for no reason. The next try works. */
    fun open(locked: String): String {
        val bytes = Base64.decode(locked, Base64.NO_WRAP)
        val open = {
            val cipher = Cipher.getInstance(KIND)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, IV))
            String(cipher.doFinal(bytes, IV, bytes.size - IV))
        }
        repeat(2) { tries -> runCatching { return open() }.onFailure { Thread.sleep(50L shl tries) } }
        return open()
    }

    private fun key(): SecretKey = store.getKey(NAME, null) as SecretKey? ?: KeyGenerator
        .getInstance(KeyProperties.KEY_ALGORITHM_AES, store.provider)
        .apply {
            init(
                KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build()
            )
        }
        .generateKey()

    private companion object {
        const val NAME = "device"
        const val KIND = "AES/GCM/NoPadding"
        const val IV = 12
    }
}
