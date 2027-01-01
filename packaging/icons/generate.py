#!/usr/bin/env python3
"""Generate platform app icons from the single brand mark in app.svg.

Pure Python standard library: renders the SVG geometry with analytic
anti-aliasing and writes PNG, Windows ICO and macOS ICNS containers.

The source geometry is the exact mark used in the web header: a dark-green
rounded square with the mint Ant Design DatabaseOutlined glyph.
"""

from __future__ import annotations

import math
import re
import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent
SVG = ROOT / "app.svg"

# Ant Design DatabaseOutlined uses viewBox "64 64 896 896"; the web header
# renders it at 20px inside a 38px brand mark.
GLYPH_SIZE = 64.0 * 20.0 / 38.0
GLYPH_OFFSET = (64.0 - GLYPH_SIZE) / 2.0
GLYPH_SCALE = GLYPH_SIZE / 896.0


def read_colors() -> tuple[tuple[int, int, int], tuple[int, int, int]]:
    text = SVG.read_text(encoding="utf-8")
    fill = re.search(r'fill="(#[0-9a-fA-F]{6})"', text)
    glyph = re.search(r'fill="(#[0-9a-fA-F]{6})"', text[fill.end() :]) if fill else None
    if not fill or not glyph:
        raise ValueError("app.svg 缺少背景/前景颜色")
    return hex_rgb(fill.group(1)), hex_rgb(glyph.group(1))


def hex_rgb(value: str) -> tuple[int, int, int]:
    return tuple(int(value[i : i + 2], 16) for i in (1, 3, 5))


def clamp01(value: float) -> float:
    return 0.0 if value < 0.0 else (1.0 if value > 1.0 else value)


def t(unit: float) -> float:
    return GLYPH_OFFSET + unit * GLYPH_SCALE


def s(unit: float) -> float:
    return unit * GLYPH_SCALE


def sd_round_rect(
    px: float, py: float, cx: float, cy: float, hw: float, hh: float, r: float
) -> float:
    qx = abs(px - cx) - (hw - r)
    qy = abs(py - cy) - (hh - r)
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r


def render(size: int, rounded: bool = True) -> bytes:
    bg_rgb, fg_rgb = read_colors()
    scale = size / 64.0
    bg_radius = 16.0 if rounded else 0.0

    # DatabaseOutlined geometry in the 896x896 icon space.
    frame = (t(160), t(64), t(864), t(960), s(32))
    holes = [
        (t(232), t(y0), t(792), t(y1))
        for y0, y1 in ((136, 344), (408, 616), (680, 888))
    ]
    dots = [(t(344), t(cy), s(40)) for cy in (240, 512, 784)]

    out = bytearray(size * size * 4)
    for iy in range(size):
        py = (iy + 0.5) / scale
        for ix in range(size):
            px = (ix + 0.5) / scale
            bg_a = clamp01(0.5 - sd_round_rect(px, py, 32.0, 32.0, 32.0, 32.0, bg_radius) * scale)

            outer = clamp01(
                0.5
                - sd_round_rect(
                    px, py,
                    (frame[0] + frame[2]) / 2, (frame[1] + frame[3]) / 2,
                    (frame[2] - frame[0]) / 2, (frame[3] - frame[1]) / 2,
                    frame[4],
                ) * scale
            )
            hole_cov = max(
                clamp01(
                    0.5
                    - sd_round_rect(
                        px, py,
                        (x0 + x1) / 2, (y0 + y1) / 2,
                        (x1 - x0) / 2, (y1 - y0) / 2,
                        0.0,
                    ) * scale
                )
                for x0, y0, x1, y1 in holes
            )
            dot_cov = max(
                clamp01(0.5 - (math.hypot(px - cx, py - cy) - r) * scale)
                for cx, cy, r in dots
            )
            fg_a = max(outer * (1.0 - hole_cov), dot_cov)

            out_a = fg_a + bg_a * (1.0 - fg_a)
            idx = (iy * size + ix) * 4
            if out_a <= 0.0:
                continue
            bg_part = bg_a * (1.0 - fg_a)
            for channel in range(3):
                out[idx + channel] = round((fg_rgb[channel] * fg_a + bg_rgb[channel] * bg_part) / out_a)
            out[idx + 3] = round(out_a * 255.0)
    return bytes(out)


def png_chunk(tag: bytes, payload: bytes) -> bytes:
    return struct.pack(">I", len(payload)) + tag + payload + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF)


def encode_png(size: int, rgba: bytes) -> bytes:
    raw = b"".join(b"\x00" + rgba[y * size * 4 : (y + 1) * size * 4] for y in range(size))
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + png_chunk(b"IDAT", zlib.compress(raw, 9))
        + png_chunk(b"IEND", b"")
    )


def encode_ico(images: list[tuple[int, bytes]]) -> bytes:
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries = bytearray()
    payload = bytearray()
    for size, png in images:
        dim = 0 if size >= 256 else size
        entries.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(png), offset))
        payload.extend(png)
        offset += len(png)
    return header + bytes(entries) + bytes(payload)


def encode_icns(images: list[tuple[bytes, bytes]]) -> bytes:
    body = bytearray()
    for tag, png in images:
        body.extend(tag)
        body.extend(struct.pack(">I", 8 + len(png)))
        body.extend(png)
    return b"icns" + struct.pack(">I", 8 + len(body)) + bytes(body)


def main() -> None:
    cache: dict[tuple[int, bool], bytes] = {}

    def png_for(size: int, rounded: bool = True) -> bytes:
        key = (size, rounded)
        if key not in cache:
            cache[key] = encode_png(size, render(size, rounded))
        return cache[key]

    # Windows: multi-resolution PNG-in-ICO, 256 encoded as 0 dimension.
    win_dir = ROOT / "windows"
    win_dir.mkdir(exist_ok=True)
    win_sizes = [16, 24, 32, 48, 64, 128, 256]
    (win_dir / "app.ico").write_bytes(encode_ico([(size, png_for(size)) for size in win_sizes]))

    # macOS: full-bleed square background (AppKit applies the rounded mask),
    # including @2x Retina variants.
    mac_dir = ROOT / "macos"
    mac_dir.mkdir(exist_ok=True)
    icns_types = [
        (b"icp4", 16), (b"icp5", 32), (b"icp6", 64),
        (b"ic07", 128), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024),
        (b"ic11", 64), (b"ic12", 128), (b"ic13", 512), (b"ic14", 1024),
    ]
    (mac_dir / "AppIcon.icns").write_bytes(
        encode_icns([(tag, png_for(size, rounded=False)) for tag, size in icns_types])
    )

    # Linux: freedesktop hicolor icon theme sizes + desktop entry.
    linux_dir = ROOT / "linux"
    for size in [16, 32, 48, 64, 128, 256, 512]:
        target = linux_dir / "hicolor" / f"{size}x{size}" / "apps"
        target.mkdir(parents=True, exist_ok=True)
        (target / "dbmaner.png").write_bytes(png_for(size))
    (linux_dir / "dbmaner.png").write_bytes(png_for(512))
    (linux_dir / "dbmaner.desktop").write_text(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Name=dbManer\n"
        "GenericName=Database Structure Browser\n"
        "Comment=本地数据库结构浏览器\n"
        "Exec=dbManer\n"
        "Icon=dbmaner\n"
        "Terminal=false\n"
        "Categories=Development;Database;\n"
        "StartupNotify=false\n",
        encoding="utf-8",
    )

    print("generated: windows/app.ico, macos/AppIcon.icns, linux/hicolor/*, linux/dbmaner.png, linux/dbmaner.desktop")


if __name__ == "__main__":
    main()
