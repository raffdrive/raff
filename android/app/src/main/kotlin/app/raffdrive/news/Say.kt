package app.raffdrive.news

import android.content.res.Resources
import androidx.annotation.DrawableRes
import app.raffdrive.R
import app.raffdrive.api.models.News
import app.raffdrive.api.models.NewsKind
import app.raffdrive.ui.Icons

/** The same words as on the website. A message can stand for some `others` of the same kind too. */
fun Resources.title(news: News, others: Int = 0): String {
    val name = news.name.orEmpty()
    return when (news.kind) {
        NewsKind.shared -> {
            val who = news.by ?: getString(R.string.news_somebody)
            if (others == 0) {
                getString(R.string.news_shared, who, name)
            } else {
                getQuantityString(R.plurals.news_shared_more, others + 1, who, others + 1)
            }
        }

        NewsKind.newDevice -> getString(R.string.news_device, name)

        NewsKind.virus -> getString(R.string.news_virus, name)

        NewsKind.diskLow -> getString(R.string.news_disk_low)

        NewsKind.diskFull -> getString(R.string.news_disk_full)

        NewsKind.damaged -> (news.count ?: 1).toInt().let { getQuantityString(R.plurals.news_damaged, it, it) }

        NewsKind.scannerGone -> getString(R.string.news_scanner)
    }
}

/** What it means, and what somebody can do. */
fun Resources.text(news: News): String? = when (news.kind) {
    NewsKind.shared -> null
    NewsKind.newDevice -> R.string.news_device_text
    NewsKind.virus -> if (news.item == null) R.string.news_virus_other else R.string.news_virus_text
    NewsKind.diskLow -> R.string.news_disk_low_text
    NewsKind.diskFull -> R.string.news_disk_full_text
    NewsKind.damaged -> R.string.news_damaged_text
    NewsKind.scannerGone -> R.string.news_scanner_text
}?.let(::getString)

@get:DrawableRes
val News.icon
    get() = when (kind) {
        NewsKind.shared -> Icons.shared
        NewsKind.newDevice -> Icons.logIn
        NewsKind.virus -> Icons.virus
        NewsKind.diskLow, NewsKind.diskFull -> Icons.drive
        NewsKind.damaged -> Icons.damaged
        NewsKind.scannerGone -> Icons.unsafe
    }

val News.isTrouble get() = kind != NewsKind.shared && kind != NewsKind.newDevice
