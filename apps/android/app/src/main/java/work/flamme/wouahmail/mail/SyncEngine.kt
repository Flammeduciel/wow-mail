package work.flamme.wouahmail.mail

import work.flamme.wouahmail.core.Account
import work.flamme.wouahmail.core.Attachment
import work.flamme.wouahmail.core.DownloadState
import work.flamme.wouahmail.core.EchoCandidate
import work.flamme.wouahmail.core.Folder
import work.flamme.wouahmail.core.Message
import work.flamme.wouahmail.core.SENT_ECHO_WINDOW_MS
import work.flamme.wouahmail.core.SyncState
import work.flamme.wouahmail.core.SyncStatus
import work.flamme.wouahmail.core.Thread
import work.flamme.wouahmail.core.ThreadingInput
import work.flamme.wouahmail.core.computeThreadKey
import work.flamme.wouahmail.core.deterministicId
import work.flamme.wouahmail.core.findSentEcho
import work.flamme.wouahmail.core.htmlToText
import work.flamme.wouahmail.core.normalizeSubject
import work.flamme.wouahmail.core.parseMessageIds
import work.flamme.wouahmail.core.sanitizeHtml
import work.flamme.wouahmail.core.scopedThreadId
import work.flamme.wouahmail.core.threadKeyOf
import work.flamme.wouahmail.CrashLog
import work.flamme.wouahmail.data.MailStore

/** First sync of a folder: the last 30 days... */
const val INITIAL_WINDOW_MS = 30L * 24 * 60 * 60 * 1000
/** ...up to this many mails (older mail comes with infinite scroll). */
const val INITIAL_LIMIT = 500

/** Local row id of a mail known by its Message-ID (shared by sync and sent copies). */
fun localMessageId(accountId: String, messageId: String) = "msg_${deterministicId(accountId, messageId)}"

/** Provider attachment metadata to local rows with stable ids. */
fun toLocalAttachments(messageId: String, remote: List<RemoteAttachment>) = remote.mapIndexed { index, a ->
    Attachment(
        id = "att_${deterministicId(messageId, index.toString(), a.filename)}",
        messageId = messageId, filename = a.filename, mimeType = a.mimeType, sizeBytes = a.sizeBytes,
        remotePartId = a.remotePartId, localPath = null, downloadState = DownloadState.REMOTE,
    )
}

data class SyncResult(val added: List<Message>, val fetchedCount: Int, val uidValidityReset: Boolean)
data class SyncProgress(val ratio: Float, val stored: Int)

class SyncCancelledException : Exception("Synchronisation interrompue (compte supprimé)")

/** Mails fetched per IMAP round: small enough for the list to fill in steadily. */
const val BATCH_SIZE = 20

/** Port of `apps/mail/src/sync/sync-engine.ts`, IMAP only. */
class SyncEngine(
    private val store: MailStore,
    private val provider: ImapProvider,
    private val now: () -> Long = System::currentTimeMillis,
    private val fetchLimit: Int = 50,
    private val onProgress: ((SyncProgress) -> Unit)? = null,
    private val isCancelled: () -> Boolean = { false },
    /** Called after each stored batch, so the screens can show the mail already there. */
    private val onBatchStored: (() -> Unit)? = null,
) {
    private var stored = 0

    private fun throwIfCancelled() { if (isCancelled()) throw SyncCancelledException() }

    suspend fun syncAccount(account: Account): SyncResult {
        if (!account.syncEnabled) return SyncResult(emptyList(), 0, false)
        store.updateAccountSyncStatus(account.id, SyncStatus.SYNCING, account.lastSyncAt)
        val added = ArrayList<Message>()
        var fetched = 0
        var reset = false
        try {
            val folders = ensureFolders(account)
            stored = 0
            folders.forEachIndexed { index, folder ->
                throwIfCancelled()
                val r = syncFolder(account, folder) { share ->
                    onProgress?.invoke(SyncProgress(minOf(1f, (index + share) / maxOf(1, folders.size)), stored))
                }
                added += r.added
                fetched += r.fetchedCount
                reset = reset || r.uidValidityReset
            }
            store.updateAccountSyncStatus(account.id, SyncStatus.IDLE, now())
            onProgress?.invoke(SyncProgress(1f, stored))
        } catch (e: Exception) {
            if (e !is SyncCancelledException) store.updateAccountSyncStatus(account.id, SyncStatus.ERROR, account.lastSyncAt)
            throw e
        }
        return SyncResult(added, fetched, reset)
    }

    /** Fetch the remote folders and persist them locally (idempotent, cursors kept). */
    suspend fun ensureFolders(account: Account): List<Folder> {
        val remote = provider.listFolders()
        CrashLog.note("dossiers : " + remote.joinToString { "${it.role.key}" })
        throwIfCancelled()
        val previous = store.listFolders(account.id).associateBy { it.remoteFolderId }
        return remote.map { r ->
            val p = previous[r.remoteFolderId]
            Folder(
                id = deterministicId(account.id, r.remoteFolderId), accountId = account.id,
                remoteFolderId = r.remoteFolderId, name = r.name, role = r.role,
                lastUidValidity = p?.lastUidValidity, lastSyncedUid = p?.lastSyncedUid,
            ).also(store::upsertFolder)
        }
    }

    suspend fun syncFolder(account: Account, folder: Folder, report: ((Float) -> Unit)? = null): SyncResult {
        report?.invoke(0f)
        // -1: the first sync found nothing in the window; keep looking at the window.
        val initial = folder.lastSyncedUid == null || folder.lastSyncedUid < 0
        val remoteFolder = RemoteFolder(folder.remoteFolderId, folder.name, folder.role)
        val (uidValidity, uids) = provider.listNewUids(
            remoteFolder, folder.lastSyncedUid, folder.lastUidValidity,
            if (initial) INITIAL_LIMIT else fetchLimit,
            now() - INITIAL_WINDOW_MS,
        )
        throwIfCancelled()
        CrashLog.note("${folder.role.key} : ${uids.size} mail(s) à récupérer${if (initial) " (première synchro)" else ""}")
        val reset = folder.lastUidValidity != null && folder.lastUidValidity != uidValidity
        if (reset) store.deleteMessagesInFolder(folder.id)
        if (uids.isEmpty()) {
            if (initial || reset) store.updateFolderSyncCursor(folder.id, uidValidity, if (reset) -1L else folder.lastSyncedUid ?: -1L)
            report?.invoke(1f)
            return SyncResult(emptyList(), 0, reset)
        }

        // The first sync shows the newest mail first; later ones go oldest first so
        // that the cursor only moves past mail really stored.
        val batches = (if (initial || reset) uids.reversed() else uids).chunked(BATCH_SIZE)
        val known = buildKnownThreadMap(account.id)
        val added = ArrayList<Message>()
        var maxUid = if (reset) -1L else folder.lastSyncedUid ?: -1L
        var done = 0
        for (batch in batches) {
            throwIfCancelled()
            val remotes = provider.fetchByUids(remoteFolder, batch.sorted())
            CrashLog.note("${folder.role.key} : lot de ${remotes.size} reçu (${remotes.sumOf { (it.bodyHtml?.length ?: 0) + it.bodyText.length } / 1024} Ko de texte)")
            for (remote in remotes) {
                val (message, isNew) = persistMessage(account, folder, remote, known)
                // The very first sync brings a month of mail: nothing of it is « new ».
                if (isNew && !initial && !reset) added += message
                stored++
            }
            done += batch.size
            if (!initial && !reset) {
                maxUid = maxOf(maxUid, batch.max())
                store.updateFolderSyncCursor(folder.id, uidValidity, maxUid)
            }
            report?.invoke(done.toFloat() / uids.size)
            onBatchStored?.invoke()
        }
        if (initial || reset) store.updateFolderSyncCursor(folder.id, uidValidity, maxOf(maxUid, uids.max()))
        return SyncResult(added, uids.size, reset)
    }

    /** One page of mail older than what is stored (infinite scroll); 0 = history exhausted. */
    suspend fun loadOlder(account: Account, folder: Folder, limit: Int): Int {
        val oldest = store.getOldestRemoteUid(folder.id) ?: return 0
        val remotes = provider.fetchOlder(RemoteFolder(folder.remoteFolderId, folder.name, folder.role), oldest, limit)
        storeMessages(account, folder, remotes)
        return remotes.size
    }

    /** Store mail fetched outside the regular sync (restored from the trash…). Never notifies. */
    fun storeMessages(account: Account, folder: Folder, remotes: List<RemoteMessage>) {
        val known = buildKnownThreadMap(account.id)
        // Oldest first, so replies thread onto parents fetched in the same page.
        remotes.sortedBy { it.remoteUid }.forEach { persistMessage(account, folder, it, known) }
    }

    private fun persistMessage(account: Account, folder: Folder, remote: RemoteMessage, known: MutableMap<String, String>): Pair<Message, Boolean> {
        throwIfCancelled()
        val threadKey = computeThreadKey(ThreadingInput(remote.messageIdHeader, remote.inReplyTo, remote.referencesHeader, remote.subject), known)
        val threadId = scopedThreadId(account.id, threadKey)
        var result: Pair<Message, Boolean>? = null
        store.sql.transaction {
            if (store.getThread(threadId) == null) {
                store.upsertThread(Thread(threadId, account.id, normalizeSubject(remote.subject), remote.receivedAt, 0, isPinned = false, isArchived = false))
            }
            val html = remote.bodyHtml?.let(::sanitizeHtml)
            val bodyText = if (remote.bodyText.isNotBlank()) remote.bodyText else htmlToText(html ?: "")
            var message = Message(
                id = messageId(account.id, folder.id, remote), accountId = account.id, folderId = folder.id,
                remoteUid = remote.remoteUid, messageIdHeader = remote.messageIdHeader, inReplyTo = remote.inReplyTo,
                referencesHeader = remote.referencesHeader, threadId = threadId, senderName = remote.senderName,
                senderAddress = remote.senderAddress, to = remote.to, cc = remote.cc, subject = remote.subject,
                bodyText = bodyText, bodyHtmlSanitized = html, receivedAt = remote.receivedAt, isRead = remote.isRead,
                isStarred = remote.isStarred, hasAttachments = remote.hasAttachments || remote.attachments.isNotEmpty(),
                syncState = SyncState.SYNCED, category = remote.category,
                listUnsubscribe = remote.listUnsubscribe, listUnsubscribePost = remote.listUnsubscribePost,
            )

            // Our own sent mail coming back from the server replaces the local copy.
            var replaced = false
            if (remote.senderAddress.equals(account.emailAddress, ignoreCase = true)) {
                val placeholders = store.listSentPlaceholders(account.id, account.emailAddress, remote.receivedAt, SENT_ECHO_WINDOW_MS)
                val index = findSentEcho(
                    placeholders.map { EchoCandidate(it.messageIdHeader, it.senderAddress, it.subject, it.bodyText, it.receivedAt) },
                    EchoCandidate(remote.messageIdHeader, remote.senderAddress, remote.subject, bodyText, remote.receivedAt),
                )
                val echo = placeholders.getOrNull(index)
                if (echo != null && echo.id != message.id) {
                    replaced = true
                    store.deleteMessage(echo.id)
                    if (echo.threadId != threadId) store.recomputeThreadAggregates(echo.threadId)
                }
            }

            freeRemoteUid(message)
            val isNew = !replaced && store.getMessage(message.id) == null
            store.upsertMessage(message)
            store.replaceMessageAttachments(message.id, toLocalAttachments(message.id, remote.attachments))
            store.recomputeThreadAggregates(threadId)
            result = message to isNew
        }
        // Make the freshly stored id resolvable for the rest of this batch.
        parseMessageIds(remote.messageIdHeader).forEach { known[it] = threadKey }
        return result!!
    }

    /** A UID names one mail in a folder: another row holding it is a stale copy. */
    private fun freeRemoteUid(message: Message) {
        val uid = message.remoteUid ?: return
        val occupant = store.findMessageByRemoteUid(message.accountId, message.folderId, uid) ?: return
        if (occupant.id == message.id) return
        store.deleteMessage(occupant.id)
        if (occupant.threadId != message.threadId) store.recomputeThreadAggregates(occupant.threadId)
    }

    /** The server Message-ID when present, otherwise the folder + UID pair. */
    private fun messageId(accountId: String, folderId: String, remote: RemoteMessage): String {
        val id = parseMessageIds(remote.messageIdHeader).firstOrNull()
        return if (id != null) localMessageId(accountId, id) else "msg_${deterministicId(accountId, folderId, remote.remoteUid.toString())}"
    }

    private fun buildKnownThreadMap(accountId: String): MutableMap<String, String> {
        val map = HashMap<String, String>()
        for ((header, threadId) in store.threadIdsByMessageIdHeader(accountId)) {
            for (id in parseMessageIds(header)) map[id] = threadKeyOf(threadId)
        }
        return map
    }
}
