package work.flamme.wouahmail

import android.app.Application

class WouahApp : Application() {
    override fun onCreate() {
        super.onCreate()
        instance = this
    }

    companion object {
        lateinit var instance: WouahApp
            private set
    }
}
