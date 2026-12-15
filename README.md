<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">HashWiz</h1>
<p align="center">Check a backup against a checksum manifest or find exact duplicate files.</p>

## Install

**[Download the universal installer for HashWiz (.ewz)](https://github.com/BatchRouter/StartWiz/releases/latest/download/HashWiz-Setup.ewz)**

Windows x64 · macOS Intel and Apple Silicon · Linux x64.

Open the file with [ExeWiz](https://github.com/BatchRouter/ExeWiz). StartWiz opens with HashWiz selected and downloads it after you confirm. The ExeWiz preview runs on Windows and Linux x64. For macOS or ARM64, use the native downloads below. [Installer SHA-256 checksums](https://github.com/BatchRouter/StartWiz/releases/latest/download/SHA256SUMS)

---

**Windows x64 · PowerShell with [Scoop](https://scoop.sh/)**

```powershell
scoop install https://raw.githubusercontent.com/BatchRouter/StartWiz/main/bucket/hashwiz.json
```

**macOS Intel or Apple Silicon and Linux x64 · Terminal**

```sh
installer=$(curl -q -fsSL --proto '=https' --proto-redir '=https' https://batchrouter.github.io/HashWiz/install.sh) && [ -n "$installer" ] && sh -c "$installer" sh v0.1.1
```

<details>
<summary>Portable archives, standalone Windows installer, and PATH</summary>

Download and run the standalone Windows installer from a folder where you can save the script. [Read the installer](https://batchrouter.github.io/HashWiz/install.ps1).

```powershell
Invoke-WebRequest 'https://batchrouter.github.io/HashWiz/install.ps1' -UseBasicParsing -OutFile install.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 v0.1.1
```

Add `%LOCALAPPDATA%\HashWiz` to PATH after using the standalone Windows installer. Add `${XDG_BIN_HOME:-$HOME/.local/bin}` to `PATH` on macOS and Linux to run `hashwiz` by name. With Rust installed, run `cargo install --locked --path .` from a checkout to install into Cargo's binary directory.

**Portable downloads**

[Windows x64 ZIP](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.1/hashwiz-0.1.1-x86_64-pc-windows-msvc.zip) · [macOS Intel tar.gz](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.1/hashwiz-0.1.1-x86_64-apple-darwin.tar.gz) · [macOS Apple Silicon tar.gz](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.1/hashwiz-0.1.1-aarch64-apple-darwin.tar.gz) · [Linux x64 tar.gz](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.1/hashwiz-0.1.1-x86_64-unknown-linux-gnu.tar.gz) · [SHA256SUMS](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.1/SHA256SUMS)

</details>

[Website](https://batchrouter.github.io/HashWiz/) · [Downloads](https://github.com/BatchRouter/HashWiz/releases) · [Docs](https://batchrouter.github.io/DocWiz/hashwiz/) · [Contribute](CONTRIBUTING.md)

## Quick start

Run these commands from the parent of a directory named `backup`.

```sh
hashwiz hash -a sha256 ./backup
hashwiz create ./backup -o ./backup/checksums.json
hashwiz check ./backup/checksums.json
hashwiz duplicates ./backup --json
```

Keep the manifest with the tree to check files after a move. With the manifest stored separately, pass the location of the tree to `check --root`. For example, `hashwiz check ./checksums.json --root ./backup` verifies the copy in `./backup`.

## Features

- **Hash** one file, multiple paths, or directory trees. Choose BLAKE3 (default) or SHA-256 with `--algorithm`. HashWiz streams files and uses workers across files. The default worker cap is eight, and `--jobs 1` runs serially.
- **Create** writes a versioned JSON manifest with an algorithm, byte sizes, digests, and relative paths. It refuses to overwrite an existing output file. For a single-file input, the manifest path is relative to that file's containing directory. For a directory input, paths are relative to that directory.
- **Check** verifies listed files and reports missing paths, size changes, digest changes, and read errors. It uses the manifest's algorithm. An explicitly supplied `--algorithm` has to match. Files added to the tree after creation are outside the manifest's coverage.
- **Duplicates** buckets by size, hashes same-size candidates, then streams their contents for exact comparison. Hard-link aliases are counted once. Each group reports the total logical size of the extra copies. Actual disk-space recovery depends on links elsewhere, compression, sparse files, snapshots, and filesystem deduplication. The command only reads files.

Directory scans skip symbolic links, Windows reparse points, and special files. Paths in reports must be valid UTF-8. Portable manifest paths use `/` separators and plain relative names. The checker rejects absolute paths, traversal, alternate-data-stream syntax, and links below the verification root. Use a stable tree for a consistent result. A manifest records integrity against a baseline and carries no signature or authentication.

Pass `--json` on either side of the subcommand. Completed operations write one report to stdout. Operational diagnostics go to stderr. Exit status `0` means success, including an empty duplicate result. Status `1` indicates failed verification or an operational error. Status `2` indicates invalid CLI usage. [Commands and JSON examples](https://batchrouter.github.io/DocWiz/hashwiz/)

## Research and benchmarks

The benchmark compares SHA-256 with the host's native checksum command on a 256 MiB file and measures BLAKE3's worker scaling across a 384 MiB tree of 24 generated files. It checks SHA-256 output against the native utility and checks that both BLAKE3 worker settings return identical file digests.

These are median wall-clock times across nine warm runs on Windows 11 Pro build 26200, a Ryzen 5 3600 with 32 GiB of RAM, and an NTFS volume on a Kingston A2000 NVMe SSD. HashWiz used its optimized Windows GNU build with Rust 1.100.1, and CertUtil reported file version 10.0.26100.8115. Times include process startup and stdout capture. [Raw measurement data](benchmarks/windows-ryzen3600.csv)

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

Use Rust 1.88 or later and a native linker. The default BLAKE3 build uses a C compiler on x86 targets.

```sh
cargo build --locked --release
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## The Wiz family

HashWiz verifies file content. [CopyWiz](https://github.com/BatchRouter/CopyWiz) transfers files and [SpaceWiz](https://github.com/BatchRouter/SpaceWiz) shows where disk space goes. Explore the suite on [StartWiz](https://batchrouter.github.io/StartWiz/), read its [DocWiz documentation](https://batchrouter.github.io/DocWiz/), or set up a development workspace with [CoreWiz](https://github.com/BatchRouter/CoreWiz).

## License

[Apache License 2.0](LICENSE).
