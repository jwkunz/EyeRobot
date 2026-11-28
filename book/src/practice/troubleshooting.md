# Troubleshooting and limits

## It is very slow

- Use **Fast general** or **Anime, fastest**.
- **Crop first**: time is proportional to the input's pixels.
- On a phone, long jobs heat the device, which slows it down. Plug it in and let
  it cool.
- Close other heavy programs.

## "The result would be … megapixels"

No step may make more than 300 megapixels. Choose 2×, crop first, or **Decimate**.
Pictures over 100 megapixels cannot be enhanced at all.

## The graphics chip is not used

EyeRobot picks the faster processor for each model, and that is often the CPU. If
a run on the graphics chip once failed to finish (a driver crash, or the app being
closed mid-run), EyeRobot stops using it. To let it try again:

- **Command line:** run once with `--device gpu`.
- **Desktop app:** delete
  `~/.local/share/io.github.jwkunz.eyerobot/devices.json`.
- **Android:** clear the app's storage in Settings → Apps → EyeRobot. Saved
  pictures are not affected.

## A picture will not open

- Only PNG, JPEG and WebP are supported. On many phones the camera can save HEIC;
  switch the camera's picture format to JPEG, or export a JPEG copy.
- The file may be damaged. Try opening it elsewhere.

## The result looks wrong

- **Waxy skin or smooth surfaces:** lower **Denoise**, or try another model.
- **Invented or garbled text:** expected when the input is too small to read. See
  [the theory](../theory/problem.md).
- **Twisted straight lines or odd textures:** a known limitation of the models.
- **Flat, outlined look on a photo:** you are using an anime model.

## Android will not install the app

- Check that the phone runs Android 11 or newer.
- If tapping the download does nothing, open it from your file manager, and allow
  installs from that app when asked.
- "App not installed" over an earlier copy usually means it was signed with a
  different key. Uninstall the old one (your saved pictures remain).

## Not yet available

Video, drag and drop, "Open with", sharing to or from other apps, batch work in
the app's window, HEIC, and keeping a job running reliably in the background.

## Privacy

EyeRobot makes no network connections, and the Android app does not request
network access. Location data is removed from every result. Your originals are
changed only by **Replace original**.

## Report a problem

[Open an issue](https://github.com/jwkunz/EyeRobot/issues) with your device, what
you did, and the exact message. Do not attach private photos.
