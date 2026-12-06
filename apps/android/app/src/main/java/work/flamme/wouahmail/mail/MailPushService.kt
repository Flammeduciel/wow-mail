package work.flamme.wouahmail.mail

import android.app.Service
import android.content.Intent
import android.os.IBinder

class MailPushService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null
}
