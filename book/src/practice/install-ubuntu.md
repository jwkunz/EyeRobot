# Install on Ubuntu

EyeRobot for the desktop is one file, an **AppImage**. It needs:

- **Ubuntu 26.04** on a 64-bit Intel or AMD processor. Older releases are not
  supported.
- Nothing else installed. A graphics card is optional.

## Download

There are no numbered releases yet, so you download the latest automatic build.
You need to be signed in to GitHub.

1. Open the [list of builds](https://github.com/jwkunz/EyeRobot/actions/workflows/ci.yml?query=branch%3Amain+is%3Asuccess).
2. Click the newest one with a green tick.
3. Under **Artifacts** at the bottom, download **app-linux-x86_64**.

GitHub keeps these downloads for a limited time (90 days by default).

## Run

In a terminal, in the folder holding the download:

```bash
unzip app-linux-x86_64.zip
chmod +x eyerobot-*-x86_64.AppImage     # allow it to run as a program
./eyerobot-*-x86_64.AppImage
```

You can then move the file anywhere. In the Files app, right-click it, choose
**Properties**, switch on **Executable as Program**, and double-click it.

To remove EyeRobot, delete the file. Its small settings folders are
`~/.local/share/io.github.jwkunz.eyerobot` and `~/.local/state/eyerobot`.

## Check that it works

```bash
./eyerobot-*-x86_64.AppImage --self-test
```

This enhances a generated picture on the processor and, if there is a usable one,
the graphics chip, without opening a window. It ends with `self-test passed`.

> The AppImage has been tested on the machine that builds it. It has not yet been
> tried on a freshly installed Ubuntu, so please
> [report problems](https://github.com/jwkunz/EyeRobot/issues).

## Build it yourself

See [Building](https://github.com/jwkunz/EyeRobot#building) in the project's
README.
