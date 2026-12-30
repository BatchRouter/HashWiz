<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">HashWiz</h1>
<p align="center">Check file integrity and find exact duplicates from the desktop or terminal.</p>

## Install

**[Download the universal installer for HashWiz (.ewz)](https://github.com/BatchRouter/HashWiz/releases/latest/download/HashWiz-Setup.ewz)**

Windows, macOS and Linux, on x64 and ARM64.

Open the file with [ExeWiz](https://batchrouter.github.io/ExeWiz/). For several apps at once, use [StoreWiz](https://batchrouter.github.io/StoreWiz/). [Installer SHA-256 checksums](https://github.com/BatchRouter/HashWiz/releases/latest/download/SHA256SUMS)


---

**Windows x64 · PowerShell with [Scoop](https://scoop.sh/)**

```powershell
scoop install https://raw.githubusercontent.com/BatchRouter/StartWiz/main/bucket/hashwiz.json
```

**macOS and Linux · Terminal**

```sh
installer=$(curl -q -fsSL --proto '=https' --proto-redir '=https' https://batchrouter.github.io/HashWiz/install.sh) && [ -n "$installer" ] && sh -c "$installer" sh v0.3.4
```

<details>
<summary>Portable archives, standalone Windows installer, and PATH</summary>

Download and run the standalone Windows installer from a folder where you can save the script. [Read the installer](https://batchrouter.github.io/HashWiz/install.ps1).

```powershell
Invoke-WebRequest 'https://batchrouter.github.io/HashWiz/install.ps1' -UseBasicParsing -OutFile install.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 v0.3.4
```

Add `%LOCALAPPDATA%\HashWiz` to PATH after using the standalone Windows installer. Add `${XDG_BIN_HOME:-$HOME/.local/bin}` to `PATH` on macOS and Linux to run `hwz` by name. With Rust installed, run `cargo install --locked --path .` from a checkout to install into Cargo's binary directory.

The scripts are also in each release: [install.sh](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/install.sh) and [install.ps1](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/install.ps1).

</details>

### Downloads

| System | Installer | Without installing |
| --- | --- | --- |
| Every system, with [ExeWiz](https://github.com/BatchRouter/ExeWiz) | [HashWiz-Setup.ewz](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/HashWiz-Setup.ewz) |  |
| Windows x64 | [Setup](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-windows-x64-setup.exe) | [ZIP](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-0.3.4-x86_64-pc-windows-msvc.zip) |
| Windows ARM64 | [Setup](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-windows-arm64-setup.exe) | [ZIP](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-0.3.4-aarch64-pc-windows-msvc.zip) |
| macOS 11 or later | [Disk image](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-macos-universal.dmg), [Package](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-macos-universal.pkg) | [Apple silicon](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-0.3.4-aarch64-apple-darwin.tar.gz), [Intel](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-0.3.4-x86_64-apple-darwin.tar.gz) |
| Linux x64 | [DEB](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-linux-x64.deb), [RPM](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-linux-x64.rpm) | [AppImage](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-linux-x64.AppImage), [tar.gz](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-0.3.4-x86_64-unknown-linux-gnu.tar.gz) |
| Linux ARM64 | [DEB](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-linux-arm64.deb), [RPM](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-linux-arm64.rpm) | [AppImage](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-linux-arm64.AppImage), [tar.gz](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/hashwiz-0.3.4-aarch64-unknown-linux-gnu.tar.gz) |

The Windows setup, DEB and RPM put HashWiz in the app menu and `hwz` on your `PATH`. On macOS the disk image and the package have the app. The package also puts the commands on your `PATH`, and the archives have the commands only. [SHA256SUMS](https://github.com/BatchRouter/HashWiz/releases/download/v0.3.4/SHA256SUMS) lists the checksum of every file. The programs are not signed by Microsoft or Apple, so your system can warn when you open one. On Linux you need glibc 2.35 or later and OpenGL.

[Website](https://batchrouter.github.io/HashWiz/) · [Downloads](https://github.com/BatchRouter/HashWiz/releases) · [Docs](https://batchrouter.github.io/DocWiz/hashwiz/) · [Contribute](CONTRIBUTING.md)

## Quick start

Open **HashWiz** from the Windows Start menu after installing. You can also launch it from a terminal.

~~~sh
hwz desktop
~~~

In **Hash**, add files or folders, select **BLAKE3** or **SHA-256**, and choose **Calculate**. Select a result to copy its digest or export the full report as JSON. Use **Create** to save a new manifest, **Verify** to check it, and **Duplicates** to inspect exact matches. Drag and drop paths into the current view or use the file and folder pickers.

### Terminal

Run these commands from the parent of a directory named `backup`.

```sh
hwz hash -a sha256 ./backup
hwz create ./backup -o ./backup/checksums.json
hwz check ./backup/checksums.json
hwz duplicates ./backup --json
```

Keep the manifest with the tree to check files after a move. With the manifest stored separately, pass the location of the tree to `check --root`. For example, `hwz check ./checksums.json --root ./backup` verifies the copy in `./backup`.

## Features

In builds with DesignWiz 0.9 or later, settings groups have borders by default. To hide them in HashWiz and other compatible Wiz apps, turn off **Show settings borders** in [ShellWiz](https://batchrouter.github.io/ShellWiz/) under **Themes**.

Both executable names are installed. Use **hwz** for new commands. Existing **hashwiz** commands and their JSON output continue to work. Calling either executable without a subcommand prints CLI usage and does not read piped input. **hwz --help** lists the available subcommands.

- **Hash** one file, multiple paths, or directory trees. Choose BLAKE3 (default) or SHA-256 with `--algorithm`. HashWiz streams files and uses workers across files. The default worker cap is eight, and `--jobs 1` runs serially.
- **Create** writes a versioned JSON manifest with an algorithm, byte sizes, digests, and relative paths. It refuses to overwrite an existing output file. For a single-file input, the manifest path is relative to that file's containing directory. For a directory input, paths are relative to that directory. An empty directory gives a manifest without files, which **Verify** rejects.
- **Check** verifies listed files and reports missing paths, size changes, digest changes, and read errors. A manifest that lists no files is an error. It uses the manifest's algorithm. An explicitly supplied `--algorithm` has to match. Two entries such as `Name` and `name` must resolve to distinct names on the destination. Files added to the tree after creation are outside the manifest's coverage.
- **Duplicates** buckets by size, hashes same-size candidates, then streams their contents for exact comparison. Hard-link aliases are counted once. Each group reports the total logical size of the extra copies. Actual disk-space recovery depends on links elsewhere, compression, sparse files, snapshots, and filesystem deduplication. The command only reads files.

When **Hash** or **Duplicates** cannot read a file or folder, or a file changes while being read, it finishes the rest and lists what it skipped (`skipped` in JSON). **Create** stops instead, so that a manifest never leaves files out.

Directory scans skip symbolic links, Windows reparse points, and special files. A link that you name yourself is followed. Paths in reports must be valid UTF-8. Portable manifest paths use `/` separators and plain relative names. The checker rejects absolute paths, traversal, alternate-data-stream syntax, and links below the verification root. Use a stable tree for a consistent result. A manifest records integrity against a baseline and carries no signature or authentication.

Pass `--json` on either side of the subcommand. Completed operations write one report to stdout. Operational diagnostics go to stderr. Exit status `0` means success, including an empty duplicate result. Status `1` indicates failed verification, skipped files or folders, or an operational error. Status `2` indicates invalid CLI usage. [Commands and JSON examples](https://batchrouter.github.io/DocWiz/hashwiz/)

## Research and benchmarks

### Linux SHA-256 trial

On a Core i7-7600U, switching the streaming SHA-256 implementation to ring reduced median process CPU time by 41% on one 64 MiB file. GNU sha256sum used the least CPU time on this machine. Other builds ran during the test, so elapsed times include competition for the CPU.

| Linux x86-64 command | Median CPU time | Median elapsed time |
| --- | ---: | ---: |
| HashWiz at `4253da3` | 627.65 ms | 1,120.09 ms |
| HashWiz with ring 0.17.14 | 368.82 ms | 732.65 ms |
| GNU sha256sum 9.4 | 331.39 ms | 678.55 ms |

Build each revision with Rust 1.100.1 and `cargo build --locked --release --no-default-features --bin hwz`. Keep both binaries, then run `python3 benchmarks/compare_linux.py /path/to/previous/hwz /path/to/trial/hwz` with Python 3.11 or later. Each command gets one warm-up and 12 timed runs in rotating order. The script checks every answer against Python's hashlib and records the input and binary digests. [Raw Linux measurements](benchmarks/linux-i7-7600u.json)

### Windows 0.1.0 results

The benchmark compares SHA-256 with the host's native checksum command on a 256 MiB file and measures BLAKE3's worker scaling across a 384 MiB tree of 24 generated files. It checks SHA-256 output against the native utility and checks that both BLAKE3 worker settings return identical file digests.

These are median wall-clock times across nine warm runs on Windows 11 Pro build 26200, a Ryzen 5 3600 with 32 GiB of RAM, and an NTFS volume on a Kingston A2000 NVMe SSD. HashWiz 0.1.0 used its optimized Windows GNU build with Rust 1.100.1, and CertUtil reported file version 10.0.26100.8115. Times include process startup and stdout capture. [Raw measurement data](benchmarks/windows-ryzen3600.csv)

| Workload | Tool | Median | Throughput |
| --- | --- | ---: | ---: |
| SHA-256, 256 MiB | CertUtil | 429.5 ms | 596.1 MiB/s |
| SHA-256, 256 MiB | HashWiz | 317.3 ms | 806.9 MiB/s |
| BLAKE3, 384 MiB tree | HashWiz, 1 worker | 333.6 ms | 1,151.1 MiB/s |
| BLAKE3, 384 MiB tree | HashWiz, 8 workers | 94.1 ms | 4,081.6 MiB/s |

![Median elapsed times and individual observations for the two Windows workloads](benchmarks/windows-ryzen3600.png)

The [benchmark script](benchmarks/run.py) regenerates the data from a fixed seed and alternates the order of the measured commands. Run it with Python 3.9 or later and your release executable. The [plot script](benchmarks/plot.py) renders the Windows receipt with Matplotlib.

```powershell
python benchmarks/run.py target/release/hashwiz.exe results.csv
```

## Build from source

Use Rust 1.92 or later and a native linker. The default BLAKE3 build uses a C compiler on x86 targets. The Linux desktop build uses the X11 and Wayland development libraries and Mesa OpenGL (EGL/GL). Linux desktop file pickers use the XDG desktop portal or Zenity. For a terminal-only build, pass `--no-default-features` to Cargo.

```sh
cargo build --locked --release
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

To see changes in the window while you write them, use [live mode](https://github.com/BatchRouter/CoreWiz/blob/dev/AI/instructions/live.md) from CoreWiz.

## The Wiz family

HashWiz verifies file content. [CopyWiz](https://github.com/BatchRouter/CopyWiz) transfers files and [SpaceWiz](https://github.com/BatchRouter/SpaceWiz) shows where disk space goes. Explore the suite on [StartWiz](https://batchrouter.github.io/StartWiz/), read its [DocWiz documentation](https://batchrouter.github.io/DocWiz/), or set up a development workspace with [CoreWiz](https://github.com/BatchRouter/CoreWiz).

## License

[Apache License 2.0](LICENSE).
