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
class Safe(private val name: String = "device") {
    private val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    fun lock(text: String): String {
        fun cipher() = Cipher.getInstance(KIND).apply { init(Cipher.ENCRYPT_MODE, key()) }
        // The phone can lose what is in its safe, for example with an update. Then a new one has to do.
        val cipher = runCatching { cipher() }.getOrElse {
            store.deleteEntry(name)
            cipher()
        }
        return Base64.encodeToString(cipher.iv + cipher.doFinal(text.toByteArray()), Base64.NO_WRAP)
    }

    /** Some phones fail here now and then, for no reason. The next try works. Nothing if the safe was lost. */
    fun open(locked: String): String? {
        repeat(4) { tries ->
            runCatching {
                val bytes = Base64.decode(locked, Base64.NO_WRAP)
                val cipher = Cipher.getInstance(KIND)
                cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, IV))
                return String(cipher.doFinal(bytes, IV, bytes.size - IV))
            }
            Thread.sleep(50L shl tries)
        }
        return null
    }

    private fun key(): SecretKey = store.getKey(name, null) as SecretKey? ?: KeyGenerator
        .getInstance(KeyProperties.KEY_ALGORITHM_AES, store.provider)
        .apply {
            init(
                KeyGenParameterSpec.Builder(name, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build()
            )
        }
        .generateKey()

    private companion object {
        const val KIND = "AES/GCM/NoPadding"
        const val IV = 12
    }
}
