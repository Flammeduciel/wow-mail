package work.flamme.wouahmail.contacts

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.provider.ContactsContract

/** What the phone's address book knows about an email address. */
data class PhoneContact(val name: String, val photoUri: String?, val starred: Boolean)

/**
 * Names and photos from the phone's contacts (READ_CONTACTS), the way any
 * mail app does: no Google API, works for every provider.
 */
class PhoneContacts(private val context: Context) {
    @Volatile private var cache: Map<String, PhoneContact> = emptyMap()
    @Volatile private var loadedAt = 0L

    fun hasPermission() = context.checkSelfPermission(Manifest.permission.READ_CONTACTS) == PackageManager.PERMISSION_GRANTED

    fun get(address: String?): PhoneContact? = address?.let { all()[it.trim().lowercase()] }

    /** Cached for a minute; [refresh] forces a reload (after the permission is granted). */
    fun all(): Map<String, PhoneContact> {
        if (System.currentTimeMillis() - loadedAt > 60_000) refresh()
        return cache
    }

    fun refresh() {
        loadedAt = System.currentTimeMillis()
        if (!hasPermission()) { cache = emptyMap(); return }
        val result = HashMap<String, PhoneContact>()
        val projection = arrayOf(
            ContactsContract.CommonDataKinds.Email.ADDRESS,
            ContactsContract.Contacts.DISPLAY_NAME_PRIMARY,
            ContactsContract.Contacts.PHOTO_THUMBNAIL_URI,
            ContactsContract.Contacts.STARRED,
        )
        runCatching {
            context.contentResolver.query(ContactsContract.CommonDataKinds.Email.CONTENT_URI, projection, null, null, null)?.use { c ->
                while (c.moveToNext()) {
                    val address = c.getString(0)?.trim()?.lowercase() ?: continue
                    if (address.isEmpty()) continue
                    val name = c.getString(1) ?: ""
                    val existing = result[address]
                    val contact = PhoneContact(name, c.getString(2), c.getInt(3) == 1)
                    if (existing == null || (existing.photoUri == null && contact.photoUri != null)) result[address] = contact
                }
            }
        }
        cache = result
    }
}
