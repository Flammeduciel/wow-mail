package work.flamme.wouahmail.mail

import com.icegreen.greenmail.util.GreenMail
import com.icegreen.greenmail.util.ServerSetup
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import work.flamme.wouahmail.core.Account
import work.flamme.wouahmail.data.JdbcSql
import work.flamme.wouahmail.data.MailStore
import java.util.Date
import java.util.Properties
import javax.mail.Message
import javax.mail.Session
import javax.mail.internet.InternetAddress
import javax.mail.internet.MimeBodyPart
import javax.mail.internet.MimeMessage
import javax.mail.internet.MimeMultipart
import javax.mail.util.ByteArrayDataSource
import javax.activation.DataHandler

/** The sync against a real IMAP server: batches, progress, no attachment download. */
class ImapSyncTest {
    private val me = "camille@exemple.fr"
    private lateinit var server: GreenMail
    private lateinit var store: MailStore
    private lateinit var provider: ImapProvider
    private val account = Account("acc", "imap", me, "Camille", createdAt = 0)

    @Before
    fun setUp() {
        server = GreenMail(ServerSetup(0, "127.0.0.1", ServerSetup.PROTOCOL_IMAP)).apply { start() }
        server.setUser(me, me, "secret")
        val port = server.imap.port
        val config = ImapAccountConfig(ServerSettings("127.0.0.1", port, Security.NONE), ServerSettings("127.0.0.1", 25, Security.NONE), me, "secret")
        store = MailStore(JdbcSql())
        store.insertAccount(account)
        provider = ImapProvider(me, { config }, { "INBOX" })
    }

    @After
    fun tearDown() { server.stop() }

    private fun deliver(index: Int, attachmentBytes: Int = 0) {
        val session = Session.getInstance(Properties())
        val m = MimeMessage(session)
        m.setFrom(InternetAddress("ami$index@exemple.fr", "Ami $index"))
        m.setRecipient(Message.RecipientType.TO, InternetAddress(me))
        m.subject = "Sujet $index"
        m.sentDate = Date()
        val alternative = MimeMultipart("alternative").apply {
            addBodyPart(MimeBodyPart().apply { setText("Bonjour numéro $index", "UTF-8") })
            addBodyPart(MimeBodyPart().apply { setContent("<p>Bonjour <b>numéro $index</b></p>", "text/html; charset=UTF-8") })
        }
        if (attachmentBytes > 0) {
            val mixed = MimeMultipart("mixed")
            mixed.addBodyPart(MimeBodyPart().apply { setContent(alternative) })
            mixed.addBodyPart(MimeBodyPart().apply {
                dataHandler = DataHandler(ByteArrayDataSource(ByteArray(attachmentBytes) { (it % 251).toByte() }, "video/mp4"))
                fileName = "video-$index.mp4"
            })
            m.setContent(mixed)
        } else {
            m.setContent(alternative)
        }
        m.saveChanges()
        server.getUserManager().getUser(me).deliver(m)
    }

    @Test
    fun firstSyncComesInBatchesAndSkipsAttachments(): Unit = runBlocking {
        repeat(65) { deliver(it, attachmentBytes = if (it % 10 == 0) 4_000_000 else 0) }
        val ratios = ArrayList<Float>()
        var batches = 0
        val engine = SyncEngine(store, provider, onProgress = { ratios += it.ratio }, onBatchStored = { batches++ })
        val started = System.currentTimeMillis()
        val result = engine.syncAccount(account)
        val elapsed = System.currentTimeMillis() - started
        println("first sync: ${result.fetchedCount} mails, $batches batches, ${elapsed} ms, progress=$ratios")

        assertEquals(65, result.fetchedCount)
        assertEquals(4, batches) // 65 mails / 20 per batch
        assertTrue("progress must move during the fetch", ratios.count { it > 0f && it < 1f } >= 3)
        assertTrue(result.added.isEmpty())

        val inbox = store.listFolders("acc").first { it.remoteFolderId == "INBOX" }
        val withVideo = store.findMessageByRemoteUid("acc", inbox.id, 1)!!
        assertEquals("Bonjour numéro 0", withVideo.bodyText.trim())
        assertTrue(withVideo.bodyHtmlSanitized!!.contains("numéro 0"))
        val attachments = store.listAttachmentsByMessage(withVideo.id)
        assertEquals(listOf("video-0.mp4"), attachments.map { it.filename })
        assertTrue(attachments.single().sizeBytes > 2_000_000)

        // Next sync: only the new mail, announced as new.
        deliver(100); deliver(101)
        val next = SyncEngine(store, provider).syncAccount(store.getAccount("acc")!!)
        assertEquals(2, next.fetchedCount)
        assertEquals(setOf("Sujet 100", "Sujet 101"), next.added.map { it.subject }.toSet())
        val again = SyncEngine(store, provider).syncAccount(store.getAccount("acc")!!)
        assertEquals(0, again.fetchedCount)
    }

    @Test
    fun attachmentDownloadStreamsToFile(): Unit = runBlocking {
        deliver(1, attachmentBytes = 3_000_000)
        SyncEngine(store, provider).syncAccount(account)
        val inbox = store.listFolders("acc").first { it.remoteFolderId == "INBOX" }
        val message = store.findMessageByRemoteUid("acc", inbox.id, 1)!!
        val a = store.listAttachmentsByMessage(message.id).single()
        val target = java.io.File.createTempFile("att", ".mp4")
        provider.downloadAttachment(1, a.remotePartId!!, target)
        assertEquals(3_000_000L, target.length())
        target.delete()
    }
}
