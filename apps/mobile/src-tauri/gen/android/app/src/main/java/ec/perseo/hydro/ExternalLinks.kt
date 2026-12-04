package ec.perseo.hydro

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.webkit.WebView
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat

// A link that leaves Hydro (odd/tasks/updates.md S7, L13; odd/tasks/hydro-floating.md S12). Android's WebView has no
// multiple windows and this app has no new-window handler, so a `target="_blank"` link — a release page, the new APK —
// navigated Hydro's own view to GitHub's login page or its 404 and never left the app. The UI
// (ui/src/lib/externalLinks.ts) posts the URL here instead, one URL string per message, and it opens as a plain
// ACTION_VIEW https page: Android hands it to the app that handles github.com (the GitHub app, when installed and
// verified) and to the default browser otherwise, without asking. Nothing is downloaded or opened inside Hydro.
// Like hydroFiles, the listener is only injected into pages from the app's own origin, never into a paired hydrod's.
class ExternalLinks(private val activity: Activity) : WebViewCompat.WebMessageListener {
  override fun onPostMessage(view: WebView, message: WebMessageCompat, sourceOrigin: Uri, isMainFrame: Boolean, replyProxy: JavaScriptReplyProxy) {
    if (!isMainFrame) return
    val url = message.data?.trim() ?: return
    // Only a real https page: a `javascript:` or `http:` URL, one without a host or one carrying credentials
    // (`https://user:pass@host`) is not opened.
    val uri = Uri.parse(url)
    if (uri.scheme != "https" || uri.host.isNullOrEmpty() || uri.userInfo != null) return
    val intent = Intent(Intent.ACTION_VIEW, uri)
      .addCategory(Intent.CATEGORY_BROWSABLE)
      .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    try {
      activity.startActivity(intent)
    } catch (_: ActivityNotFoundException) {
      // No app can open a web page (no browser): the link simply does not open, like any other failed intent.
    }
  }
}
