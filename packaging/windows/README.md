# Windows packaging

One artifact: `wamt-<version>-installer.exe`, built by NSIS from
`packaging/windows/installer.nsi`.

## Step by step, from a clean Windows machine

The whole chain, in the order that works. Everything installs per-user or
with an ordinary admin click; nothing needs a domain.

1. **Git for Windows** — <https://git-scm.com/download/win> (the VM runs
   2.47.1; newer is fine).
2. **rustup** — run `rustup-init.exe` from <https://rustup.rs> and take the
   defaults: it installs cargo/rustc for the `x86_64-pc-windows-msvc` host
   (the VM: 1.100.1).
3. **Visual Studio 2022 Build Tools** —
   <https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022>,
   with the *Desktop development with C++* workload. This is the `link.exe`
   the MSVC target needs; rustup does not install it (the VM: toolset
   14.44.35207).
4. **NSIS 3.10** — from <https://nsis.sourceforge.io/Download>; it lands at
   `C:\Program Files (x86)\NSIS\makensis.exe` (newer 3.x is fine).
5. **Build the binaries** (see below): `cargo build --release --locked -p
   wamt-cli -p wamt-gui`.
6. **Build the installer**: `"C:\Program Files (x86)\NSIS\makensis.exe"
   packaging\windows\installer.nsi`.
7. **Install and check**: run the installer (double-click, or `/S` for a
   silent per-user install into `%LOCALAPPDATA%\Programs\wamt`), then
   sanity-check the CLI from the installed copy:
   `wamt --db smoke.db start smoke testing`, `wamt --db smoke.db now`,
   `wamt --db smoke.db stop`. Uninstall from *Settings → Installed apps*
   or with `uninstall.exe /S`.

Open a fresh terminal after steps 2–4 so the PATH additions are visible.
Every version above is the exact set proven on the build VM
(`docs/windows-build-vm.md`); the same chain is scripted there —
`scripts/windows/provision.ps1` installs steps 1–4, and
`scripts/windows/build-utils/vm-installer.ps1` runs steps 5–7 plus the
silent install/uninstall smoke in one go.

## 1. Build the binaries

On Windows (MSVC toolchain, the usual `rustup` default target):

```bat
cargo build --release --locked -p wamt-cli -p wamt-gui
```

That produces `target\release\wamt.exe` and `target\release\wamt-gui.exe`, which
is exactly what the script installs.

If you cross compile from Linux instead, the binaries land in a different
directory and the script's paths have to match:

```sh
rustup target add x86_64-pc-windows-gnu
sudo dnf install mingw64-gcc mingw64-winpthreads-static
cargo build --release --locked -p wamt-cli -p wamt-gui --target x86_64-pc-windows-gnu
# now edit the two File lines in installer.nsi to
#   ..\..\target\x86_64-pc-windows-gnu\release\wamt.exe
# (the script's paths are relative to itself, never to a macro)
```

## 2. Run makensis

From the repository root:

```bat
makensis packaging\windows\installer.nsi
```

The output file `wamt-0.1.0-installer.exe` is written next to the script, in
`packaging\windows\`, whatever the working directory is (verified with NSIS 3.10
on the build VM). To build a per-machine installer (Program Files, HKLM,
elevation prompt), comment out the `!define INSTALL_PER_USER` line near the top
of the script.

## 3. Where NSIS comes from

| machine | how to get makensis |
| --- | --- |
| Fedora | `sudo dnf install nsis` |
| Debian/Ubuntu | `sudo apt install nsis` |
| Windows | installer from <https://nsis.sourceforge.io/Download>, or `choco install nsis` / `scoop install nsis` |
| macOS (cross build) | `brew install nsis` |

NSIS cross builds Windows installers from Linux without any Windows SDK, so a
Fedora box can produce the installer as long as the two `.exe` binaries exist.
On GitHub's `windows-latest` image NSIS is already installed at
`C:\Program Files (x86)\NSIS\makensis.exe`.

## Not packaged here

- The installer, its uninstaller and the Start Menu shortcuts use
  `assets/wamt.ico`, which `./assets/make-icon.py` generates next to the pngs
  (16, 24, 32, 48, 64, 128 and 256 px in one file).
- What the `.ico` cannot fix from here: the icon of a running program is taken
  from the `.exe`'s embedded icon resource when it has one, and `wamt-gui.exe`
  has none. iced sets the window icon at run time, so the title bar gets it and
  the task bar button falls back to that small icon; a *pinned* shortcut shows
  the `.ico` the script above just installed. Embedding an icon in the binary
  needs a Windows resource (`wamt-gui.rc` compiled by `windres`, or a build
  script such as the `winres` crate), which this repository does not have.
- The installer does not touch `PATH`. Add the two binaries to PATH yourself, or
  add an `EnVar`/`nsProcess` step to the script.
- No code signing. Unsigned installers trigger SmartScreen warnings.
