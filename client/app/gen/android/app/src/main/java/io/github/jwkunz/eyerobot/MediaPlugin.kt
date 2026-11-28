package io.github.jwkunz.eyerobot

import android.app.Activity
import android.content.ContentUris
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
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

/** Replaces a picture in the media library, with the user's permission. */
@TauriPlugin
class MediaPlugin(private val activity: Activity) : Plugin(activity) {
  private var requests = 0

  @Command
  fun check(invoke: Invoke) {
    val args = invoke.parseArgs(TargetArgs::class.java)
    val answer = JSObject()
    problem(Uri.parse(args.uri))?.let { answer.put("problem", it) }
    invoke.resolve(answer)
  }

  private fun problem(picked: Uri): String? = when {
    Build.VERSION.SDK_INT < Build.VERSION_CODES.R -> "this needs Android 11 or newer"
    libraryEntry(picked) == null -> "this picture is not stored in the phone's gallery"
    else -> null
  }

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
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R || entry == null) {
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
