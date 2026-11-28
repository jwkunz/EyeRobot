# Install on Ubuntu

EyeRobot for the desktop is one file, an **AppImage**. It needs:

- **Ubuntu 26.04** on a 64-bit Intel or AMD processor. Older releases are not
  supported.
- Nothing else installed. A graphics card is optional.

## Download

Open the **[latest release](https://github.com/jwkunz/EyeRobot/releases/latest)**
and, under **Assets**, download `eyerobot-v…-x86_64.AppImage`. No account is
needed.

To check that the download arrived intact, download `SHA256SUMS` into the same
folder and run:

```bash
sha256sum --check --ignore-missing SHA256SUMS
```

It should print `OK` after the file's name.

## Run

In a terminal, in the folder holding the download:

```bash
chmod +x eyerobot-v*-x86_64.AppImage     # allow it to run as a program
./eyerobot-v*-x86_64.AppImage
```

Or without a terminal: in the Files app, right-click the file, choose
**Properties**, switch on **Executable as Program**, and double-click it. You can
move the file anywhere.

## Check that it works

```bash
./eyerobot-v*-x86_64.AppImage --self-test
```

This enhances a generated picture on the processor and, if there is a usable one,
the graphics chip, without opening a window. It ends with `self-test passed`.

> The AppImage has been tested on the machine that builds it. It has not yet been
> tried on a freshly installed Ubuntu, so please
> [report problems](https://github.com/jwkunz/EyeRobot/issues).

## Update or remove

To update, download the new file and delete the old one. To remove EyeRobot,
delete the file; its small settings folders are
`~/.local/share/io.github.jwkunz.eyerobot` and `~/.local/state/eyerobot`.

## Only the command line?

For a machine without a desktop, the release also has
`eyerobot-v…-linux-x86_64-cli.tar.gz`. See
[The command line](command-line.md).

## Build it yourself

See [Building](https://github.com/jwkunz/EyeRobot#building) in the project's
README.
