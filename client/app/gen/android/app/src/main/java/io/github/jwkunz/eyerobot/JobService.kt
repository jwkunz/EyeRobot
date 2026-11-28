package io.github.jwkunz.eyerobot

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat

/**
 * Keeps the app working while it is out of sight (requirement F-7). The work
 * itself runs in the app's process; this service tells Android that it matters,
 * shows how far it has got, and keeps the processor awake.
 */
class JobService : Service() {
  private var wake: PowerManager.WakeLock? = null

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    // Every start must show the notification, also one that only asks to stop:
    // Android insists once a start in the foreground has been requested.
    val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.VANILLA_ICE_CREAM) {
      ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING
    } else {
      ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
    }
    startForeground(RUNNING, running(this, latest, done, total), type)
    if (intent?.action == STOP) {
      finish()
    } else if (wake == null) {
      val power = getSystemService(PowerManager::class.java)
      wake = power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "eyerobot:job").apply {
        setReferenceCounted(false)
        acquire(LIMIT_MS)
      }
    }
    return START_NOT_STICKY
  }

  /** Android 15 allows this kind of work about six hours a day. */
  override fun onTimeout(startId: Int, fgsType: Int) = finish()

  /** Swiping the app away ends it, and the job with it. */
  override fun onTaskRemoved(rootIntent: Intent?) = finish()

  override fun onDestroy() {
    release()
    super.onDestroy()
  }

  private fun release() {
    wake?.let { if (it.isHeld) it.release() }
    wake = null
  }

  private fun finish() {
    release()
    stopForeground(STOP_FOREGROUND_REMOVE)
    stopSelf()
  }

  companion object {
    const val STOP = "io.github.jwkunz.eyerobot.STOP_JOB"
    private const val RUNNING = 1
    private const val FINISHED = 2
    private const val LIMIT_MS = 6 * 60 * 60 * 1000L

    // What the notification says. Only touched on the main thread.
    var latest = ""
    var done = 0
    var total = 0
    var active = false

    private fun manager(context: Context) =
      context.getSystemService(NotificationManager::class.java)

    private fun channels(context: Context) {
      val progress = NotificationChannel(
        "progress", "Progress", NotificationManager.IMPORTANCE_LOW
      )
      val finished = NotificationChannel(
        "finished", "Finished jobs", NotificationManager.IMPORTANCE_DEFAULT
      )
      manager(context).createNotificationChannels(listOf(progress, finished))
    }

    /** Opens the app. */
    private fun open(context: Context): PendingIntent = PendingIntent.getActivity(
      context,
      0,
      Intent(context, MainActivity::class.java)
        .setAction(Intent.ACTION_MAIN)
        .addCategory(Intent.CATEGORY_LAUNCHER)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
      PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
    )

    private fun running(context: Context, text: String, done: Int, total: Int): Notification {
      channels(context)
      return NotificationCompat.Builder(context, "progress")
        .setSmallIcon(R.drawable.ic_stat_eyerobot)
        .setContentTitle("EyeRobot is working")
        .setContentText(text)
        .setProgress(total, done, total == 0)
        .setContentIntent(open(context))
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .build()
    }

    /** Redraws the notification of the job in progress. */
    fun update(context: Context) {
      if (active) manager(context).notify(RUNNING, running(context, latest, done, total))
    }

    /** Says how a job ended, for someone who is not looking. */
    fun announce(context: Context, text: String) {
      channels(context)
      val notice = NotificationCompat.Builder(context, "finished")
        .setSmallIcon(R.drawable.ic_stat_eyerobot)
        .setContentTitle("EyeRobot")
        .setContentText(text)
        .setStyle(NotificationCompat.BigTextStyle().bigText(text))
        .setContentIntent(open(context))
        .setAutoCancel(true)
        .build()
      manager(context).notify(FINISHED, notice)
    }

    fun dismiss(context: Context) = manager(context).cancel(FINISHED)
  }
}
