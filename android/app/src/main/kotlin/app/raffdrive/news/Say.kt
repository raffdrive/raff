package app.raffdrive.news

import android.content.res.Resources
import androidx.annotation.DrawableRes
import app.raffdrive.R
import app.raffdrive.api.models.Kind
import app.raffdrive.api.models.News
import app.raffdrive.ui.Icons

/** The same words as on the website. A message can stand for some `others` of the same kind too. */
fun Resources.title(news: News, others: Int = 0): String {
    val name = news.name.orEmpty()
    return when (news.kind) {
        Kind.shared -> {
            val who = news.by ?: getString(R.string.news_somebody)
            if (others == 0) {
                getString(R.string.news_shared, who, name)
            } else {
                getQuantityString(R.plurals.news_shared_more, others + 1, who, others + 1)
            }
        }

        Kind.newDevice -> getString(R.string.news_device, name)

        Kind.virus -> getString(R.string.news_virus, name)

        Kind.diskLow -> getString(R.string.news_disk_low)

        Kind.diskFull -> getString(R.string.news_disk_full)

        Kind.damaged -> (news.count ?: 1).toInt().let { getQuantityString(R.plurals.news_damaged, it, it) }

        Kind.scannerGone -> getString(R.string.news_scanner)
    }
}

/** What it means, and what somebody can do. */
fun Resources.text(news: News): String? = when (news.kind) {
    Kind.shared -> null
    Kind.newDevice -> R.string.news_device_text
    Kind.virus -> if (news.item == null) R.string.news_virus_other else R.string.news_virus_text
    Kind.diskLow -> R.string.news_disk_low_text
    Kind.diskFull -> R.string.news_disk_full_text
    Kind.damaged -> R.string.news_damaged_text
    Kind.scannerGone -> R.string.news_scanner_text
}?.let(::getString)

@get:DrawableRes
val News.icon
    get() = when (kind) {
        Kind.shared -> Icons.shared
        Kind.newDevice -> Icons.logIn
        Kind.virus -> Icons.virus
        Kind.diskLow, Kind.diskFull -> Icons.drive
        Kind.damaged -> Icons.damaged
        Kind.scannerGone -> Icons.unsafe
    }

val News.isTrouble get() = kind != Kind.shared && kind != Kind.newDevice
