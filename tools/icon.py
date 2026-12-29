"""Makes src/icon/versesquawk.ico, .res and .rgba from the drawings beside them. Needs Inkscape.

The .res is what the linker puts into the programs, so building them needs no resource compiler.
Usage: python tools/icon.py
"""
import pathlib, struct, subprocess, tempfile, zlib

HERE = pathlib.Path(__file__).resolve().parent.parent / "src/icon"
SIZES = [16, 20, 24, 32, 48, 64, 128, 256]


def picture(size, folder):
    """Up to 24 pixels the lines have to be fewer and thicker."""
    out = pathlib.Path(folder) / f"{size}.png"
    drawing = HERE / ("small.svg" if size <= 24 else "icon.svg")
    subprocess.run(["inkscape", str(drawing), "--export-type=png", f"--export-filename={out}", "-w", str(size), "-h", str(size)], check=True, capture_output=True)
    return out.read_bytes()


def pixels(png):
    """The RGBA values of a PNG with 8 bits and no interlacing."""
    at, data = 8, b""
    while at < len(png):
        length, kind = struct.unpack(">I4s", png[at:at + 8])
        body = png[at + 8:at + 8 + length]
        if kind == b"IHDR":
            width, height, depth, colour, _, _, interlaced = struct.unpack(">IIBBBBB", body)
            assert (depth, colour, interlaced) == (8, 6, 0), "another kind of PNG"
        if kind == b"IDAT":
            data += body
        at += length + 12
    data, stride, rows, before = zlib.decompress(data), width * 4, [], bytes(width * 4)
    for y in range(height):
        how, row = data[y * (stride + 1)], bytearray(data[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a, b, c = (row[i - 4] if i >= 4 else 0), before[i], (before[i - 4] if i >= 4 else 0)
            p = a + b - c
            paeth = min((abs(p - a), 0, a), (abs(p - b), 1, b), (abs(p - c), 2, c))[2]
            row[i] = (row[i] + [0, a, b, (a + b) // 2, paeth][how]) & 255
        rows.append(bytes(row))
        before = row
    return b"".join(rows)


def resource(kind, name, data, flags=0x1010):
    head = struct.pack("<HHHHIHHII", 0xFFFF, kind, 0xFFFF, name, 0, flags, 0, 0, 0)
    return struct.pack("<II", len(data), 8 + len(head)) + head + data + bytes(-len(data) % 4)


with tempfile.TemporaryDirectory() as folder:
    pngs = [picture(size, folder) for size in SIZES]
entry = lambda size, png: struct.pack("<BBBBHHI", size % 256, size % 256, 0, 0, 1, 32, len(png))
at, table = 6 + 16 * len(SIZES), b""
for size, png in zip(SIZES, pngs):
    table += entry(size, png) + struct.pack("<I", at)
    at += len(png)
(HERE / "versesquawk.ico").write_bytes(struct.pack("<HHH", 0, 1, len(SIZES)) + table + b"".join(pngs))
res = struct.pack("<IIHHHHIHHII", 0, 32, 0xFFFF, 0, 0xFFFF, 0, 0, 0, 0, 0, 0)  # every such file begins with an empty one
for i, png in enumerate(pngs):
    res += resource(3, i + 1, png)
group = struct.pack("<HHH", 0, 1, len(SIZES)) + b"".join(entry(size, png) + struct.pack("<H", i + 1) for i, (size, png) in enumerate(zip(SIZES, pngs)))
(HERE / "versesquawk.res").write_bytes(res + resource(14, 1, group, 0x1030))
(HERE / "versesquawk.rgba").write_bytes(pixels(pngs[SIZES.index(64)]))
print("made", ", ".join(map(str, SIZES)))
