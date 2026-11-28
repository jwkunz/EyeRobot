# The command line

The desktop AppImage is also a command. For short typing, give it a name:

```bash
mkdir -p ~/.local/bin
cp eyerobot-v*-x86_64.AppImage ~/.local/bin/eyerobot
chmod +x ~/.local/bin/eyerobot
```

(Open a new terminal if `eyerobot` is not found.)

For servers and scripts there is also a much smaller download without the
desktop app, on the
[releases page](https://github.com/jwkunz/EyeRobot/releases/latest):

```bash
tar -xzf eyerobot-v*-linux-x86_64-cli.tar.gz
./eyerobot-*/eyerobot --help
```

It uses the system's `libgomp1` library, normally already installed, and its
Vulkan drivers if you want the graphics chip.

## Commands

```text
eyerobot enhance <inputs>...    enhance pictures; originals are never changed
eyerobot models                 list the models
eyerobot devices                list the processors that can do the work
eyerobot help                   show help
```

## `enhance`

Inputs may be PNG, JPEG or WebP files, or folders of them.

| Option | Meaning | Default |
|--------|---------|---------|
| `-o`, `--output FOLDER` | Where to put results | beside each input |
| `-m`, `--model NAME` | `general`, `anime-video`, `anime` or `photo` | `general` |
| `-s`, `--scale N` | 2, 3 or 4 | 4 |
| `-d`, `--denoise X` | 0 to 1, general model only | 0.5 |
| `-f`, `--format F` | `png`, `jpg` or `webp` | the input's |
| `-q`, `--quality N` | 1 to 100, for jpg and webp | jpg 92, webp 90 |
| `--device D` | `auto`, `gpu` or `cpu` | `auto` |
| `--tile N` | Tile side, 32 to 512 pixels | by free memory |

Results are named like `photo-eyerobot-4x.jpg`, with a number added if that name
exists. The command accepts inputs up to 100 megapixels.

## Examples

```bash
eyerobot enhance holiday.jpg
eyerobot enhance scan.png -m anime -s 2 -o enlarged
eyerobot enhance ~/Pictures/old -d 0.3 -f jpg -q 95     # a whole folder
```

A folder is processed one picture at a time. A failure does not stop the others,
and results from earlier runs are skipped. Only pictures directly inside the
folder are taken.

Press **Ctrl-C** to stop; the unfinished file is removed.

## Exit codes

| Code | Meaning |
|-----:|---------|
| 0 | Everything succeeded |
| 1 | At least one picture failed |
| 2 | A mistake in the options |
| 130 | Interrupted |

The command line has no editing, repeat or decimate options; those are in the
app.
