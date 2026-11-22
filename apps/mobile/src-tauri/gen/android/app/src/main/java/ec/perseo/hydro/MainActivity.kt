package ec.perseo.hydro

import android.app.NotificationChannel
import android.app.NotificationManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // Light status and navigation icons over the UI's dark surface, whatever the system theme.
    enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
    super.onCreate(savedInstanceState)
    window.decorView.setBackgroundColor(SURFACE)
    fitWebView()
    createAgentsChannel()
  }

  // The UI is an app, not a page: no stretch or glow when a drag reaches an edge (it looked like the page scrolling).
  override fun onWebViewCreate(webView: WebView) {
    webView.overScrollMode = View.OVER_SCROLL_NEVER
  }

  // Edge to edge (enforced from Android 15) the soft keyboard no longer resizes the window, so it covered the line
  // being typed. The WebView is kept inside the status bar, the display cutout, the gesture bar and the keyboard
  // instead: the page is as tall as what is visible and follows the keyboard (the UI's visualViewport handling).
  private fun fitWebView() {
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val types = WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      val around = insets.getInsets(types)
      view.setPadding(around.left, around.top, around.right, around.bottom)
      WindowInsetsCompat.CONSUMED
    }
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

  private companion object {
    // The UI's --surface (ui/src/app.css), behind the bars.
    const val SURFACE = 0xFF111418.toInt()
  }
}
