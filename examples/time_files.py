"""The files the Time workflow gives examples/time.rs: kento's bench originals, one a picture, and three made progressive.

    python3 -I -B examples/time_files.py <kento checkout> <folder>

kento's bench/originals.py fetches each original and checks its SHA-256. A museum may serve another file of the same
picture, one that originals.py accepts but Stage 6 didn't time: the Met's great-wave is now progressive, with metadata.
Such a file is rebuilt into the recorded one where `jpegtran -copy none` makes it, with or without `-optimize`, once the
JFIF segment jpegtran adds is cut out again; else it is timed as it is and marked. Prints a Markdown table of each file
and where it came from. jpegtran must be on the path.
"""
import hashlib
import subprocess
import sys
from pathlib import Path

PROGRESSIVE = ("great-wave", "mona-lisa", "glittering-sea")


def rebuilt(data: bytes, want: str) -> bytes | None:
    """The recorded file, if jpegtran makes it from `data`."""
    for options in ([], ["-optimize"]):
        made = subprocess.run(["jpegtran", "-copy", "none", *options], input=data, capture_output=True, check=True)
        out = made.stdout
        if out[2:6] == b"\xff\xe0\x00\x10" and out[6:11] == b"JFIF\0":
            out = out[:2] + out[20:]
        if hashlib.sha256(out).hexdigest() == want:
            return out
    return None


def main(kento: Path, folder: Path) -> None:
    sys.path.insert(0, str(kento / "bench"))
    import originals

    folder.mkdir(parents=True, exist_ok=True)
    print("| File | SHA-256 | Source |\n| --- | --- | --- |")
    seen = set()
    for art in originals.chosen([]):
        path = originals.original(art)
        if art["sha256"] in seen or path.name in seen:
            continue   # the three takiyasha crops share one original
        seen.update((art["sha256"], path.name))
        data, source = path.read_bytes(), "as recorded"
        if path.name != art["sha256"]:
            restored = rebuilt(data, art["sha256"])
            if restored:
                data, source = restored, f"rebuilt from the museum's other file, `{path.name[:12]}…`"
            else:
                source = f"**the museum's other file, `{path.name[:12]}…`, not the one Stage 6 timed**"
        target = folder / f"{art['name']}.jpg"
        target.write_bytes(data)
        print(f"| `{target.name}` | `{hashlib.sha256(data).hexdigest()[:12]}…` | {source} |")
    for name in PROGRESSIVE:
        made = subprocess.run(["jpegtran", "-progressive", folder / f"{name}.jpg"], capture_output=True, check=True)
        (folder / f"{name}-progressive.jpg").write_bytes(made.stdout)
        print(f"| `{name}-progressive.jpg` | `{hashlib.sha256(made.stdout).hexdigest()[:12]}…` | "
              f"`jpegtran -progressive` of `{name}.jpg` |")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
