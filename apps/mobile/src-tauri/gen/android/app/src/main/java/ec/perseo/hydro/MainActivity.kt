package ec.perseo.hydro

import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Intent
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature

class MainActivity : TauriActivity() {
  private var downloads: Downloads? = null
  // A notification tap's ids reach the page through this bridge (PushClicks.kt), also when the tap launched the app.
  private val pushClicks = PushClicks()

  override fun onCreate(savedInstanceState: Bundle?) {
    // Light status and navigation icons over the UI's dark surface, whatever the system theme.
    enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
    super.onCreate(savedInstanceState)
    // Only the launch that started this activity offers its click: an activity recreated for a configuration change
    // (its state is restored) is handed the same launch intent again and must not reopen the console, nor replay it
    // after the user has navigated elsewhere. A tap that arrives while the app runs goes through `onNewIntent`.
    if (savedInstanceState == null) pushClicks.offer(intent)
    window.decorView.setBackgroundColor(SURFACE)
    fitWebView()
    createAgentsChannel()
  }

  // The UI is an app, not a page: no stretch or glow when a drag reaches an edge (it looked like the page scrolling).
  override fun onWebViewCreate(webView: WebView) {
    webView.overScrollMode = View.OVER_SCROLL_NEVER
    addDownloads(webView)
    addExternalLinks(webView)
    addPushClicks(webView)
  }

  // `window.hydroPushClick` opens the console a notification was about. The launch intent was read once in onCreate,
  // so a WebView created later (a reload) must not open that console again.
  private fun addPushClicks(webView: WebView) {
    if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
    WebViewCompat.addWebMessageListener(webView, PushClicks.NAME, setOf(APP_ORIGIN), pushClicks)
  }

  // A tap while the app is in the background reaches the existing activity here (singleTask in AndroidManifest.xml).
  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    pushClicks.offer(intent)
  }

  // `window.hydroFiles` saves downloads into Downloads (Downloads.kt). Only the bundled UI's origin gets it: a page
  // from a paired hydrod never can. Without WebMessageListener (very old WebViews) the UI keeps its plain link.
  private fun addDownloads(webView: WebView) {
    if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
    val bridge = Downloads(applicationContext)
    WebViewCompat.addWebMessageListener(webView, "hydroFiles", setOf(APP_ORIGIN), bridge)
    downloads?.close()
    downloads = bridge
  }

  override fun onDestroy() {
    downloads?.close()
    downloads = null
    super.onDestroy()
  }

  // `window.hydroOpen` opens a link that leaves Hydro in the system browser (ExternalLinks.kt), the same origin rule as
  // hydroFiles: only the bundled UI gets it, never a page from a paired hydrod. Without WebMessageListener (very old
  // WebViews) there is no bridge and the UI installs nothing, so a link keeps navigating in place as before.
  private fun addExternalLinks(webView: WebView) {
    if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
    WebViewCompat.addWebMessageListener(webView, "hydroOpen", setOf(APP_ORIGIN), ExternalLinks(this))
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
    // tauri.conf.json: useHttpsScheme false.
    const val APP_ORIGIN = "http://tauri.localhost"
  }
}
