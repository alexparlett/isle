#!/usr/bin/env python3
"""Cut data/words/en.txt from wordfreq's English list.

    tools/words.py WHEEL         the wordfreq wheel, as `pip download --no-deps wordfreq` saves it

Words of letters alone, most frequent first, the first fifty thousand after
data/words/en-excluded.txt is taken out. Reads the wheel without installing it.
"""
import gzip
import pathlib
import struct
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
WORDS = ROOT / "data" / "words"
LIMIT = 50_000


def unpack(b, i=0):
    """One msgpack value from b at i: the subset wordfreq's cBpack files use."""
    t = b[i]
    if t <= 0x7F:
        return t, i + 1
    if 0x80 <= t <= 0x8F:
        return unmap(b, i + 1, t & 0x0F)
    if 0x90 <= t <= 0x9F:
        return unarr(b, i + 1, t & 0x0F)
    if 0xA0 <= t <= 0xBF:
        n = t & 0x1F
        return b[i + 1:i + 1 + n].decode(), i + 1 + n
    if t == 0xC0:
        return None, i + 1
    if t in (0xC2, 0xC3):
        return t == 0xC3, i + 1
    if t == 0xCC:
        return b[i + 1], i + 2
    if t == 0xCD:
        return struct.unpack(">H", b[i + 1:i + 3])[0], i + 3
    if t in (0xD9, 0xDA, 0xDB):
        width = {0xD9: 1, 0xDA: 2, 0xDB: 4}[t]
        n = int.from_bytes(b[i + 1:i + 1 + width], "big")
        start = i + 1 + width
        return b[start:start + n].decode(), start + n
    if t in (0xDC, 0xDD):
        width = 2 if t == 0xDC else 4
        return unarr(b, i + 1 + width, int.from_bytes(b[i + 1:i + 1 + width], "big"))
    if t == 0xDE:
        return unmap(b, i + 3, struct.unpack(">H", b[i + 1:i + 3])[0])
    raise ValueError(f"msgpack type {t:#x} at {i}")


def unarr(b, i, n):
    out = []
    for _ in range(n):
        v, i = unpack(b, i)
        out.append(v)
    return out, i


def unmap(b, i, n):
    out = {}
    for _ in range(n):
        k, i = unpack(b, i)
        v, i = unpack(b, i)
        out[k] = v
    return out, i


def excluded():
    words, stems = set(), []
    for line in (WORDS / "en-excluded.txt").read_text().splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if line.endswith("*"):
            stems.append(line[:-1])
        else:
            words.add(line)
    return lambda w: w in words or any(w.startswith(s) for s in stems)


def english(w):
    """Lowercase Latin letters, accented ones included."""
    return w.isalpha() and all("a" <= c <= "z" or "à" <= c <= "ÿ" for c in w)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    data = gzip.decompress(zipfile.ZipFile(sys.argv[1]).read("wordfreq/data/large_en.msgpack.gz"))
    pack, _ = unpack(data)
    if pack[0] != {"format": "cB", "version": 1}:
        sys.exit(f"unexpected header {pack[0]}")
    drop = excluded()
    words, seen = [], set()
    for bin_ in pack[1:]:
        for w in bin_:
            if english(w) and not drop(w) and w not in seen:
                seen.add(w)
                words.append(w)
        if len(words) >= LIMIT:
            break
    (WORDS / "en.txt").write_text("\n".join(words[:LIMIT]) + "\n")
    print(f"{min(len(words), LIMIT)} words", file=sys.stderr)


if __name__ == "__main__":
    main()
