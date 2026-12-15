# macOS packaging

Read this first: **a `.dmg` cannot be produced on Linux.** A disk image is
written by `hdiutil` (or by `create-dmg`, which calls `hdiutil`), and both are
part of macOS. There is no supported Linux equivalent for a UDIF image, and the
app bundle has to be code signed with `codesign`, which is also macOS only. So
the `.dmg` has to come from a Mac — your machine, or the `macos-latest` job in
`.github/workflows/release.yml`.

What a Linux box *can* do is cross compile the binary:

```sh
rustup target add aarch64-apple-darwin
# linking still needs the macOS SDK, so in practice: build on macOS
```

## Build the .dmg on a Mac

```sh
cargo build --release --locked -p wamt-cli -p wamt-gui
bash packaging/macos/bundle.sh
```

`bundle.sh` does four things:

1. builds the release binaries if they are missing;
2. assembles `dist/wamt-gui.app` (`Contents/Info.plist` comes from
   `packaging/macos/Info.plist`, both binaries go into `Contents/MacOS`);
3. ad-hoc signs the bundle with `codesign --sign -`;
4. writes `dist/wamt-gui-<version>-<arch>.dmg` with `create-dmg`, falling back
   to plain `hdiutil create` if `create-dmg` is not installed.

Install `create-dmg` with `brew install create-dmg` if you want the nicer
drag-to-Applications layout.

## What is deliberately not done

- **No Developer ID signing, no notarization.** The ad-hoc signature is enough to
  run on the machine that built it. To hand the image to anyone else you need an
  Apple Developer ID, `codesign --sign "Developer ID Application: ..."`, then
  `xcrun notarytool submit` and `xcrun stapler staple`. Without that, macOS
  shows "unidentified developer" and the user has to right-click > Open.
- **No `.icns`.** `assets/wamt.svg` is not usable as a Finder icon, and
  `assets/make-icon.py` cannot write one: `iconutil` only exists on macOS. On a
  Mac, name the pngs the script draws into an `iconset` folder — `icon_16x16.png`
  from `assets/icons/16x16/wamt.png`, `icon_16x16@2x.png` from the 32 px one, and
  so on up to `icon_512x512@2x.png` from the 512 px one — then
  `iconutil -c icns wamt.iconset -o assets/wamt.icns`, and `bundle.sh` picks the
  result up. It stays ungenerated here because nobody has run `iconutil` to
  check any of that.
- **Universal binary not built.** One image per architecture; `uname -m` is in
  the file name. For a fat binary build both targets and `lipo -create` the two
  executables before assembling the bundle.
- The CLI is not given its own `.app`; it is a plain Unix executable inside the
  bundle (`wamt-gui.app/Contents/MacOS/wamt`), or install it with `brew install
  wamt` once there is a formula.
