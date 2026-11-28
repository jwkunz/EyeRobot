# Install on Android

EyeRobot for Android needs:

- **Android 11 or newer**;
- a 64-bit (arm64) phone or tablet, which covers most devices sold in recent
  years.

It has been tested on a Samsung Galaxy S21 with Android 15.

## Install

EyeRobot is not on Google Play. You install the app file (**APK**) yourself.
Do this on the phone:

1. In the browser, open the
   **[latest release](https://github.com/jwkunz/EyeRobot/releases/latest)**. No
   account is needed.
2. Under **Assets**, tap `eyerobot-v…-android-arm64.apk` to download it.
3. Open the downloaded file, from the browser's notification or your file
   manager (**My Files** on Samsung phones, under *Downloads*).
4. The first time, Android asks you to allow installs from that app. Allow it, go
   back, and tap **Install**.

No developer mode or cable is needed.

## Updating

Download the newer APK and install it over the old one. Your saved pictures are
not touched. Releases are all signed with the same key, so updates install in
place. An APK you build yourself is signed with your own key; Android then asks
you to uninstall first.

## Permissions

EyeRobot asks for **no network access**: it cannot send anything anywhere. You
choose each picture through Android's own picker, or share it to EyeRobot, so the
app sees only what you hand it. Replacing an original asks for your permission
each time.

To finish long jobs while you do something else, it runs a *foreground service*
and keeps the processor awake until the job ends. Android asks whether it may
show **notifications**, for progress; you can refuse.
