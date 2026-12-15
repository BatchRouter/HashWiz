"""Exercise the native installer against local copies of the release downloads."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from release import BINARY, CHECKSUMS, PRODUCT, ROOT, TARGETS, binary_names, checked_contents, checksum_manifest, manifest_version, sha256sum


SHELL_DOWNLOAD = """#!/bin/sh
set -eu
while [ "$1" != --output ]; do shift; done
shift
case "$2" in
    "$WIZ_RELEASE_URL/"*) cp "$WIZ_RELEASE_FILES/${2##*/}" "$1" ;;
    *) exit 2 ;;
esac
"""

POWERSHELL_DOWNLOAD = r"""
$ErrorActionPreference = 'Stop'
function curl.exe {
    $location = $args[-1]
    if (!$location.StartsWith($env:WIZ_RELEASE_URL + '/')) { throw "Unexpected URL $location" }
    $name = ([uri] $location).Segments[-1]
    Copy-Item -LiteralPath (Join-Path $env:WIZ_RELEASE_FILES $name) -Destination $args[-2]
    $global:LASTEXITCODE = 0
}
$locked = $null
try {
    if ($env:WIZ_LOCK_EXE) {
        $locked = [IO.File]::Open($env:WIZ_LOCK_EXE, 'Open', 'Read', 'Read')
    }
    & $env:WIZ_INSTALLER $env:WIZ_TAG
} finally {
    if ($locked) { $locked.Dispose() }
}
$programs = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$link = Join-Path $programs 'HashWiz.lnk'
if (!(Test-Path -LiteralPath $link -PathType Leaf)) { throw "Missing HashWiz Start menu shortcut" }
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($link)
if ($shortcut.TargetPath -ne (Join-Path $env:LOCALAPPDATA 'HashWiz\hwz.exe') -or $shortcut.Arguments -ne 'desktop') {
    throw "Invalid HashWiz Start menu shortcut"
}
"""


def smoke_install(archive, target):
    executables = binary_names(target)
    contents = checked_contents(archive, target)
    tag = "v" + manifest_version()
    with tempfile.TemporaryDirectory(prefix=f"{BINARY}-installer-") as temp:
        # Windows shortcuts expand 8.3 profile aliases such as RUNNER~1.
        work = Path(temp).resolve()
        downloads = work / "release files"
        downloads.mkdir()
        local_archive = downloads / archive.name
        shutil.copyfile(archive, local_archive)
        sums = downloads / CHECKSUMS
        sums.write_bytes(checksum_manifest({archive.name: sha256sum(local_archive)}))
        env = os.environ | {
            "WIZ_RELEASE_URL": f"https://github.com/BatchRouter/{PRODUCT}/releases/download/{tag}",
            "WIZ_RELEASE_FILES": str(downloads),
        }
        env.pop("WIZ_LOCK_EXE", None)
        if "-windows-" in target:
            profile = work / "user data"
            wrapper = work / "download.ps1"
            wrapper.write_text(POWERSHELL_DOWNLOAD, encoding="ascii")
            env.update({"LOCALAPPDATA": str(profile), "APPDATA": str(work / "roaming data"), "TEMP": str(work), "TMP": str(work), "WIZ_INSTALLER": str(ROOT / "scripts/install.ps1"), "WIZ_TAG": tag})
            command = ["powershell", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", str(wrapper)]
            destination = profile / PRODUCT
        else:
            stub = work / "curl"
            stub.write_text(SHELL_DOWNLOAD, encoding="ascii")
            stub.chmod(0o755)
            bin_dir = work / "user bin"
            env.update({"PATH": f"{work}{os.pathsep}{os.environ['PATH']}", "XDG_BIN_HOME": str(bin_dir)})
            command = ["sh", str(ROOT / "scripts/install.sh"), tag]
            destination = bin_dir

        def verify(stage):
            for executable in executables:
                if (destination / executable).read_bytes() != contents[executable]:
                    raise ValueError(f"{stage} did not preserve the expected {executable} bytes")

        subprocess.run(command, env=env, check=True)
        verify("Fresh installation")
        if "-windows-" in target:
            primary, compatibility = executables
            (destination / compatibility).write_bytes(b"old version")
            locked_env = env | {"WIZ_LOCK_EXE": str(destination / primary)}
            result = subprocess.run(command, env=locked_env, capture_output=True, text=True)
            if result.returncode == 0:
                raise ValueError("Installing over a locked primary command unexpectedly succeeded")
            if (destination / compatibility).read_bytes() != b"old version":
                raise ValueError("Failed upgrade did not restore the compatibility command")
            if (destination / primary).read_bytes() != contents[primary]:
                raise ValueError("Failed upgrade changed the locked primary command")
        for executable in executables:
            (destination / executable).write_bytes(b"old version")
        subprocess.run(command, env=env, check=True)
        verify("Upgrade")

        local_archive.write_bytes(b"corrupt download")
        result = subprocess.run(command, env=env, capture_output=True, text=True)
        if result.returncode == 0 or f"Checksum mismatch for {archive.name}" not in result.stderr:
            raise ValueError(f"Expected a checksum failure, got {result.returncode} with {result.stderr!r}")
        verify("Failed upgrade")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True, choices=TARGETS)
    parser.add_argument("archive", type=Path)
    args = parser.parse_args()
    smoke_install(args.archive, args.target)
