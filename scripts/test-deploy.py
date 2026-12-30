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
    for folder in ["target/release", "scripts", "assets/icons", "packaging", ".library/data"]:
        (project / folder).mkdir(parents=True)
    for file in ["scripts/deploy.py", "assets/icons/brand.png", f"packaging/{deploy.APP}.desktop"]:
        shutil.copyfile(deploy.ROOT / file, project / file)
    source = project / "target/release/cartridges"
    shutil.copyfile(deploy.RELEASE, source)

    def install(*args, success=True):
        proc = subprocess.run([sys.executable, project / "scripts/deploy.py", *args],
                              env=env, capture_output=True, text=True)
        assert (proc.returncode == 0) == success, proc.stderr

    launcher = home / ".local/bin/cartridges-native"
    binary = home / ".local/libexec" / deploy.APP / "cartridges"
    desktop = data / "applications" / (deploy.APP + ".desktop")
    icon = data / "pixmaps" / (deploy.APP + ".png")
    gtk = data / "applications/page.kramo.Cartridges.desktop"
    gtk.parent.mkdir(parents=True)
    gtk.write_text("preserve")
    install()
    install()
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
    assert not any(p.exists() for p in (launcher, binary, desktop, icon))
    assert db.read_text() == "preserve" and gtk.read_text() == "preserve"
    launcher.write_text("unrelated")
    install(success=False)
    install("--remove", success=False)
    assert launcher.read_text() == "unrelated"


with tempfile.TemporaryDirectory() as tmp:
    run_tests(Path(tmp))
print("Verified install, upgrade, GIO desktop launch, process checks and uninstall.")
