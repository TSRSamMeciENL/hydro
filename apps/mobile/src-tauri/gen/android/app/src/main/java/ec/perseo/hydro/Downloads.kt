package ec.perseo.hydro

import android.content.ActivityNotFoundException
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.util.Base64
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import androidx.webkit.JavaScriptReplyProxy
import androidx.webkit.WebMessageCompat
import androidx.webkit.WebViewCompat
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.OutputStream
import java.util.concurrent.Executors

// Download in the app (phase 15, S1). The WebView ignores `blob:` links with `download`, so the UI (ui/src/lib/
// saveFile.ts) fetches the file itself, with the machine's key in its own request, and streams the bytes here as
// JSON messages: {op:"begin", id, name, mime}, {op:"chunk", id, data:<base64>}, {op:"end", id}, {op:"abort", id}.
// Every message but abort is answered {id, ok:true} — end with the saved {name, folder} — or {id, ok:false, error}.
// Once saved (odd/tasks/hydro-floating.md S11), the card's "Abrir" posts {op:"open", name} and "Ver en Descargas"
// {op:"downloads"}: the first opens the saved content URI with whatever app Android has for its type, the second the
// system downloads app. The listener is only injected into pages from the app's own origin, never into a paired hydrod's.
class Downloads(private val context: Context) : WebViewCompat.WebMessageListener {
  private class Pending(val out: OutputStream, val uri: Uri?, val file: File?, val mime: String)
  private class Saved(val uri: Uri, val mime: String)

  // Files are written on one background thread, in message order; `open` and `recent` are only touched there.
  private val io = Executors.newSingleThreadExecutor()
  private val main = Handler(Looper.getMainLooper())
  private val open = HashMap<String, Pending>()
  // What the last downloads saved, by the name the UI was answered with, so "Abrir" finds its content URI.
  private val recent = LinkedHashMap<String, Saved>()

  override fun onPostMessage(view: android.webkit.WebView, message: WebMessageCompat, sourceOrigin: Uri, isMainFrame: Boolean, replyProxy: JavaScriptReplyProxy) {
    if (!isMainFrame) return
    val data = message.data ?: return
    if (io.isShutdown) return
    io.execute {
      val msg = try { JSONObject(data) } catch (_: Exception) { return@execute }
      val id = msg.optString("id")
      if (id.isEmpty()) return@execute
      val reply = try {
        handle(id, msg)
      } catch (e: Exception) {
        discard(id)
        JSONObject().put("ok", false).put("error", "Could not save the file: ${e.message ?: e.javaClass.simpleName}")
      } ?: return@execute
      reply.put("id", id)
      // The reply proxy must be used on the main thread.
      main.post { replyProxy.postMessage(reply.toString()) }
    }
  }

  private fun handle(id: String, msg: JSONObject): JSONObject? {
    val ok = JSONObject().put("ok", true)
    when (msg.optString("op")) {
      "begin" -> {
        if (open.containsKey(id)) error("already started")
        if (open.size >= MAX_OPEN) error("too many downloads at once")
        val name = safeName(msg.optString("name"))
        val mime = mimeOf(name, msg.optString("mime"))
        open[id] = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) beginShared(name, mime) else beginPrivate(name, mime)
      }
      "chunk" -> {
        val pending = open[id] ?: error("not started")
        val data = msg.optString("data")
        if (data.length > MAX_CHUNK_CHARS) error("chunk too large")
        pending.out.write(Base64.decode(data, Base64.DEFAULT))
      }
      "end" -> {
        val pending = open.remove(id) ?: error("not started")
        pending.out.close()
        return finish(pending, ok)
      }
      "abort" -> {
        discard(id)
        return null
      }
      "open" -> openSaved(msg.optString("name"))
      "downloads" -> openDownloads()
      else -> error("unknown op")
    }
    return ok
  }

  // Android 10+: the shared Downloads collection, no permission needed. The entry stays hidden until it is complete;
  // MediaStore picks a free name when this one is taken, so the name to report is read back.
  private fun beginShared(name: String, mime: String): Pending {
    val values = ContentValues().apply {
      put(MediaStore.MediaColumns.DISPLAY_NAME, name)
      put(MediaStore.MediaColumns.MIME_TYPE, mime)
      put(MediaStore.MediaColumns.IS_PENDING, 1)
    }
    val resolver = context.contentResolver
    val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: error("Downloads is not available")
    val out = try {
      resolver.openOutputStream(uri) ?: error("Downloads is not writable")
    } catch (e: Exception) {
      resolver.delete(uri, null, null)
      throw e
    }
    return Pending(out, uri, null, mime)
  }

  // Android 7-9: writing the shared folder needs a storage permission the app does not ask for, so the file goes to
  // the app's own Download folder (Android/data/ec.perseo.hydro/files/Download), under a free name.
  private fun beginPrivate(name: String, mime: String): Pending {
    val dir = context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: error("storage is not available")
    dir.mkdirs()
    val dot = name.lastIndexOf('.').takeIf { it > 0 } ?: name.length
    var file = File(dir, name)
    var n = 1
    while (file.exists()) file = File(dir, "${name.substring(0, dot)} (${n++})${name.substring(dot)}")
    return Pending(FileOutputStream(file), null, file, mime)
  }

  private fun finish(pending: Pending, ok: JSONObject): JSONObject {
    val uri = pending.uri
    if (uri != null) {
      val resolver = context.contentResolver
      resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
      val name = (resolver.query(uri, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
      }) ?: ""
      if (name.isNotEmpty()) remember(name, Saved(uri, pending.mime))
      return ok.put("name", name).put("folder", "Downloads")
    }
    val file = pending.file!!
    // Android 7-9 saves into the app's own Download folder; FileProvider (AndroidManifest.xml, file_paths.xml) gives
    // the content URI another app can read with the grant of the ACTION_VIEW below.
    try {
      remember(file.name, Saved(FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file), pending.mime))
    } catch (_: Exception) {
      // No provider for this path: the file is saved, only "Abrir" is unavailable.
    }
    return ok.put("name", file.name).put("folder", "Android/data/${context.packageName}/files/${Environment.DIRECTORY_DOWNLOADS}")
  }

  /** Keeps the last saved files' content URIs, bounded: "Abrir" only ever follows the card's own download. */
  private fun remember(name: String, saved: Saved) {
    recent[name] = saved
    while (recent.size > MAX_RECENT) recent.remove(recent.keys.first())
  }

  /** Opens a saved file with the app Android has for its type (ACTION_VIEW on its content URI). */
  private fun openSaved(name: String) {
    val saved = recent[name] ?: error("the saved file is no longer available")
    val intent = Intent(Intent.ACTION_VIEW)
      .setDataAndType(saved.uri, saved.mime)
      .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    try {
      context.startActivity(intent)
    } catch (_: ActivityNotFoundException) {
      error("no app can open this file")
    }
  }

  /** Opens the system downloads app (DownloadManager's own UI), where the saved file is listed. */
  private fun openDownloads() {
    val intent = Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    try {
      context.startActivity(intent)
    } catch (_: ActivityNotFoundException) {
      // A device without the downloads UI: there is nowhere to go, and the file is still saved.
    }
  }

  private fun discard(id: String) {
    val pending = open.remove(id) ?: return
    try { pending.out.close() } catch (_: Exception) {}
    pending.uri?.let { try { context.contentResolver.delete(it, null, null) } catch (_: Exception) {} }
    pending.file?.delete()
  }

  /** Drops unfinished downloads; called when the activity goes away. */
  fun close() {
    io.execute { open.keys.toList().forEach(::discard) }
    io.shutdown()
  }

  private companion object {
    const val MAX_OPEN = 4
    // Enough for the card's own download and a few more; only names this app saved are openable.
    const val MAX_RECENT = 8
    // A 512 KiB chunk is ~700 K base64 characters; anything far larger is not from the UI.
    const val MAX_CHUNK_CHARS = 2 * 1024 * 1024

    /** The base name only, without characters Android's file systems reject. */
    fun safeName(raw: String): String {
      val base = raw.substringAfterLast('/').substringAfterLast('\\')
      val clean = base.filter { it >= ' ' && it !in "\"*:<>?|" }.trim().take(200)
      return if (clean.isEmpty() || clean.all { it == '.' }) "download" else clean
    }

    // MediaStore renames a file whose extension does not match its MIME type, so the type follows the name.
    fun mimeOf(name: String, given: String): String {
      val ext = name.substringAfterLast('.', "").lowercase()
      if (ext.isEmpty()) return given.substringBefore(';').trim().ifEmpty { "application/octet-stream" }
      return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
    }
  }
}
