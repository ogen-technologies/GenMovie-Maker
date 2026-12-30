# GenMovie Maker 1.2.0

[Français](README.md) · [Editing guide](docs/QUICKSTART.md) · [Contributing](CONTRIBUTING.md)

GenMovie Maker is an open-source video editor and animation tool for Ubuntu.
Cut clips, mix audio, animate titles and export MP4, WebM or Matroska files.
Editing and rendering run locally without an account or a network connection
after installation.

![The Superposition demo with a media bin, program monitor, inspector and timeline](docs/studio-en.png)

**Target system** — Ubuntu 26.04 on 64-bit Intel or AMD computers (`amd64`).
The interface is available in English and French. Version 1.2.0 is a development
build. Physical display, GPU and audio checks are still pending. Keep a backup
of important projects. [Test results in French](docs/VALIDATION.md).

## Install or update

If unsure, press **Ctrl+Alt+T** to open a terminal and run
`dpkg --print-architecture`. This package is for systems that report `amd64`.

1. Open [project releases](https://github.com/ogen-technologies/GenMovie-Maker/releases).
   When available, download `genmovie-maker_1.2.0_amd64.deb` and
   `genmovie-maker_1.2.0_amd64.deb.sha256` into the same folder.
2. Close the editor if it is running. In Files, right-click an empty area of
   that folder, select **Open in Terminal** and run the following commands.

```sh
sha256sum -c genmovie-maker_1.2.0_amd64.deb.sha256 &&
sudo apt install ./genmovie-maker_1.2.0_amd64.deb
```

3. Launch **GenMovie Maker** from Applications. Right-click its dock icon
   to pin it. Use **Project → Langue / Language → English** and restart the
   editor to change languages. For one session, run `genmovie-maker --language en`.

If verification fails, make sure both files are in the same folder and have
matching version numbers. If the checksum still differs, stop and download
both files again from the project page. The local development build is
unsigned. If the package is unavailable or you downloaded
a source ZIP, [build from source](CONTRIBUTING.md#building-from-source)
or wait for a packaged release.

## Make your first video

**Horizon** is an eight-second sample that opens on first launch. Press
**Space** to play and **K** to pause. **Ctrl+Z** undoes an edit.

1. Press **Ctrl+N** for a new project. **Ctrl+I** adds local files to the
   media bin on the left.
2. Drag a clip to **V1** at the bottom of the window. **A1** carries linked
   audio. Position the playhead with the arrow keys and press **S** to split.
3. Click **Title** and enter some text. With the title selected, press
   **Ctrl+M** to open **Presets** and try **Soft reveal**.
4. Use **Ctrl+S** and select an empty folder to save your editable project.
   **Ctrl+O** opens the folder containing `project.json`. Keep your original
   files in place. Use **Project → Project and formats → Collect project and
   media** to move the project with its media. If you move an original,
   choose **Locate…** when reopening.
5. Press **Ctrl+E**, choose MP4 and a new filename, review the summary and
   confirm. Existing output files are protected.

For an excerpt, set **I** and **O** on the first and last included frames.
**Ctrl+Shift+G** opens the work range editor. **Ctrl+Shift+Space** loops
the excerpt. **Alt+X** clears the range before a full export.

## Help and removal

Use **Ctrl+P** to find a command and **F1** to see shortcuts. If a panel is
missing, exit the full monitor with **F11** or reset the workspace from the
Project menu. For a blank window, try `QT_QUICK_BACKEND=software genmovie-maker`.
If you cannot hear audio, play forward with **Space** and check the Ubuntu
sound output and the track **M** (mute) and **S** (solo) buttons. Reverse
playback with **J** is silent.
Check the version in **Project → View and shortcuts → About GenMovie Maker**
or run `genmovie-maker --version`.

For offline help, press **Ctrl+L** in Files, enter
`/usr/share/doc/genmovie-maker/` and open `README.en.md` or
`docs/QUICKSTART.md` in a text editor.

Run `sudo apt remove genmovie-maker` to uninstall. Your project folders and
original media remain on disk.

[Editing guide](docs/QUICKSTART.md) · [Report a problem](CONTRIBUTING.md#report-a-problem)
· [Release notes](CHANGELOG.md) · [GPL-3.0-only](COPYING) · [Third-party notices](docs/DEPENDANCES.md)
