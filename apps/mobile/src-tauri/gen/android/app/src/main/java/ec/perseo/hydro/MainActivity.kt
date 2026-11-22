package ec.perseo.hydro

import android.app.NotificationChannel
import android.app.NotificationManager
import android.os.Build
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    createAgentsChannel()
  }

  // hydrod's pushes (an agent waiting or finished) land on this channel, the FCM default in AndroidManifest.xml.
  // It must exist before the first push arrives with the app closed, so it is created on every start (a no-op once
  // it exists; the user's later changes to it are kept).
  private fun createAgentsChannel() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val channel = NotificationChannel(
      getString(R.string.agents_channel_id),
      getString(R.string.agents_channel_name),
      NotificationManager.IMPORTANCE_HIGH
    )
    channel.description = getString(R.string.agents_channel_description)
    getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
  }
}
