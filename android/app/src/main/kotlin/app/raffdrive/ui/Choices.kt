package app.raffdrive.ui

import app.raffdrive.net.json
import app.raffdrive.store.Setting
import app.raffdrive.store.Settings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable

enum class Sort { Name, Newest, Oldest, Largest }

enum class Theme { System, Light, Dark }

/** What a person chose on this phone. It stays here and is never sent. */
@Serializable
data class Choices(
    val isTiles: Boolean = false,
    val sort: Sort = Sort.Name,
    val theme: Theme = Theme.System,
    val hue: Hue = Hue.Blue,
    /** Whoever opens the app has to show that this is their phone. */
    val isLocked: Boolean = false,
    /** They were not asked yet if this phone should tell them what is new. */
    val offersPush: Boolean = true
)

class ChoiceStore(private val settings: Settings, private val life: CoroutineScope) {
    /** Nothing for the few milliseconds until the phone says it. */
    val now = settings.follow(NAME).distinctUntilChanged()
        .map { known -> known?.let { runCatching { json.decodeFromString<Choices>(it) }.getOrNull() } ?: Choices() }
        .stateIn(life, SharingStarted.Eagerly, null)

    fun change(how: (Choices) -> Choices) {
        val next = how(now.value ?: return)
        life.launch { settings.set(Setting(NAME, json.encodeToString(next))) }
    }

    private companion object {
        const val NAME = "choices"
    }
}
