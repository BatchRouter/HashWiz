<h1 align="center"><img src="docs/assets/hashwiz.svg" width="48" height="48" alt=""><br>HashWiz</h1>

Hash files and directory trees, verify copies against portable checksum manifests, and find byte-identical duplicates. HashWiz is an open-source command-line tool from [BatchRouter](https://batchrouter.com).

[Product site](https://batchrouter.github.io/HashWiz/) · [Documentation](https://batchrouter.github.io/DocWiz/hashwiz/) · [Release downloads](https://github.com/BatchRouter/HashWiz/releases) · [Source](https://github.com/BatchRouter/HashWiz)

## Install

The installers download the v0.1.0 portable package and verify its SHA-256 checksum. Use the [release page](https://github.com/BatchRouter/HashWiz/releases/tag/v0.1.0) for release notes and packaged assets.

**Windows x64, 64-bit PowerShell**

```powershell
Invoke-WebRequest https://batchrouter.github.io/HashWiz/install.ps1 -OutFile install.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 v0.1.0
& "$env:LOCALAPPDATA\HashWiz\hashwiz.exe" --version
```

**macOS Intel or Apple Silicon and Linux x64, POSIX shell and curl**

```sh
curl -fsSLo install.sh https://batchrouter.github.io/HashWiz/install.sh
sh ./install.sh v0.1.0
"${XDG_BIN_HOME:-$HOME/.local/bin}/hashwiz" --version
```

Add `%LOCALAPPDATA%\HashWiz` on Windows or `${XDG_BIN_HOME:-$HOME/.local/bin}` on macOS and Linux to `PATH` to run `hashwiz` by name. With Rust installed, run `cargo install --locked --path .` from a checkout to install into Cargo's binary directory.

**Portable downloads**

[Windows x64 ZIP](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.0/hashwiz-0.1.0-x86_64-pc-windows-msvc.zip) · [macOS Intel tar.gz](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.0/hashwiz-0.1.0-x86_64-apple-darwin.tar.gz) · [macOS Apple Silicon tar.gz](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.0/hashwiz-0.1.0-aarch64-apple-darwin.tar.gz) · [Linux x64 tar.gz](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.0/hashwiz-0.1.0-x86_64-unknown-linux-gnu.tar.gz) · [SHA256SUMS](https://github.com/BatchRouter/HashWiz/releases/download/v0.1.0/SHA256SUMS)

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
