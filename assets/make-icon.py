#!/usr/bin/env python3
"""Builds every wamt icon from the drawing in wamt.png.

    python3 assets/make-icon.py

Redraw wamt.png in Inkscape or Krita, run this, and the desktop icon, the
window icon and the Windows installer icon all follow. Only wamt.png and this
script are edited by hand; everything else they write is output.

The shape is a squircle: a square with the corners rounded to 22% of the side,
the shape phones and desktops draw anyway. The drawing is cropped and zoomed so
the shape's edge always falls on artwork, never on the dark border of the
source, and everything outside the shape is transparent.

Sizes of 32 px and under get the small variant. The whole scene at that size is
mush, so the small variant zooms onto the pocket watch instead, with enough of
the hood left around it to say what it is.

Output, in each case the same pixels for the same drawing:

  wamt.svg                      scalable, the drawing embedded as base64
  icons/<size>x<size>/wamt.png  16, 24, 32, 48, 64, 128, 256, 512 px
  wamt.ico                      the same PNGs, for the Windows installer
  ../crates/wamt-gui/src/icon.rs  the 64 px RGBA bytes, for the window icon

wamt-base.svg is the old frame with the wide black edge. The squircle replaced
it: on a dark desktop that frame read as a black border around the icon.
"""

import base64
import pathlib

from PIL import Image, ImageChops, ImageDraw

HERE = pathlib.Path(__file__).parent

# The corners of the squircle, as a fraction of the side.
RADIUS = 0.22
# How far the crop eats into the source on every side. The source paints its
# artwork to the edge of its own square, so the crop has to drop that edge.
BLEED = 0.13
# The light edge, thin enough to read as a highlight rather than a frame: the
# artwork is dark and vanishes into a dark desktop.
RIM_COLOR = (214, 214, 226)
RIM_HEX = "#%02x%02x%02x" % RIM_COLOR
RIM_ALPHA = 0.34
RIM_WIDTH = 0.011
# The pocket watch in the drawing, as a fraction of the source side: left, top,
# side. The dial is 23% of the source wide, so the box puts it near the centre
# at half the icon's width: big enough to read its hands at 16 px, with the hood
# and the hand still around it. The bottom sits on the bottom of the source,
# which is opaque artwork and where the hood is widest.
WATCH = (0.25, 0.53, 0.45)
# Every hicolor size, and the largest one that gets the watch crop.
SIZES = [16, 24, 32, 48, 64, 128, 256, 512]
SMALL_UP_TO = 32
# The window icon: iced takes raw RGBA, and a 64 px squircle is what a title
# bar and a task bar draw, so the bytes ship compiled into the binary.
ICON_SIDE = 64
# The masks are drawn this many times larger and shrunk, which is how the
# squircle edge gets antialiased at 16 px.
SUPERSAMPLE = 4


def source():
    """The drawing, as a square RGBA image."""
    if not (HERE / "wamt.png").exists():
        raise SystemExit("wamt.png is missing")
    src = Image.open(HERE / "wamt.png").convert("RGBA")
    if src.width != src.height:
        raise SystemExit("wamt.png has to be square")
    return src


def full_crop(src):
    """The box that fills the icon with the whole scene, edge cut away."""
    side = src.width * (1 - BLEED)
    off = (src.width - side) / 2
    return (off, off, off + side, off + side)


def small_crop(src):
    """The box around the pocket watch, for the sizes the scene is mush at."""
    side = src.width * WATCH[2]
    box = (src.width * WATCH[0], src.height * WATCH[1],
           src.width * WATCH[0] + side, src.height * WATCH[1] + side)
    if box[2] > src.width or box[3] > src.height:
        raise SystemExit("the watch crop runs past the edge of wamt.png")
    return box


def squircle(size, radius):
    """The squircle as an alpha mask, antialiased."""
    big = size * SUPERSAMPLE
    mask = Image.new("L", (big, big), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        [0, 0, big - 1, big - 1], radius=int(radius * SUPERSAMPLE), fill=255
    )
    return mask.resize((size, size), Image.BOX)


def ring(size, radius, width):
    """The band just inside the squircle's edge."""
    return ImageChops.subtract(
        squircle(size, radius), squircle(size, max(0.0, radius - width))
    )


def render(src, box, size):
    """The icon at one size: the crop, the rim, and nothing outside the shape."""
    art = src.resize((size, size), Image.LANCZOS, box=box)
    radius = RADIUS * size
    width = max(1.0, round(RIM_WIDTH * size))

    rim = ring(size, radius, width).point(lambda v: int(v * RIM_ALPHA))
    icon = Image.composite(Image.new("RGB", art.size, RIM_COLOR),
                           art.convert("RGB"), rim).convert("RGBA")
    shape = squircle(size, radius)
    # The crop has to leave artwork under the whole shape, or the desktop shows
    # through the icon. The 32 is slack for the blur at the small sizes.
    if ImageChops.subtract(shape, art.getchannel("A")).getextrema()[1] > 32:
        raise SystemExit(
            "wamt.png does not cover the squircle: widen BLEED or redraw it"
        )
    icon.putalpha(shape)
    return icon


def svg(src, box):
    """The scalable icon: the drawing, its crop box as the view, clipped to the
    shape. The view is the crop rather than the whole source, which is what
    keeps the source's own edge out of the icon."""
    x, y, right, bottom = box
    side = right - x
    radius = RADIUS * side
    rim = 2 * RIM_WIDTH * side
    data = base64.b64encode((HERE / "wamt.png").read_bytes()).decode("ascii")

    parts = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        "<!-- wamt icon: the drawing from wamt.png in a squircle. Generated by",
        "     make-icon.py; edit wamt.png and re-run it. The png is embedded, so",
        "     the installed icon is one file. The rim is stroked twice as wide as",
        "     it looks and clipped to the shape, so only its inner half shows. -->",
        '<svg xmlns="http://www.w3.org/2000/svg"'
        f' width="{src.width:g}" height="{src.height:g}"'
        f' viewBox="{x:g} {y:g} {side:g} {side:g}" role="img" aria-label="wamt">',
        "  <defs>",
        '    <clipPath id="squircle">',
        f'      <rect x="{x:g}" y="{y:g}" width="{side:g}" height="{side:g}"'
        f' rx="{radius:g}"/>',
        "    </clipPath>",
        "  </defs>",
        '  <g clip-path="url(#squircle)">',
        f'    <image x="0" y="0" width="{src.width:g}" height="{src.height:g}"'
        f' href="data:image/png;base64,{data}"/>',
        f'    <rect x="{x:g}" y="{y:g}" width="{side:g}" height="{side:g}"'
        f' rx="{radius:g}" fill="none" stroke="{RIM_HEX}"'
        f' stroke-opacity="{RIM_ALPHA:g}" stroke-width="{rim:g}"/>',
        "  </g>",
        "</svg>",
    ]
    return "\n".join(parts) + "\n"


def rust(icon, path):
    """The window icon as Rust source: iced wants RGBA bytes, and the `image`
    crate is not a dependency, so the bytes become one escaped byte literal.
    One literal and not a list of numbers: rustfmt breaks a long numeric array
    over 16k lines and leaves a byte string alone."""
    lines = [
        "// Generated by assets/make-icon.py: run `python3 assets/make-icon.py`",
        "// after redrawing assets/wamt.png. Do not edit.",
        "",
        f"const WIDTH: u32 = {icon.width};",
        f"const HEIGHT: u32 = {icon.height};",
        "",
        "/// The small icon variant as RGBA, straight alpha.",
    ]
    raw = icon.convert("RGBA").tobytes()
    assert len(raw) == 4 * icon.width * icon.height
    lines.append('const RGBA: &[u8] = b"' + "".join(
        "\\x%02x" % b for b in raw) + '";')
    lines += [
        "",
        "/// The icon for `iced::window::Settings`, for the title bar and task bar.",
        "pub fn window_icon() -> Option<iced::window::Icon> {",
        "    iced::window::icon::from_rgba(RGBA.to_vec(), WIDTH, HEIGHT).ok()",
        "}",
        "",
        "#[cfg(test)]",
        "mod tests {",
        "    use super::*;",
        "",
        "    #[test]",
        "    fn the_bytes_are_the_square_they_claim() {",
        "        assert_eq!(RGBA.len(), 4 * WIDTH as usize * HEIGHT as usize);",
        "        assert!(window_icon().is_some());",
        "    }",
        "}",
        "",
    ]
    path.write_text("\n".join(lines))


def main():
    src = source()
    renders = {}
    for size in SIZES:
        box = small_crop(src) if size <= SMALL_UP_TO else full_crop(src)
        renders[size] = render(src, box, size)
        path = HERE / "icons" / f"{size}x{size}" / "wamt.png"
        path.parent.mkdir(parents=True, exist_ok=True)
        renders[size].save(path, "PNG", optimize=True)

    (HERE / "wamt.svg").write_text(svg(src, full_crop(src)))

    # NSIS and Windows want one .ico; sizes over 256 px are not used there.
    # Pillow picks each entry out of the images it is given by size, and needs
    # the largest of them as the image it is saving.
    entries = [renders[size] for size in SIZES if size <= 256]
    entries[-1].save(HERE / "wamt.ico", "ICO",
                     sizes=[im.size for im in entries],
                     append_images=entries[:-1], bitmap_format="bmp")

    # A title bar draws 16-24 px, so the window icon is the small variant.
    rust(render(src, small_crop(src), ICON_SIDE),
         HERE.parent / "crates" / "wamt-gui" / "src" / "icon.rs")

    sizes = ", ".join(f"{size}" for size in SIZES)
    print(f"wrote wamt.svg, icons/{sizes}, wamt.ico and src/icon.rs")


if __name__ == "__main__":
    main()
