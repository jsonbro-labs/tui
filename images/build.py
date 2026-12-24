#!/usr/bin/env python3
"""Makes the banner and the screenshots of the README.

    cargo build --release
    python3 images/build.py            # all of them
    python3 images/build.py diff       # only this one

The screenshots are what the app draws: it runs in tmux with the documents in examples/,
and the characters and colors on its screen are drawn again as an image. macOS only. Needs
`tmux`, `resvg`, `magick`, the fonts Archivo, IBM Plex Mono and Iosevka Nerd Font, and
https://github.com/jsonbro-labs/branding next to this repository.
"""
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import unicodedata
from concurrent.futures import ThreadPoolExecutor
from html import escape
from pathlib import Path

IMAGES = Path(__file__).resolve().parent
ROOT = IMAGES.parent
BRAND = ROOT.parent / "branding"
APP = ROOT / "target/release/jsonbro"
FONTS = Path.home() / "Library/Fonts"
ARCHIVO = FONTS / "Archivo-VariableFont_wdth,wght.ttf"
PLEX = FONTS / "IBMPlexMono-Medium.ttf"

INK, BLUE, SKY, WHITE, SLATE = "#0A192F", "#1667F2", "#6BA5FF", "#FFFFFF", "#4A5A70"
TAGLINE = "Format it. Picture it. Compare it."

# One cell of the terminal, in pixels.
CELL, LINE, FONT = 16.5, 36, 27.5
DARK = ("#cdd6f4", "#1e1e2e")

# --- Drawing -----------------------------------------------------------------


class Outlines:
    """Text as paths, so that an image does not depend on an installed font."""

    def __init__(self, folder):
        self.tool = folder / "outline"
        source = BRAND / "scripts/outline-text.swift"
        subprocess.run(["swiftc", "-O", source, "-o", self.tool], check=True)

    def text(self, text, x, y, size, fill, font=ARCHIVO, weight=500, tracking=-10):
        """Text with its baseline at y, and the left of its ink at x."""
        args = [self.tool, font, str(weight), "100", str(tracking), text]
        done = subprocess.run(args, check=True, capture_output=True, text=True)
        path = done.stdout.strip().split("\t")[1]
        if font == ARCHIVO:
            left = min(float(at) for at in re.findall(r"(-?[\d.]+) -?[\d.]+", path))
            x -= left * size / 1000
        return (
            f'<path fill="{fill}" d="{path}" '
            f'transform="translate({x:.2f} {y}) scale({size / 1000:.5f})"/>'
        )

    def mono(self, text, x, y, fill, size=60):
        """Text in the font for code, which keeps its cells."""
        return self.text(text, x, y, size, fill, PLEX, 500, 0)


def logo(x, y, height):
    """The white logo, and how wide it is."""
    svg = (BRAND / "logo/horizontal/jsonbro-horizontal-white.svg").read_text()
    wide, high = map(float, re.search(r'viewBox="0 0 ([\d.]+) ([\d.]+)"', svg).groups())
    inner = svg[svg.index(">") + 1 : svg.rindex("</svg>")]
    scale = height / high
    return f'<g transform="translate({x} {y}) scale({scale:.5f})">{inner}</g>', wide * scale


def render(name, svg, wide, high, keep=False):
    """Write an SVG as a PNG, and the SVG too if it is a source."""
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{wide}" height="{high}" '
        f'viewBox="0 0 {wide} {high}">{svg}</svg>\n'
    )
    png = IMAGES / f"{name}.png"
    with tempfile.TemporaryDirectory() as folder:
        source = IMAGES / f"{name}.svg" if keep else Path(folder) / "image.svg"
        source.write_text(svg)
        subprocess.run(["resvg", source, png], check=True)
    # Without a palette, flat colors stay as they are in the brand kit.
    subprocess.run(["magick", png, "-strip", "-define", "png:compression-level=9", png], check=True)
    print(png.relative_to(ROOT))


# --- The terminal ------------------------------------------------------------


def capture(commands, keys, size, theme, home):
    """What the last command has on its screen after these keys, with its colors."""
    for example in (ROOT / "examples").glob("*.*"):
        shutil.copy(example, home)
    config = home / "config.yaml"
    config.write_text(f"theme: {theme}\nicons: nerd\n")

    def tmux(*args):
        args = ["tmux", "-L", home.name, "-f", "/dev/null", *args]
        return subprocess.run(args, capture_output=True, text=True, check=True).stdout

    def screen():
        """The screen, once it has stopped changing."""
        before, deadline = None, time.time() + 15
        while time.time() < deadline:
            now = tmux("capture-pane", "-e", "-N", "-p", "-t", "app")
            if now == before and "Format" in now:
                return now
            before = now
            time.sleep(0.15)
        raise SystemExit(f"{commands[-1]} does not get ready:\n{before}")

    env = f"HOME={shlex.quote(str(home))} COLORTERM=truecolor"
    run = f"cd {shlex.quote(str(home))} && {env} {APP} --config {config.name}"
    wide, high = size
    try:
        for command in commands:
            files = command.removeprefix("jsonbro")
            tmux("new-session", "-d", "-s", "app", "-x", str(wide), "-y", str(high), run + files)
            tmux("set", "-g", "remain-on-exit", "on")
            seen = screen()
            for key in keys.split() if command == commands[-1] else []:
                tmux("send-keys", "-t", "app", key)
                seen = screen()
            tmux("kill-session", "-t", "app")
    finally:
        subprocess.run(["tmux", "-L", home.name, "kill-server"], capture_output=True)
    return seen


def cells(screen):
    """Every character with its column, row, colors, and whether it is bold."""
    front, back, bold, dim, swap = None, None, False, False, False
    for row, line in enumerate(screen.rstrip("\n").split("\n")):
        column = 0
        for codes, text in re.findall(r"\x1b\[([\d;]*)m|([^\x1b]+)", line):
            if text:
                for char in text:
                    colors = (back, front) if swap else (front, back)
                    yield column, row, char, *colors, bold, dim
                    column += 2 if unicodedata.east_asian_width(char) in "WF" else 1
                continue
            codes = [int(code or 0) for code in codes.split(";")]
            while codes:
                code = codes.pop(0)
                if code in (38, 48) and codes[:1] == [2]:
                    color = "#%02x%02x%02x" % tuple(codes[1:4])
                    codes = codes[4:]
                    front, back = (color, back) if code == 38 else (front, color)
                elif code == 0:
                    front, back, bold, dim, swap = None, None, False, False, False
                elif code == 1:
                    bold = True
                elif code == 2:
                    dim = True
                elif code == 7:
                    swap = True
                elif code == 22:
                    bold = dim = False
                elif code == 27:
                    swap = False
                elif code == 39:
                    front = None
                elif code == 49:
                    back = None
                else:
                    raise SystemExit(f"color code {code} is not known")


# From the middle of a cell to which of its sides: left, right, up, down.
LINES = {
    "─": "lr", "│": "ud", "╭": "rd", "╮": "ld", "╰": "ru", "╯": "lu",
    "├": "udr", "┤": "udl", "┬": "lrd", "┴": "lru", "┼": "lrud",
}  # fmt: skip


def shape(char, x, y, color):
    """Characters that have to meet the ones around them, as terminals draw them too."""
    w, h, r = CELL, LINE, CELL / 2
    cx, cy = x + w / 2, y + h / 2
    if char in "╭╮╰╯":
        side = x + w if char in "╭╰" else x
        end = y + h if char in "╭╮" else y
        turn = cy + r if char in "╭╮" else cy - r
        path = f"M{side} {cy}Q{cx} {cy} {cx} {turn}V{end}"
    elif char in LINES:
        ends = {"l": f"H{x}", "r": f"H{x + w}", "u": f"V{y}", "d": f"V{y + h}"}
        path = "".join(f"M{cx} {cy}{ends[side]}" for side in LINES[char])
    elif char == "┃":
        return f'<path stroke="{color}" stroke-width="5" d="M{cx} {y}V{y + h}"/>'
    elif char == "▌":
        return f'<rect x="{x}" y="{y}" width="{w / 2}" height="{h}" fill="{color}"/>'
    elif char in "\ue0b6\ue0b4":
        edge, sweep = (x + w + 1, 0) if char == "\ue0b6" else (x - 1, 1)
        return f'<path fill="{color}" d="M{edge} {y}A{w} {h / 2} 0 0 {sweep} {edge} {y + h}Z"/>'
    else:
        return None
    return f'<path fill="none" stroke="{color}" stroke-width="2" stroke-linecap="square" d="{path}"/>'


def terminal(screen, x, y, text, back):
    """Draw a captured screen with its top left at (x, y)."""
    behind, front = [], []
    for column, row, char, color, fill, bold, dim in cells(screen):
        left, top = round(x + column * CELL, 2), y + row * LINE
        if fill and fill != back:
            # A little wider, or a line shows between two cells.
            behind.append(f'<rect x="{left}" y="{top}" width="{CELL + 0.4}" height="{LINE}" fill="{fill}"/>')
        if char == " ":
            continue
        color = color or text
        drawn = shape(char, left, top, color)
        if drawn is None:
            icon = "\ue000" <= char <= "\uf8ff"
            family = "Iosevka NFM" if icon else "IBM Plex Mono"
            size = FONT * 1.2 if icon else FONT
            drawn = (
                f'<text x="{left + CELL / 2}" y="{top + 26 + icon}" text-anchor="middle" fill="{color}" '
                f'font-family="{family}" font-size="{size}" font-weight="{600 if bold else 400}" '
                f'opacity="{0.7 if dim else 1}">{escape(char)}</text>'
            )
        front.append(drawn)
    return "".join(behind + front)


# --- The images --------------------------------------------------------------


def banner(outlines, _):
    """The same as the banners of the other repositories, but for what is on the right."""
    mark, _ = logo(120, 168, 150)
    parts = [
        f'<rect width="2172" height="724" fill="{INK}"/>',
        mark,
        outlines.text("for the terminal", 120, 436, 68, WHITE),
        outlines.text(TAGLINE, 120, 542, 54, SKY),
        f'<rect x="1012" y="72" width="1040" height="580" rx="28" fill="{WHITE}"/>',
        f'<path fill="{BLUE}" d="M1012 212V100a28 28 0 0 1 28 -28H2024a28 28 0 0 1 28 28V212Z"/>',
        outlines.mono("{id:42,paid:True,city:'Rome", 1046, 157, WHITE),
        # A card of the graph, with its title in the frame.
        f'<path fill="none" stroke="{SKY}" stroke-width="6" stroke-linejoin="round" d="M1110 268H1090'
        f'a24 24 0 0 0 -24 24V560a24 24 0 0 0 24 24H1604a24 24 0 0 0 24 -24V292a24 24 0 0 0 -24 -24H1202"/>',
        outlines.mono("$", 1138, 287, INK),
    ]
    for row, (key, value) in enumerate([("id", "42"), ("paid", "true"), ("city", '"Rome"')]):
        y = 367 + row * 80
        parts += [outlines.mono(key, 1118, y, BLUE), outlines.mono(value, 1334, y, INK)]
    # The three views, as they are in the header of the app.
    parts.append(f'<rect x="1688" y="390" width="328" height="84" rx="42" fill="{BLUE}"/>')
    for row, name in enumerate(["Format", "Visual", "Diff"]):
        y, on = 367 + row * 80, name == "Visual"
        parts.append(outlines.mono(str(row + 1), 1718, y + 5, WHITE if on else SKY))
        parts.append(outlines.mono(name, 1782, y + 5, WHITE if on else SLATE))
    render("banner", "".join(parts), 2172, 724, keep=True)


def page(outlines, name, title, about, inside):
    """The frame all screenshots have: a title, the logo, and a window."""
    mark, _ = logo(1614, 98, 96)
    svg = (
        f'<clipPath id="window"><rect x="72" y="280" width="2028" height="1284" rx="28"/></clipPath>'
        f'<rect width="2172" height="1636" fill="{INK}"/>{mark}'
        f"{outlines.text(title, 70, 150, 92, WHITE, weight=600)}{outlines.text(about, 70, 222, 48, SKY)}{inside}"
    )
    render(name, svg, 2172, 1636)


def shot(name, title, about, commands, keys):
    """A window with the app in it, and the command that opened it."""

    def make(outlines, folder):
        home = folder / name
        home.mkdir()
        screen = capture(commands, keys, (120, 33), "catppuccin-mocha", home)
        page(
            outlines,
            name,
            title,
            about,
            f'<g clip-path="url(#window)"><rect x="72" y="280" width="2028" height="1284" fill="{DARK[1]}"/>'
            f'<rect x="72" y="280" width="2028" height="16" fill="{BLUE}"/>'
            f'{outlines.mono("$", 98, 340, "#89b4fa", 27.5)}{outlines.mono(commands[-1], 131, 340, DARK[0], 27.5)}'
            f"{terminal(screen, 96, 364, *DARK)}</g>",
        )

    return make


def themes(outlines, folder):
    """The same document in every theme."""
    looks = [
        ("catppuccin-mocha", *DARK),
        ("gruvbox-dark", "#ebdbb2", "#282828"),
        ("dracula", "#f8f8f2", "#282a36"),
        ("github-light", "#1f2328", "#ffffff"),
    ]

    def one(at):
        name, text, back = looks[at]
        home = folder / f"themes-{name}"
        home.mkdir()
        screen = capture([ORDER], "2 j j j j j j", (59, 16), name, home)
        x, y = 72 + at % 2 * 1024, 280 + at // 2 * 652
        return (
            f'<clipPath id="theme{at}"><rect x="{x}" y="{y}" width="1004" height="632" rx="20"/></clipPath>'
            f'<g clip-path="url(#theme{at})"><rect x="{x}" y="{y}" width="1004" height="632" fill="{back}"/>'
            f'{outlines.mono("theme: " + name, x + 24, y + 36, text, 24)}'
            f"{terminal(screen, x + 15, y + 54, text, back)}</g>"
        )

    with ThreadPoolExecutor() as pool:
        inside = "".join(pool.map(one, range(4)))
    page(outlines, "themes", "Make it yours.", "Four themes, or your terminal's own colors.", inside)


BROKEN = "jsonbro needs-repair.json"
ORDER = "jsonbro order.json"
BOTH = "jsonbro order.json order-shipped.json"
ALL = {
    "banner": banner,
    "format": shot("format", "Format it.", "Broken JSON in, clean JSON out.", [BROKEN], "s r j j"),
    "visual": shot("visual", "Picture it.", "As a tree, beside its source.", [ORDER], "2 j j j j j j"),
    "graph": shot("graph", "Picture it.", "As a graph of cards and links.", [ORDER], "2 t z - - j l j j j j j Space j j j Space j Space k k k k k"),
    "diff": shot("diff", "Compare it.", "Every change, listed by path.", [BOTH], "a a x"),
    "history": shot(
        "history",
        "Find it again.",
        "Recent files and history, one key away.",
        ["jsonbro events.ndjson", BROKEN, BOTH, ORDER],
        "H p",
    ),
    "themes": themes,
}


def main():
    names = sys.argv[1:] or list(ALL)
    unknown = set(names) - set(ALL)
    if unknown:
        raise SystemExit(f"There is no {', '.join(unknown)}. There are {', '.join(ALL)}.")
    with tempfile.TemporaryDirectory(prefix="jsonbro-") as folder:
        folder = Path(os.path.realpath(folder))
        outlines = Outlines(folder)
        with ThreadPoolExecutor(4) as pool:
            list(pool.map(lambda name: ALL[name](outlines, folder), names))


if __name__ == "__main__":
    main()
