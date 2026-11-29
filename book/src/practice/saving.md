# Zooming and saving

## Zooming

Tap a picture to see it full screen.

| Action | Phone | Desktop |
|--------|-------|---------|
| Zoom | Pinch | Scroll wheel |
| Move | Drag | Drag |
| Jump in or out | Double-tap | Double-click |
| Close | Back button or ✕ | Esc or ✕ |

For very large results, the zoom view shows a copy shrunk to 4096 pixels on its
longer side. The saved file is always full size.

## Comparing before and after

Tap **Compare before and after** under a result. Your picture as it was before
enhancing is left of the line, the result right of it.

- Drag the line across to uncover one or the other. On the desktop the left and
  right arrow keys move it too.
- Zoom and move as usual: both pictures stay together, point for point.
- Crops and rotations apply to both sides, so that they line up. Other edits show
  only on the **After** side.
- After repeating or decimating, **Before** is still the picture you started
  with.

## Save copy

Writes a new file named after your picture, ending in `-eyerobot`:

- **Android:** in the gallery album **EyeRobot** (`Pictures/EyeRobot`);
- **Desktop:** in `Pictures/EyeRobot` in your home folder.

An existing file is never overwritten; a number is added instead.

## Share (Android)

**Share** opens the phone's share sheet, so you can send the result to another
app. It goes out in the format it would be saved in, with your adjustments, and
without location data. Sharing does not save a copy in your gallery.

## Replace original

Writes the result over the picture you chose. **This cannot be undone.**

1. EyeRobot asks you to confirm.
2. On Android, the system then asks permission to change that picture.
3. EyeRobot checks that the file still holds the picture you chose. If not, it
   writes nothing.

The button is grayed out, with a reason, when replacing is not possible: for HEIC
pictures, for pictures that are not stored in the phone's gallery (such as
cloud-only photos or ones shared by some apps), or when the result is too large
for the original's format.

## Formats

The result keeps your picture's format. JPEG is saved at quality 92 and WebP at 90.
If a result is too large for its format (WebP allows 16,383 pixels per side), it
is saved as PNG.

## HEIC pictures

The Android app reads HEIC using the phone's own decoder. EyeRobot cannot write
HEIC, so:

- results are saved and shared as **JPEG** (PNG if too large for JPEG);
- **Replace original** is not available;
- colors are converted to the standard **sRGB** set, so the most saturated colors
  of a wide-color camera are slightly reduced.

Camera details are kept, as for other pictures, and the location is removed. The
desktop app and the command do not read HEIC.

## What happens to photo information

| Kept | Removed |
|------|---------|
| Camera, date and exposure details; color profile; transparency | **Location**, camera makers' private notes, and other embedded text such as captions and keywords |

The picture is turned the right way up, so other programs will not rotate it
again.

## Licenses

EyeRobot is built from open source software. **Open source licenses**, at the
bottom of the app, lists it all.

