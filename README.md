<p align="center">
  <img src="assets/app-icon.png" alt="EmptyIDE logo: the empty set symbol" width="96">
</p>

<h1 align="center">EmptyIDE</h1>

<p align="center"><b>English</b> · <a href="README.pt-BR.md">Português (Brasil)</a></p>

<p align="center">
  <img src="assets/readme-pilot.png" alt="The EmptyIDE pilot leaning with arms crossed in front of a terminal, beside a large blue empty set symbol" width="460">
</p>

A lightweight environment for building Android™ apps, written in Rust, with a modern dark look.
The release binary is about 9 MB on Linux.

> The interface is currently in Portuguese. Where this page names a button or screen, it gives the
> on-screen label in **bold** and the translation in parentheses.

## What the app does

The app does not bundle the emulator and does not use an SDK that is already installed. It reads Google's
official catalog (`dl.google.com/android/repository`), lists the system images with API level, type, ABI and
size, and downloads only what you pick into its own folder (`%LOCALAPPDATA%\EmptyIDE\sdk` on Windows,
`~/.local/share/EmptyIDE/sdk` on Linux).

- The Android SDK license terms are shown and must be accepted before the first download.
- Every downloaded file is checked against the catalog's SHA-1 before it is extracted.
- The official emulator (~435 MB) and `platform-tools` (~8 MB) are downloaded once; the image is your choice.
- The emulator needs hardware acceleration (WHPX/Hyper-V on Windows), which is provided by the system.

## Install only what you will use

The **Componentes** (Components) screen, the blocks icon on the left bar, which opens by itself the first
time, asks a few questions and downloads only what the answers require. You can change them at any time.

| You select | What is downloaded |
|---|---|
| Build on this computer | JDK (Eclipse Temurin 21), Gradle 9.8.2, platform and build-tools |
| Autocomplete (Kotlin or Java) | only the chosen language's server (and the JDK) |
| Test on a phone over USB | only adb (~8 MB) |
| Test on the emulator | emulator (~435 MB), adb and the image you pick |
| C/C++ code | NDK and CMake |
| Android source code / command-line tools | the corresponding packages |

The same screen shows how much disk each item takes, marks what your choices do not use or what is an old
version, and lets you **remove** it (including the Gradle cache). The default is the lightest setup that can
still create and test an app: Kotlin, building and running on your own phone, with no emulator.

## Testing on a phone

Turn on **USB debugging** on the phone, plug in the cable and accept the prompt on its screen. The phone shows
up in the **Dispositivos** (Devices) tab and becomes the target of **Executar** (Run), **Captura** (Screenshot)
and **Logcat**. The app uses its own adb server (port 5038): if another adb (for example, from another tool) is
running, close it. On Linux you may need to install the Android udev rules. The live screen inside the app
works with emulators only.

## Layout preview

With a `res/layout` XML open, a drawing of the screen appears on the right and follows what you type (hide it
from the **Exibir** (View) menu). It approximates the most common widgets and attributes without running the app.

## Less heat and memory

**Economy mode** (on by default) builds with 2 low-priority workers and limits the emulator to 2 cores.
Builds take longer. It lowers usage but does not guarantee a temperature limit. To save memory, it also uses
the serial garbage collector in Gradle (unless the project picked another one) and, on emulators up to
Android 7, starts them with 768 MB and without Vulkan.

**Autocomplete** is toggled from the status bar button (or Ctrl+K) and has two modes:

- **Leve** (Light, default): written in Rust, no Java needed. Suggests keywords, names from the project,
  Android classes (adding the `import`) and methods of a variable whose type is written in the file. It does
  not report errors.
- **Completo** (Full): the language server (jdtls or kotlin-language-server), with errors as you type. The same
  menu sets each server's maximum memory, from 512 MB to 4 GB (default 1 GB).

**Light build** (on by default, in Components) produces the test APK without Gradle, using aapt2, kotlinc or
javac, d8, zipalign and apksigner. It works for single-module projects without external libraries; the others
go to Gradle, and the output panel says why. For Kotlin it uses the compiler that ships with the Kotlin
autocomplete server.

In Components, **Fechar o Gradle** (Close Gradle) sets when an idle daemon is stopped: after 2 (default), 10
or 30 minutes, or never. Unless it is set to **Deixar aberto** (Keep open), the daemon is also stopped when the
app exits. On Linux this covers daemons of any Gradle version that use the app's folder.

When the display is wired to the integrated GPU (Intel or AMD) and the computer also has an NVIDIA card, the
app loads only the integrated driver. `EMPTYIDE_GPU=todas` turns this off. Google's catalog is only downloaded
when you open Components or Devices.

## Temperature limit (Linux)

In Components, **Temperatura máxima** (Maximum temperature), you choose how hot the computer may get
(65 to 95 °C; default 75). Twice a second the app reads the hottest CPU core from `/sys/class/hwmon` (board
sensors count only when the processor does not report a temperature) and, 5 °C before the limit, **pauses**
what it started (build, Gradle daemons, emulator, autocomplete, terminal and package extraction); once it
cools down, they resume where they stopped. The status bar shows the temperature and tells you when things
are paused.

This is not a guarantee: other programs on the computer are not controlled, adb is not paused, and a short
spike can still go over the limit. With a low limit on a hot computer, builds take much longer. If the app is
force-killed while paused, whatever was running from inside the SDK resumes when it is opened again.

## Creating and building a project

From the home screen or the File menu, **Novo projeto** (New project) generates a Kotlin or Java app,
according to the choice in Components (Android Gradle plugin 9.4.1, built-in Kotlin, no AndroidX).
**Compilar** (Build: the hammer on the toolbar, or the Run menu) runs `gradle assembleDebug` with the app's
own JDK, SDK and Gradle cache, showing the output in the bottom panel. **Executar** (▶) saves the files,
builds, installs on the chosen device and opens the app. Verified end to end: a new project builds in about a
minute (after downloading the plugin and dependencies), produces an APK of about 855 KB and shows up on the
emulator screen:

```bash
cargo test builds_a_new_project -- --ignored --nocapture
```

The app writes each installed package's `package.xml`, as sdkmanager does; without it AGP does not recognize
the platform as installed.

## Which image to pick

Measured on a Windows 11 computer (WHPX), emulator 37.2:

| Image | Download | Boot | Draws the screen? |
|---|---|---|---|
| `android-10;default;x86` | 72 MB | ~8 s | yes, but the template app requires API 24+ |
| `android-24;default;x86` | 299 MB | ~14 s | **yes; this is the recommended one** (smallest that runs the template app) |
| `android-30;google_atd;x86_64` | 614 MB | 30 to 175 s | **no**: ATD images run the app but do not draw the UI (screenshots come out black) |

The app marks as **recomendada** (recommended) the smallest non-ATD image with API 24 or higher.

## Disk space

Images come compressed: a 614 MB download becomes 3 GB, and API 10 creates a 2 GB `userdata.img` that is
almost all zeros. The app extracts large files as **sparse** files (blocks of zeros take no disk space), and
the **Compactar imagens** (Compact images) button does the same for images already installed. Measured on the
three images above: `system-images` went from **6.4 GB to 2.2 GB** on disk, and they still boot.

## Logcat and terminal

The bottom panel has the tabs **Saída** (Output: downloads, Gradle, emulator), **Problemas** (Problems),
**Logcat** and **Terminal**.

- **Logcat:** reads `adb logcat -v threadtime`, filtered by level and text (tag, package, message), keeping up
  to 20,000 lines in memory.
- **Terminal:** each line you type runs in `cmd` (or `sh`) in the project folder, with `adb`, `gradle` and
  `java` on the PATH and `JAVA_HOME` pointing to the app's JDK. It has `cd`, `clear`, history (↑/↓) and a Stop
  button. It is not a PTY, so interactive programs (vim, REPLs) do not work. It uses no terminal library, to
  keep the binary small.

## Simulator (the app's screen inside the IDE)

The emulator runs **headless** and its screen appears in a panel on the right (the phone icon on the toolbar,
or automatically when you start an emulator or use **Run**). You use the app as you would on a phone:

- The **mouse** is your finger: click to tap, drag to swipe (in real time), wheel to scroll.
- **Keyboard:** after clicking the panel, typed text, Enter, Backspace, Delete, Tab, arrows and Esc (Back) go
  to the app.
- **Buttons:** Back, Home, Recents, Power, Vol + and Vol -.
- Tick **Emulador em janela separada** (Emulator in a separate window) in the Devices tab to use the
  emulator's own window.

No video library or gRPC is involved, to keep the binary small: a single `screencap` process on the device
streams raw frames (about **8 to 9 frames per second**, measured on a 480x800 emulator without GPU
acceleration), and touches are written straight to the emulator's multitouch input device with `sendevent`,
which allows real dragging and not just tapping.

Limitations: the screen does not rotate; there is no multitouch (pinch) and no sensors; the frame rate depends
on the emulator; ATD images do not draw the UI, so the panel shows black.

## Finding and creating files

- **Ctrl+F** searches the open file (**Enter** / **F3** next, **Shift+Enter** / **Shift+F3** previous,
  **Aa** match case, **Esc** close). **Ctrl+H** adds replace and replace all.
- **Ctrl+Shift+F** searches every file in the project. It skips `.git`, `build`, `.gradle`, binaries, files
  over 1 MB and non-UTF-8 files, stops at 2,000 results and searches **saved** files.
- **Novo arquivo** (New file) and **Nova pasta** (New folder) in the Explorer accept subfolders
  (`app/src/Screen.kt`). A `.kt` or `.java` file under `src/<set>/java|kotlin/...` starts with the right
  `package` and an empty class. Names that leave the folder, absolute paths, names reserved by Windows and
  files that already exist are refused.

## Problems (underlined errors)

Errors and warnings appear in the editor from two sources:

- **Language servers (LSP):** jdtls (Java) and kotlin-language-server underline problems as you type.
- **Gradle:** errors from the last build (Kotlin, javac and aapt2) are underlined and listed even with the
  file closed. Editing the file clears its Gradle problems until the next build.

Hover to read the message. The Problems tab lists everything, and the status bar shows the count.

Limitations: the underline is straight; only Java and Kotlin are diagnosed (not XML); the server analyzes open
files only; errors that depend on `build.gradle` dependencies may only appear when you build.

## Autocomplete (LSP)

In full mode the editor talks LSP with servers the app downloads when selected in Components, and starts them
only when a file of that language is open: **Ctrl+Space** or typing `.` opens the list; ↑/↓ choose,
**Enter/Tab** accept, **Esc** closes.

| Language | Server | Download | Note |
|---|---|---|---|
| Java | Eclipse JDT LS 1.61.0 (EPL-2.0) | 49 MB | 1.62+ requires Java 25 and the app's JDK is 21; SHA-256 checked |
| Kotlin | kotlin-language-server 1.3.13 (MIT) | 83 MB | GitHub publishes no hash; the SHA-256 is pinned in the code |

Limitations: Gradle import is turned off, so the classpath is `android.jar` plus the standard library, not the
`build.gradle` dependencies; each server is a Java process; there is no go-to-definition.

**Ctrl+K** opens quick search: commands, recent projects and files of the open project.

## Opening a project

**Abrir projeto…** (Open project) and **Abrir arquivo…** (Open file, Ctrl+O) use the system file dialog (on
Linux, through `zenity` or `kdialog`; with neither, the Explorer shows a field to type the path). Opening a
file from another project opens that project too. The Explorer starts at the app's code, joins single-child
folders into one line (`java/com/example/app`) and hides `.gradle`, `.idea`, `.kotlin` and `build`, which you
can show with **Mostrar pastas geradas** (Show generated folders).

## Running

You need a recent stable Rust toolchain.

```bash
cargo run --release
```

```bash
cargo test
```

`cargo test` is the everyday test run. The other tests are marked as ignored because they depend on what is
installed, so running `cargo test -- --ignored` without the components makes most of them fail. To run one of
them, first install what it uses through the app (in Components; some also read `EMPTYIDE_*` variables,
described in their comments) and call it by name:

```bash
cargo test gradle_errors_become_problems -- --ignored --nocapture
```

## Source layout

| Folder | Contents |
|---|---|
| `src/app` | The window: menu, navigation, tabs, home screen, Components and quick search |
| `src/android` | SDK, project, build, emulator, phone, simulator and Logcat |
| `src/editor` | Highlighting, autocomplete, language servers, search, problems and layout preview |
| `src/system` | Terminal, temperature, Gradle daemons, GPU and recent projects |
| `src/ui` | Branding, theme, icons and system file dialogs |

## Trademarks

Android™ and Google Play are trademarks of Google LLC. EmptyIDE is an independent project and is not
affiliated with, sponsored or approved by Google. The Android SDK components are downloaded from Google under
the Android SDK license terms, which you read and accept inside the app. Other trademarks belong to their
owners.
