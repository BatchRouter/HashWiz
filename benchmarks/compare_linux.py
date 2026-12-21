"""Compare two HashWiz builds and GNU sha256sum on one generated 64 MiB file."""

import argparse
from datetime import datetime, timezone
from itertools import permutations
import hashlib
import json
from pathlib import Path
import platform
import resource
import subprocess
import tempfile
import time


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def cpu_ns():
    stats = resource.getrusage(resource.RUSAGE_CHILDREN)
    return round((stats.ru_utime + stats.ru_stime) * 1e9)


def measure(name, command, folder, expected):
    start = time.monotonic_ns()
    cpu = cpu_ns()
    result = subprocess.run(command, cwd=folder, capture_output=True, check=True, timeout=60)
    used = cpu_ns() - cpu
    elapsed = time.monotonic_ns() - start
    if result.stdout != expected or result.stderr:
        raise ValueError(f"{name} returned a different answer")
    return {"tool": name, "wall_ns": elapsed, "cpu_ns": used}


def compare(tools, folder):
    path = folder / "input.txt"
    with path.open("wb") as stream:
        for i in range(2**19):
            word = "needle" if i % 4096 == 0 else "thread"
            line = f"{i:08d} {word} ".ljust(127, "x") + "\n"
            stream.write(line.encode("ascii"))
    checksum = digest(path)
    expected = f"{checksum}  input.txt\n".encode()
    report = {
        "time": datetime.now(timezone.utc).isoformat(),
        "host": platform.machine(),
        "input_sha256": checksum,
        "input_bytes": path.stat().st_size,
        "executable_sha256": {k: digest(Path(v[0])) for k, v in tools.items()},
        "samples": [],
    }
    for name in tools:
        measure(name, tools[name], folder, expected)
    for _ in range(2):
        for order in permutations(tools):
            for name in order:
                report["samples"].append(measure(name, tools[name], folder, expected))
    if digest(path) != checksum:
        raise ValueError("The test input changed")
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("previous", type=Path)
    parser.add_argument("trial", type=Path)
    args = parser.parse_args()
    tools = {name: [str(path.resolve(strict=True)), "-a", "sha256", "hash", "input.txt"]
             for name, path in vars(args).items()}
    tools["gnu"] = ["/usr/bin/sha256sum", "input.txt"]
    with tempfile.TemporaryDirectory() as work:
        print(json.dumps(compare(tools, Path(work)), indent=2))
