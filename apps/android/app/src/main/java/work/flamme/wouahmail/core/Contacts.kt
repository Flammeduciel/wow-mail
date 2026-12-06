package work.flamme.wouahmail.core

import java.text.Normalizer

/** Recipient suggestion for the compose screen. */
data class ContactSuggestion(
    val name: String,
    val address: String,
    val count: Int,
    val lastAt: Long?,
    val photoUri: String? = null,
)

private val NO_REPLY = Regex(
    """^(no[._-]?reply|do[._-]?not[._-]?reply|noreply|ne[._-]?pas[._-]?repondre|mailer[._-]?daemon|postmaster|bounces?|notifications?[._-]?no[._-]?reply)([._+-].*)?$""",
)

/** Addresses that do not accept replies: never suggested, composer hidden. */
fun isNoReplyAddress(email: String): Boolean = NO_REPLY.matches(email.lowercase().substringBefore('@'))

private val COMBINING = Regex("\\p{Mn}+")

fun normalizeForSearch(value: String): String =
    COMBINING.replace(Normalizer.normalize(value, Normalizer.Form.NFD), "").lowercase().trim()

/** Names/addresses starting with the query first, then those containing it. */
fun filterContacts(contacts: List<ContactSuggestion>, query: String, exclude: List<String> = emptyList()): List<ContactSuggestion> {
    val excluded = exclude.map { it.lowercase() }.toSet()
    val pool = contacts.filter { it.address.lowercase() !in excluded }
    val needle = normalizeForSearch(query)
    if (needle.isEmpty()) return pool
    return pool.mapNotNull { contact ->
        val name = normalizeForSearch(contact.name)
        val address = normalizeForSearch(contact.address)
        val words = "$name ${address.substringBefore('@')}".split(Regex("""[\s._-]+"""))
        val score = when {
            words.any { it.startsWith(needle) } || address.startsWith(needle) -> 2
            name.contains(needle) || address.contains(needle) -> 1
            else -> -1
        }
        if (score > 0) contact to score else null
    }.sortedByDescending { it.second }.map { it.first }
}
