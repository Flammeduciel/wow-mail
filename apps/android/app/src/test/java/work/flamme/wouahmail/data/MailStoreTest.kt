package work.flamme.wouahmail.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import work.flamme.wouahmail.core.Account
import work.flamme.wouahmail.core.ConversationTab
import work.flamme.wouahmail.core.EmailAddress
import work.flamme.wouahmail.core.Folder
import work.flamme.wouahmail.core.FolderRole
import work.flamme.wouahmail.core.MailCategory
import work.flamme.wouahmail.core.Message
import work.flamme.wouahmail.core.Thread

class MailStoreTest {
    private val store = MailStore(JdbcSql())

    private fun message(id: String, thread: String, from: String, at: Long, read: Boolean = false, category: MailCategory? = null) = Message(
        id = id, accountId = "a", folderId = "inbox", remoteUid = at, messageIdHeader = "<$id@x>", inReplyTo = null,
        referencesHeader = null, threadId = thread, senderName = from.substringBefore('@'), senderAddress = from,
        to = listOf(EmailAddress("Moi", "moi@x.fr")), cc = emptyList(), subject = "Sujet $id", bodyText = "Bonjour réunion $id",
        bodyHtmlSanitized = null, receivedAt = at, isRead = read, isStarred = false, hasAttachments = false, category = category,
    )

    private fun seed() {
        store.insertAccount(Account("a", "imap", "moi@x.fr", "Moi", createdAt = 1))
        store.upsertFolder(Folder("inbox", "a", "INBOX", "Boîte", FolderRole.INBOX))
        store.upsertFolder(Folder("spam", "a", "Spam", "Spam", FolderRole.SPAM))
        for (t in listOf("t1", "t2")) store.upsertThread(Thread(t, "a", "s", 0, 0, false, false))
        store.upsertMessage(message("m1", "t1", "claire@x.fr", 1000))
        store.upsertMessage(message("m2", "t1", "moi@x.fr", 2000, read = true))
        store.upsertMessage(message("m3", "t2", "promo@shop.fr", 3000, category = MailCategory.PROMOTIONS))
        listOf("t1", "t2").forEach(store::recomputeThreadAggregates)
    }

    @Test fun listsConversationsWithTheirCorrespondent() {
        seed()
        val all = store.listThreadSummaries()
        assertEquals(listOf("t2", "t1"), all.map { it.id })
        val t1 = all.first { it.id == "t1" }
        assertEquals("claire@x.fr", t1.contact.address)
        assertEquals(1, t1.unreadCount)
        assertEquals(2, t1.messageCount)
        assertEquals(listOf("t1"), store.listThreadSummaries(ListOptions(tab = ConversationTab.DISCUSSIONS)).map { it.id })
        assertEquals(listOf("t2"), store.listThreadSummaries(ListOptions(tab = ConversationTab.ACTUS)).map { it.id })
        assertEquals(2, store.countThreadSummaries().unread)
    }

    @Test fun upsertKeepsCategoryAndSearchFindsAccents() {
        seed()
        store.upsertMessage(message("m3", "t2", "promo@shop.fr", 3000, category = null))
        assertEquals(MailCategory.PROMOTIONS, store.getMessage("m3")!!.category)
        assertEquals(setOf("m1", "m2", "m3"), store.searchMessages("reunion").map { it.id }.toSet())
        assertEquals(listOf("m1"), store.searchMessages("claire").map { it.id })
    }

    @Test fun spamAndCorrespondents() {
        seed()
        store.moveMessageToFolder("m3", "spam")
        assertTrue(store.isThreadSpam("t2"))
        assertEquals(1, store.countUnread())
        val people = store.listCorrespondents(listOf("moi@x.fr"))
        assertEquals(listOf("promo@shop.fr", "claire@x.fr"), people.map { it.address })
        assertEquals(EmailAddress("Moi", "moi@x.fr"), AddressJson.decode(AddressJson.encode(listOf(EmailAddress("Moi", "moi@x.fr")))).first())
    }

    @Test fun deleteAccountRemovesEverything() {
        seed()
        store.deleteAccount("a")
        assertEquals(0, store.listThreadSummaries(ListOptions(includeArchived = true)).size)
        assertEquals(0, store.listAccounts().size)
    }
}
