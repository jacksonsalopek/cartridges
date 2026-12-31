"""Install the native desktop app without modifying the GTK app or library."""

import argparse
import filecmp
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile
import time

APP = "io.github.jsalopek.Cartridges"
ROOT = Path(__file__).resolve().parents[1]
PACKAGING = ROOT / "packaging"
HICOLOR = Path("icons/hicolor")
RELEASE = ROOT / "target/release/cartridges"
LIBRARY = ROOT / ".library"
MARKER = "# Managed by the Cartridges native installer"


def desktop_string(value, *, executable=False):
    """Quote Exec arguments before the desktop entry's own string escaping."""
    text = str(value)
    if any(ord(c) < 32 for c in text):
        raise ValueError("Use a directory without control characters")
    if executable:
        text = '"' + "".join(
            "\\" + c if c in '\\"$`' else c for c in text
        ).replace("%", "%%") + '"'
    return text.replace("\\", "\\\\")


def publish(dest, content, mode):
    # A running build keeps its inode. Readers always see a complete file.
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as directory:
        tmp = Path(directory) / dest.name
        if isinstance(content, Path):
            shutil.copyfile(content, tmp)
            if not filecmp.cmp(content, tmp, shallow=False):
                raise OSError(f"Copy failed verification for {dest}")
        else:
            tmp.write_text(content, encoding="utf-8")
        tmp.chmod(mode)
        tmp.replace(dest)


def refresh_icons(theme):
    if theme.is_dir():
        # Invalidate lookups even if only files deep inside the theme changed.
        os.utime(theme)
        if (theme / "icon-theme.cache").exists() and shutil.which("gtk-update-icon-cache"):
            subprocess.run(["gtk-update-icon-cache", "-f", "-t", theme], check=True)


def current_gui(binary):
    """The desktop acquires an exclusive flock on the active library."""
    db = LIBRARY / "data/library.sqlite3"
    if not db.is_file():
        return None
    info = db.stat()
    device = (os.major(info.st_dev), os.minor(info.st_dev), info.st_ino)
    for line in Path("/proc/locks").read_text().splitlines():
        fields = line.split()
        if len(fields) < 6 or fields[1:4] != ["FLOCK", "ADVISORY", "WRITE"]:
            continue
        major, minor, inode = fields[5].split(":")
        if (int(major, 16), int(minor, 16), int(inode)) != device:
            continue
        pid = int(fields[4])
        try:
            if binary.samefile(f"/proc/{pid}/exe"):
                return pid
        except FileNotFoundError:
            continue
        raise OSError("Close the other window using this library, then run make refresh-gui again.")
    return None


def start(desktop, binary):
    if not os.getenv("WAYLAND_DISPLAY") and not os.getenv("DISPLAY"):
        raise OSError("Open Cartridges (Native) from your desktop session.")
    if current_gui(binary) is None:
        subprocess.run(["gio", "launch", desktop], check=True)
    for _ in range(100):
        pid = current_gui(binary)
        if pid:
            time.sleep(0.5)
            if current_gui(binary) == pid:
                print(f"Verified Cartridges (Native) running with this library (PID {pid}).")
                return
        time.sleep(0.1)
    raise OSError("No running GUI could be verified. Run cartridges-native in a desktop terminal for details.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--local", action="store_true", help="Install under target/local")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--start", action="store_true")
    mode.add_argument("--remove", action="store_true")
    args = parser.parse_args()
    prefix = ROOT / "target/local" if args.local else Path.home() / ".local"
    data = Path(os.environ.get("XDG_DATA_HOME", ""))
    if args.local or not data.is_absolute():
        data = prefix / "share"
    launcher = prefix / "bin/cartridges-native"
    binary = prefix / "libexec" / APP / "cartridges"
    desktop = data / "applications" / (APP + ".desktop")
    icons = {
        data / path.relative_to(PACKAGING): path
        for path in (PACKAGING / HICOLOR).glob("*/apps/*")
        if path.name in (APP + ".png", APP + ".svg", APP + "-symbolic.svg")
    }
    if not icons:
        raise OSError("Missing desktop icons")
    # Older managed entries used a single absolute pixmap path.
    pixmap = data / "pixmaps" / (APP + ".png")
    legacy = (not desktop.is_symlink() and desktop.is_file()
              and f"Icon={desktop_string(pixmap)}" in desktop.read_text().splitlines())
    files = [desktop, launcher, binary, *icons]
    if legacy:
        files.append(pixmap)
    for item in files:
        if item.is_symlink() or (item.exists() and not item.is_file()):
            raise OSError(f"Refusing to replace {item}")
    for item, owned in [(launcher, [binary]), (desktop, icons)]:
        if item.exists():
            with item.open("rb") as stream:
                if MARKER.encode() not in stream.read(256).splitlines():
                    raise OSError(f"Unmanaged file already exists at {item}")
        if not item.exists() or (item == desktop and legacy):
            for path in owned:
                if path.exists():
                    raise OSError(f"Unmanaged file already exists at {path}")

    if args.remove:
        has_icons = any(path.exists() for path in icons)
        for item in files:
            item.unlink(missing_ok=True)
        if has_icons:
            refresh_icons(data / HICOLOR)
        print(f"Removed the native app. Library retained at {LIBRARY}")
        return

    # Absolute paths work even if the compositor has a minimal PATH.
    wrapper = f"""#!/bin/sh
{MARKER}
unset CARTRIDGES_FIXTURE CARTRIDGES_DEMO_FRIENDS
exec {shlex.quote(str(binary))} --library-dir {shlex.quote(str(LIBRARY))} "$@"
"""
    template = (PACKAGING / (APP + ".desktop")).read_text()
    entry = template.replace("[Desktop Entry]", f"[Desktop Entry]\n{MARKER}")
    entry = entry.replace("Name=Cartridges\n", "Name=Cartridges (Native)\n")
    entry = entry.replace("Exec=cartridges\n", f"Exec=/bin/sh {desktop_string(launcher, executable=True)}\n")
    if args.local:
        # target/local is outside the desktop's icon search path.
        icon = data / HICOLOR / "scalable/apps" / (APP + ".svg")
        entry = entry.replace(f"Icon={APP}\n", f"Icon={desktop_string(icon)}\n")
    if shutil.which("desktop-file-validate"):
        with tempfile.TemporaryDirectory() as tmp:
            check = Path(tmp) / desktop.name
            check.write_text(entry)
            subprocess.run(["desktop-file-validate", check], check=True)

    if not binary.exists() or not filecmp.cmp(RELEASE, binary, shallow=False):
        publish(binary, RELEASE, 0o755)
    publish(launcher, wrapper, 0o755)
    for dest, source in icons.items():
        publish(dest, source, 0o644)
    publish(desktop, entry, 0o644)
    if legacy:
        pixmap.unlink(missing_ok=True)
    refresh_icons(data / HICOLOR)
    subprocess.run([launcher, "--help"], check=True, stdout=subprocess.DEVNULL)
    print(f"Installed Cartridges (Native) at {launcher}\nLibrary: {LIBRARY}", flush=True)
    if args.start:
        start(desktop, binary)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
