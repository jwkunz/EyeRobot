# Install on Android

EyeRobot for Android needs:

- a 64-bit (arm64) phone or tablet;
- **Android 11 or newer** recommended. It installs on Android 10, but saving
  pictures there is untested and may fail, and *Replace original* is not
  available.

It has been tested on a Samsung Galaxy S21 with Android 15.

## Download

EyeRobot is not on Google Play. You install the app file (**APK**) yourself.
There are no numbered releases yet, so download the latest automatic build, which
requires a GitHub sign-in. You can do this in the phone's browser.

1. Open the [list of builds](https://github.com/jwkunz/EyeRobot/actions/workflows/ci.yml?query=branch%3Amain+is%3Asuccess).
2. Click the newest one with a green tick.
3. Under **Artifacts** at the bottom, download **app-android-arm64**. It arrives
   as a `.zip` file.

## Install

1. Open your file manager (**My Files** on Samsung phones) and find the download.
2. Tap the `.zip` file and extract it.
3. Tap **eyerobot-android-arm64.apk**.
4. The first time, Android asks you to allow installs from this source. Allow it
   for your file manager, go back, and tap **Install**.

No developer mode or cable is needed.

## Updating

Install the newer APK over the old one. Your saved pictures are not touched.
Builds from this project are signed with the same key, so updates install in
place. An APK you build yourself is signed with your own key; Android then asks
you to uninstall first.

## Permissions

EyeRobot asks for **no network access**: it cannot send anything anywhere. You
choose each picture through Android's own picker, so the app sees only what you
pick. Replacing an original asks for your permission each time.
