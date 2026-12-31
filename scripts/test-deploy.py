"""Run the installer and a harmless GIO handoff in a disposable user account."""
import fcntl
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

sys.dont_write_bytecode = True
import deploy


def run_tests(root):
    home = root / "Test user's home 100%"
    data = home / "Local data"
    env = dict(os.environ, HOME=str(home), XDG_DATA_HOME=str(data),
               XDG_CONFIG_HOME=str(home / "config"), XDG_CACHE_HOME=str(home / "cache"),
               DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent", CARTRIDGES_FIXTURE="test",
               CARTRIDGES_DEMO_FRIENDS="1")
    project = root / "Test checkout's games"
    for folder in ["target/release", "scripts", ".library/data"]:
        (project / folder).mkdir(parents=True)
    shutil.copyfile(deploy.ROOT / "scripts/deploy.py", project / "scripts/deploy.py")
    shutil.copytree(deploy.PACKAGING, project / "packaging")
    source = project / "target/release/cartridges"
    shutil.copyfile(deploy.RELEASE, source)

    def install(*args, success=True):
        proc = subprocess.run([sys.executable, project / "scripts/deploy.py", *args],
                              env=env, capture_output=True, text=True)
        assert (proc.returncode == 0) == success, proc.stderr

    launcher = home / ".local/bin/cartridges-native"
    binary = home / ".local/libexec" / deploy.APP / "cartridges"
    desktop = data / "applications" / (deploy.APP + ".desktop")
    theme = data / deploy.HICOLOR
    icons = [theme / f"{n}x{n}/apps/{deploy.APP}.png"
             for n in (16, 22, 24, 32, 36, 48, 64, 72, 96, 128, 192, 256, 512)]
    scalable = theme / "scalable/apps" / (deploy.APP + ".svg")
    icons.extend([scalable, theme / "symbolic/apps" / (deploy.APP + "-symbolic.svg")])
    gtk = data / "applications/page.kramo.Cartridges.desktop"
    gtk.parent.mkdir(parents=True)
    gtk.write_text("preserve")
    # Exercise an upgrade from the old single-pixmap desktop entry.
    pixmap = data / "pixmaps" / (deploy.APP + ".png")
    pixmap.parent.mkdir()
    pixmap.write_bytes(b"old icon")
    desktop.write_text(f"[Desktop Entry]\n{deploy.MARKER}\nIcon={pixmap}\n")
    install()
    assert not pixmap.exists()
    assert f"Icon={deploy.APP}" in desktop.read_text().splitlines()
    install()
    for icon in icons:
        assert icon.read_bytes() == (deploy.PACKAGING / icon.relative_to(data)).read_bytes()
    install("--local")
    local_data = project / "target/local/share"
    local_icon = local_data / scalable.relative_to(data)
    local_entry = local_data / desktop.relative_to(data)
    assert local_icon.is_file() and f"Icon={local_icon}" in local_entry.read_text().splitlines()
    install("--local", "--remove")
    assert not local_icon.exists()
    subprocess.run(["cmp", source, binary], check=True)
    subprocess.run(["desktop-file-validate", desktop], check=True)
    subprocess.run([launcher, "--scan"], check=True, env=env, stdout=subprocess.DEVNULL)
    # Exercise desktop Exec parsing, the launcher, arguments and paths with
    # spaces, apostrophes and a percent sign without starting a real window.
    source.write_text("""#!/bin/sh
set -eu
if [ "${3:-}" = --help ]; then exit 0; fi
test -z "${CARTRIDGES_FIXTURE:-}${CARTRIDGES_DEMO_FRIENDS:-}"
printf '%s\\n' "$@" > "$HOME/arguments"
""")
    install()
    subprocess.run(["gio", "launch", desktop], check=True, env=env)
    arguments = home / "arguments"
    for _ in range(80):
        if arguments.exists() and arguments.stat().st_size:
            break
        time.sleep(0.025)
    assert arguments.read_text().splitlines() == ["--library-dir", str(project / ".library")]
    db = project / ".library/data/library.sqlite3"
    db.write_text("preserve")
    deploy.LIBRARY = project / ".library"
    with db.open("rb") as handle:
        fcntl.flock(handle, fcntl.LOCK_EX)
        assert deploy.current_gui(Path(sys.executable)) == os.getpid()
    assert deploy.current_gui(binary) is None
    install("--remove")
    assert not any(p.exists() for p in (launcher, binary, desktop, *icons))
    assert db.read_text() == "preserve" and gtk.read_text() == "preserve"
    scalable.write_text("unrelated icon")
    install(success=False)
    install("--remove", success=False)
    assert scalable.read_text() == "unrelated icon"
    scalable.unlink()
    launcher.write_text("unrelated")
    install(success=False)
    install("--remove", success=False)
    assert launcher.read_text() == "unrelated"


with tempfile.TemporaryDirectory() as tmp:
    run_tests(Path(tmp))
print("Verified install, upgrade, GIO desktop launch, process checks and uninstall.")
