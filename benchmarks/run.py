#!/usr/bin/env python3
"""Time a built HashWiz binary and the host's SHA-256 command on generated files."""

import argparse
import csv
import json
import platform
import random
import re
import shutil
import statistics
import subprocess
import tempfile
import time
from pathlib import Path


MIB = 1024 * 1024


def fixture(directory):
    block = random.Random(42).randbytes(MIB)
    single = directory / "single.bin"
    with single.open("wb") as stream:
        for _ in range(256):
            stream.write(block)

    tree = directory / "tree"
    tree.mkdir()
    for index in range(24):
        with (tree / f"{index:02}.bin").open("wb") as stream:
            stream.write(index.to_bytes(4, "little"))
            stream.write(block[4:])
            for _ in range(15):
                stream.write(block)
    return single, tree


def native_sha256(path):
    if platform.system() == "Windows":
        return ["certutil.exe", "-hashfile", str(path), "SHA256"]
    if shutil.which("sha256sum"):
        return ["sha256sum", str(path)]
    return ["shasum", "-a", "256", str(path)]


def parse_digest(stdout):
    match = re.search(rb"(?im)^[ \t]*([a-f0-9]{64})(?=[ \t\r\n]|$)", stdout)
    if match is None:
        raise ValueError(f"Unable to read SHA-256 digest from {stdout!r}")
    return match[1].decode("ascii").lower()


def parse_hashwiz(stdout):
    return json.loads(stdout)["files"]


def timed(command, parse):
    start = time.perf_counter()
    result = subprocess.run(command, capture_output=True, check=True)
    elapsed = time.perf_counter() - start
    return elapsed, parse(result.stdout)


def benchmark(binary, directory, runs):
    single, tree = fixture(directory)
    native_command = native_sha256(single)
    native_name = Path(native_command[0]).stem
    sha256 = parse_digest(subprocess.run(native_command, capture_output=True, check=True).stdout)
    hashwiz = [str(binary), "hash", "--json"]
    tree_one = [*hashwiz, "-j", "1", str(tree)]
    expected_tree = parse_hashwiz(subprocess.run(tree_one, capture_output=True, check=True).stdout)
    assert len(expected_tree) == 24
    cases = [
        (f"{native_name}-sha256-single", native_command, parse_digest, sha256, 256),
        ("hashwiz-sha256-single", [*hashwiz, "-a", "sha256", "-j", "1", str(single)],
         lambda stdout: parse_hashwiz(stdout)[0]["digest"], sha256, 256),
        ("hashwiz-blake3-tree-1", tree_one, parse_hashwiz, expected_tree, 384),
        ("hashwiz-blake3-tree-8", [*hashwiz, "-j", "8", str(tree)],
         parse_hashwiz, expected_tree, 384),
    ]

    # Warm each command, then rotate execution order on each timed pass.
    for _, command, parse, expected, _ in cases:
        assert timed(command, parse)[1] == expected

    samples = []
    for iteration in range(runs):
        rotation = iteration % len(cases)
        for name, command, parse, expected, size in cases[rotation:] + cases[:rotation]:
            elapsed, actual = timed(command, parse)
            if actual != expected:
                raise ValueError(f"{name} produced unexpected hashes on run {iteration + 1}")
            samples.append((name, iteration + 1, size, elapsed))
    return samples


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="path to a release-build HashWiz executable")
    parser.add_argument("csv", type=Path, help="write raw elapsed times to this CSV")
    parser.add_argument("--runs", type=int, default=9)
    parser.add_argument("--work-dir", type=Path, help="parent for temporary benchmark inputs")
    args = parser.parse_args()
    if args.runs < 1:
        parser.error("--runs must be positive")

    with tempfile.TemporaryDirectory(prefix="hashwiz-bench-", dir=args.work_dir) as directory:
        samples = benchmark(args.binary.resolve(strict=True), Path(directory), args.runs)
    with args.csv.open("w", newline="", encoding="utf-8") as output:
        writer = csv.writer(output)
        writer.writerow(["case", "iteration", "input_mib", "elapsed_seconds"])
        for name, iteration, size, elapsed in samples:
            writer.writerow([name, iteration, size, f"{elapsed:.9f}"])

    print(platform.platform())
    for case in dict.fromkeys(sample[0] for sample in samples):
        duration = statistics.median(sample[3] for sample in samples if sample[0] == case)
        size = next(sample[2] for sample in samples if sample[0] == case)
        print(f"{case:30} {duration * 1000:8.1f} ms  {size / duration:8.1f} MiB/s")


if __name__ == "__main__":
    main()
