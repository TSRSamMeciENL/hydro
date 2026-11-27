package ec.perseo.hydro

import android.content.Intent
import android.net.Uri
import android.webkit.WebView
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import org.json.JSONObject

// A notification tap that opens its console (odd/tasks/prs-and-notifications.md S2, S6). With the app in the
// background or closed, FCM shows the push's `notification` itself and its tap launches this activity with the push
// `data` as intent extras (`console_id`, `space_id`, `device_id`), still carrying FCM's own `google.message_id`/`from`;
// with the app open, the notification it showed keeps the same data in the notifications plugin's own notification
// object. Either way the ids are read here, straight from the intent, and handed to the page: a cold start, a
// background tap and a foreground tap all take this one path, whatever the plugin's click bookkeeping comes to. An
// intent with neither marker (a plain launcher intent, or another app's explicit start with a `console_id` extra) is
// ignored, and nothing else is read from the intent and nothing leaves the app.
//
// The page posts {"ready": true} once it is listening (Android only hands out the reply proxy when the page posts), and
// a tap that launched the app waits here until then. Like hydroFiles and hydroOpen, the listener is only injected into
// pages from the app's own origin, never into a paired hydrod's pages.
class PushClicks : WebViewCompat.WebMessageListener {
  private var reply: JavaScriptReplyProxy? = null
  private var pending: String? = null

  /** Hands the tap `intent` carried to the page, or keeps it until the page is listening; an ordinary start is ignored. */
  fun offer(intent: Intent?) {
    val target = target(intent) ?: return
    val reply = reply
    if (reply == null) pending = target else reply.postMessage(target)
  }

  override fun onPostMessage(view: WebView, message: WebMessageCompat, sourceOrigin: Uri, isMainFrame: Boolean, replyProxy: JavaScriptReplyProxy) {
    if (!isMainFrame || sourceOrigin.toString() != ORIGIN) return
    reply = replyProxy
    val waiting = pending ?: return
    pending = null
    replyProxy.postMessage(waiting)
  }

  /** `{console_id, space_id, device_id}` from the intent's extras, or null when it carried none (a plain launch). */
  private fun target(intent: Intent?): String? {
    val extras = intent?.extras ?: return null
    // The notification the app showed itself: the plugin keeps the command it was given, and the push data in `extra`.
    val own = runCatching { extras.getString(LOCAL_NOTIFICATION) }.getOrNull()
    // Only a notification's tap may open a console. FCM's notification launches the app with the push bundle, which
    // names its message (`google.message_id`) and its sender (`from`); the app's own notification carries the plugin's
    // object above. An ordinary launcher intent, or one another app sends with a `console_id` extra and neither
    // marker, is ignored: this activity is exported, and its extras alone are not trusted. A caller can add either
    // marker too (extras are not authenticated); the console it names must still belong to a machine paired on this
    // phone, which is what `clickTarget` checks before anything opens.
    if (own == null && !extras.containsKey(FCM_MESSAGE_ID) && !extras.containsKey(FCM_FROM)) return null
    val local = own?.let { raw -> runCatching { JSONObject(raw).optJSONObject("extra") }.getOrNull() }
    val data = JSONObject()
    for ((name, camel) in FIELDS) {
      val value = runCatching { extras.getString(name) ?: extras.getString(camel) }.getOrNull()
        ?: local?.optString(name)?.takeIf { it.isNotBlank() }
      val text = value?.trim() ?: continue
      if (text.length > MAX) continue
      data.put(name, text)
    }
    return if (data.has("console_id") && data.has("device_id")) data.toString() else null
  }

  companion object {
    /** The WebView object name the page finds, and the only origin it is injected into. */
    const val NAME = "hydroPushClick"
    const val ORIGIN = "http://tauri.localhost"

    /** The notifications plugin's key for the notification an intent came from (its own spelling). */
    private const val LOCAL_NOTIFICATION = "LocalNotficationObject"

    /** FCM puts these in the bundle it shows a notification from, and keeps them in the intent its tap launches. */
    private const val FCM_MESSAGE_ID = "google.message_id"
    private const val FCM_FROM = "from"

    /** An id longer than this is not one hydrod sent. */
    private const val MAX = 128

    /** The push data field, and the same field as an intent extra written in camelCase. */
    private val FIELDS = listOf("console_id" to "consoleId", "space_id" to "spaceId", "device_id" to "deviceId")
  }
}
