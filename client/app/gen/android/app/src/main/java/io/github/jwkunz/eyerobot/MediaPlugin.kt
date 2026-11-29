package io.github.jwkunz.eyerobot

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ContentUris
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.webkit.WebView
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import androidx.lifecycle.Lifecycle
import app.tauri.Logger
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import kotlin.concurrent.thread

@InvokeArg
class TargetArgs {
  lateinit var uri: String
}

@InvokeArg
class ReplaceArgs {
  lateinit var uri: String
  lateinit var result: String
  lateinit var original: String
}

@InvokeArg
class ConvertArgs {
  lateinit var input: String
  lateinit var output: String
}

/** The most pixels a picture may have, as in the engine. */
private const val MAX_PIXELS = 100_000_000L

@InvokeArg
class ProgressArgs {
  var text: String = ""
  var done: Int = 0
  var total: Int = 0
}

@InvokeArg
class EndArgs {
  /** How the job ended; nothing if the user stopped it. */
  var summary: String? = null
}

@InvokeArg
class ShareArgs {
  lateinit var file: String
  lateinit var mime: String
}

/**
 * What only Android can do with pictures: receive them from other apps' Share
 * menu, share results, and replace a picture in the media library with the
 * user's permission.
 */
@TauriPlugin
class MediaPlugin(private val activity: Activity) : Plugin(activity) {
  private var requests = 0
  private var page: WebView? = null
  /** Pictures shared to the app that it has not collected yet. */
  private val shared = mutableListOf<Uri>()

  override fun load(webView: WebView) {
    page = webView
  }

  /** A share that arrives while the app is already open. */
  override fun onNewIntent(intent: Intent) {
    val found = pictures(intent)
    if (found.isEmpty()) return
    synchronized(shared) {
      shared.clear()
      shared.addAll(found)
    }
    activity.runOnUiThread {
      page?.evaluateJavascript("window.dispatchEvent(new Event('eyerobot-shared'))", null)
    }
  }

  /**
   * The pictures an intent hands over. Only other apps' content addresses count:
   * a file path, or this app's own provider, could name the app's private files.
   */
  @Suppress("DEPRECATION")
  private fun pictures(intent: Intent): List<Uri> {
    val old = Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU
    val streams: List<Uri> = when (intent.action) {
      Intent.ACTION_SEND -> listOfNotNull(
        if (old) intent.getParcelableExtra(Intent.EXTRA_STREAM)
        else intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
      )
      Intent.ACTION_SEND_MULTIPLE ->
        (if (old) intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)
        else intent.getParcelableArrayListExtra(Intent.EXTRA_STREAM, Uri::class.java))
          .orEmpty()
      else -> emptyList()
    }
    return streams.filter {
      it.scheme == "content" && it.authority?.startsWith(activity.packageName) != true
    }
  }

  /**
   * Decodes a HEIC picture with the system's decoder, the right way up and in
   * the standard sRGB colors, and writes it as PNG.
   */
  @Command
  fun convert(invoke: Invoke) {
    val args = invoke.parseArgs(ConvertArgs::class.java)
    thread {
      try {
        val source = ImageDecoder.createSource(File(args.input))
        val bitmap = ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
          val pixels = info.size.width.toLong() * info.size.height
          require(pixels <= MAX_PIXELS) {
            "the picture is larger than ${MAX_PIXELS / 1_000_000} megapixels"
          }
          // Ordinary memory, which can be read back to save it.
          decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
          decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
        }
        File(args.output).outputStream().use {
          check(bitmap.compress(Bitmap.CompressFormat.PNG, 100, it)) { "it could not be copied" }
        }
        bitmap.recycle()
        invoke.resolve(JSObject())
      } catch (e: Throwable) {
        // Also running out of memory.
        invoke.reject("that HEIC picture could not be read: ${e.message}")
      }
    }
  }

  /** Back in sight, so a "finished" notification has done its work. */
  override fun onResume(activity: AppCompatActivity) {
    JobService.dismiss(activity)
  }

  /** A job begins, or reports how far it has got. */
  @Command
  fun working(invoke: Invoke) {
    val args = invoke.parseArgs(ProgressArgs::class.java)
    activity.runOnUiThread {
      JobService.latest = args.text
      JobService.done = args.done
      JobService.total = args.total
      if (JobService.active) {
        JobService.update(activity)
      } else {
        start()
      }
      invoke.resolve(JSObject())
    }
  }

  private fun start() {
    // Kept on while in sight, as a sleeping screen slows the work.
    activity.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
      ContextCompat.checkSelfPermission(activity, Manifest.permission.POST_NOTIFICATIONS) !=
      PackageManager.PERMISSION_GRANTED
    ) {
      // Refusing only hides the notification; the job runs either way.
      ActivityCompat.requestPermissions(
        activity, arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1
      )
    }
    try {
      ContextCompat.startForegroundService(activity, Intent(activity, JobService::class.java))
      JobService.active = true
    } catch (e: Exception) {
      // Android may refuse, when the app is already out of sight. The job still
      // runs, as it did before there was a service.
      Logger.error("EyeRobot could not start its service: ${e.message}")
    }
  }

  /** The job has ended. */
  @Command
  fun idle(invoke: Invoke) {
    val args = invoke.parseArgs(EndArgs::class.java)
    activity.runOnUiThread {
      activity.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      if (JobService.active) {
        JobService.active = false
        try {
          // Sent as a start, so that it arrives after the one that began the job.
          activity.startService(
            Intent(activity, JobService::class.java).setAction(JobService.STOP)
          )
        } catch (e: Exception) {
          activity.stopService(Intent(activity, JobService::class.java))
        }
      }
      val visible = (activity as ComponentActivity)
        .lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)
      val summary = args.summary
      if (summary != null && !visible) JobService.announce(activity, summary)
      invoke.resolve(JSObject())
    }
  }

  /** Hands over what was shared, once. */
  @Command
  fun incoming(invoke: Invoke) {
    activity.runOnUiThread {
      // The intent that started the app. Reopening from the recent apps list
      // delivers it again, which must not count.
      val start = activity.intent
      val again = start.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0
      val first = if (again) emptyList() else pictures(start)
      if (first.isNotEmpty()) activity.intent = Intent(Intent.ACTION_MAIN)
      val uris = synchronized(shared) {
        shared.addAll(0, first)
        shared.map { it.toString() }.also { shared.clear() }
      }
      val answer = JSObject()
      answer.put("uris", JSArray(uris))
      invoke.resolve(answer)
    }
  }

  /** The file name behind a content address, if its provider tells. */
  @Command
  fun name(invoke: Invoke) {
    val args = invoke.parseArgs(TargetArgs::class.java)
    val answer = JSObject()
    try {
      activity.contentResolver.query(
        Uri.parse(args.uri), arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null
      )?.use { rows ->
        if (rows.moveToFirst()) rows.getString(0)?.let { answer.put("name", it) }
      }
    } catch (e: Exception) {
      // A name is a nicety; the app makes one up without it.
    }
    invoke.resolve(answer)
  }

  /** Offers a file from the app's cache to other apps. */
  @Command
  fun share(invoke: Invoke) {
    val args = invoke.parseArgs(ShareArgs::class.java)
    try {
      val uri = FileProvider.getUriForFile(
        activity, "${activity.packageName}.fileprovider", File(args.file)
      )
      val send = Intent(Intent.ACTION_SEND)
        .setType(args.mime)
        .putExtra(Intent.EXTRA_STREAM, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      // Lets the share sheet show the picture.
      send.clipData = ClipData.newUri(activity.contentResolver, "EyeRobot", uri)
      val chooser = Intent.createChooser(send, "Share picture")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      activity.runOnUiThread {
        try {
          activity.startActivity(chooser)
          invoke.resolve(JSObject())
        } catch (e: Exception) {
          invoke.reject("could not share: ${e.message}")
        }
      }
    } catch (e: Exception) {
      invoke.reject("could not share: ${e.message}")
    }
  }

  @Command
  fun check(invoke: Invoke) {
    val args = invoke.parseArgs(TargetArgs::class.java)
    val answer = JSObject()
    problem(Uri.parse(args.uri))?.let { answer.put("problem", it) }
    invoke.resolve(answer)
  }

  private fun problem(picked: Uri): String? =
    if (libraryEntry(picked) == null) "this picture is not stored in the phone's gallery" else null

  /**
   * The media library entry behind an address from the photo picker or the file
   * picker. Cloud pictures have none.
   */
  private fun libraryEntry(picked: Uri): Uri? {
    val id: Long? = when (picked.authority) {
      "media" -> when {
        picked.pathSegments.contains("com.android.providers.media.photopicker") ->
          picked.lastPathSegment?.toLongOrNull()
        picked.pathSegments.firstOrNull() == "external" &&
          picked.pathSegments.contains("images") -> picked.lastPathSegment?.toLongOrNull()
        else -> null
      }
      "com.android.providers.media.documents" ->
        picked.lastPathSegment?.takeIf { it.startsWith("image:") }
          ?.removePrefix("image:")?.toLongOrNull()
      else -> null
    }
    return id?.let { ContentUris.withAppendedId(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, it) }
  }

  @Command
  fun replace(invoke: Invoke) {
    val args = invoke.parseArgs(ReplaceArgs::class.java)
    val picked = Uri.parse(args.uri)
    val entry = libraryEntry(picked)
    if (entry == null) {
      invoke.reject(problem(picked) ?: "this picture cannot be replaced")
      return
    }
    activity.runOnUiThread {
      try {
        val permission = MediaStore.createWriteRequest(activity.contentResolver, listOf(entry))
        val registry = (activity as ComponentActivity).activityResultRegistry
        var launcher: ActivityResultLauncher<IntentSenderRequest>? = null
        requests += 1
        launcher = registry.register(
          "eyerobot-replace-$requests",
          ActivityResultContracts.StartIntentSenderForResult()
        ) { answer ->
          launcher?.unregister()
          if (answer.resultCode != Activity.RESULT_OK) {
            invoke.reject("not allowed, so the original was not changed")
          } else {
            thread { write(invoke, entry, File(args.result), File(args.original)) }
          }
        }
        launcher.launch(IntentSenderRequest.Builder(permission.intentSender).build())
      } catch (e: Exception) {
        invoke.reject("the original was not changed: ${e.message}")
      }
    }
  }

  private fun write(invoke: Invoke, entry: Uri, result: File, original: File) {
    val resolver = activity.contentResolver
    fun read() = resolver.openInputStream(entry)?.use { it.readBytes() }
    fun put(bytes: ByteArray) {
      resolver.openOutputStream(entry, "wt")?.use { it.write(bytes) }
        ?: throw IllegalStateException("could not open the picture")
    }
    try {
      val before = read() ?: throw IllegalStateException("could not read the picture")
      // Never write over a different picture than the one that was chosen.
      if (!samePicture(before, original.readBytes())) {
        invoke.reject("could not confirm this is the chosen picture, so nothing was changed")
        return
      }
      val after = result.readBytes()
      try {
        put(after)
        check(read()?.contentEquals(after) == true) { "the new picture did not arrive intact" }
      } catch (e: Exception) {
        put(before)
        throw e
      }
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("the original could not be replaced: ${e.message}")
    }
  }

  /**
   * Equal, except that Android may have blanked out the location in one of the
   * two copies, which changes a few bytes to zero without changing the length.
   */
  private fun samePicture(a: ByteArray, b: ByteArray): Boolean {
    if (a.size != b.size) return false
    var blanked = 0
    for (i in a.indices) {
      if (a[i] != b[i]) {
        if (a[i] != 0.toByte() && b[i] != 0.toByte()) return false
        blanked += 1
      }
    }
    return blanked <= 4096
  }
}
