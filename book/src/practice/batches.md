# Many pictures at once

To enhance a set of pictures with the same settings, choose them together:

- **Several pictures:** select as many as you like.
- **A folder** (desktop only): every picture directly inside it. Files that
  EyeRobot made, with `-eyerobot-` in their names, are left out, so a folder can
  be run again.
- **Drag and drop** (desktop only): drop pictures or folders on the window.
- **Share** (Android): select pictures in another app and share them to EyeRobot.

Pick the model, size and denoise strength, then tap **Enhance and save all**.

## What happens

Pictures are done one after another. The list shows where each one stands.

- Each result is **saved as soon as it finishes**, to `Pictures/EyeRobot`, in the
  format of its original (PNG if the result is too large for it). Nothing is
  overwritten.
- A picture that cannot be done, such as a damaged file, is marked **Failed**
  with the reason. The rest carry on.
- **Cancel** stops the whole batch. Results saved before then are kept.

The adjustment tools, quick preview, repeat and replacing work on one picture at
a time; choose a single picture to use them.

On Android a batch carries on if you leave the app, and a notification reports
progress. Android allows an app about six hours of such background work a day.

A batch takes the sum of its pictures' times, so try the settings on one with
[Quick preview](first-enhancement.md#2-try-it-on-one-spot) first. The
[`eyerobot` command](command-line.md) also handles whole folders.
