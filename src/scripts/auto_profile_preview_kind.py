"""Which embedded previews a global Auto fit cannot be measured against.

Google's HDR+ pipeline writes its DNGs from a merged burst and embeds a preview
that went through its own local tone mapping: one region's brightness depends
on its neighbourhood. Auto fits one global curve and LUT, so no correct render
can match such a preview. The gate reports those files as not comparable,
never as a pass (#5000, #6482).
"""

import struct
from pathlib import Path

LOCALLY_TONE_MAPPED_SOFTWARE = ("HDR+",)
SOFTWARE_TAG = 305
ASCII = 2


def ifd0_software(raw):
    """IFD0 Software of a TIFF-based RAW, or None when it has none."""
    with Path(raw).open("rb") as source:
        header = source.read(8)
        if len(header) < 8 or header[:2] not in (b"II", b"MM"):
            return None
        order = "<" if header[:2] == b"II" else ">"
        magic, offset = struct.unpack(order + "HI", header[2:])
        if magic != 42:
            return None
        source.seek(offset)
        count_bytes = source.read(2)
        if len(count_bytes) < 2:
            return None
        (count,) = struct.unpack(order + "H", count_bytes)
        entries = source.read(12 * count)
        for index in range(len(entries) // 12):
            tag, kind, length, value = struct.unpack(
                order + "HHI4s", entries[12 * index : 12 * index + 12]
            )
            if tag != SOFTWARE_TAG or kind != ASCII:
                continue
            if length <= 4:
                text = value[:length]
            else:
                source.seek(struct.unpack(order + "I", value)[0])
                text = source.read(length)
            return text.split(b"\0")[0].decode("ascii", "replace").strip()
    return None


def locally_tone_mapped(raw):
    """The reason a RAW's embedded preview is locally tone-mapped, else None."""
    software = ifd0_software(raw)
    if software and software.startswith(LOCALLY_TONE_MAPPED_SOFTWARE):
        return (
            f"embedded preview is locally tone-mapped (IFD0 Software {software!r}); "
            "a global Auto fit cannot match it"
        )
    return None
