#!/usr/bin/env python3
"""Plot the Windows benchmark receipt as a two-panel elapsed-time figure."""

import argparse
import csv
import statistics
from collections import defaultdict
from pathlib import Path

import matplotlib.pyplot as plt
from matplotlib.ticker import MaxNLocator


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path)
    parser.add_argument("png", type=Path)
    args = parser.parse_args()

    samples = defaultdict(list)
    with args.csv.open(newline="", encoding="utf-8") as source:
        for row in csv.DictReader(source):
            samples[row["case"]].append(float(row["elapsed_seconds"]) * 1000)

    plt.rcParams.update({
        "font.family": "DejaVu Sans",
        "text.color": "#142b35",
        "axes.labelcolor": "#253d48",
        "xtick.color": "#3e5660",
        "ytick.color": "#253d48",
    })
    figure, axes = plt.subplots(1, 2, figsize=(10, 4), facecolor="#f4f8fa")
    figure.subplots_adjust(left=0.15, right=0.97, top=0.72, bottom=0.24, wspace=0.65)
    figure.text(0.055, 0.91, "HashWiz v0.1.0", fontsize=20, fontweight="bold")
    figure.text(0.055, 0.82, "Windows 11  ·  Ryzen 5 3600  ·  Warm-cache measurements")
    figure.text(0.055, 0.08, "Bars show the median. Dots show individual runs.", fontsize=9)

    panels = [
        ("SHA-256 · one 256 MiB file",
         ["CertUtil", "HashWiz"],
         ["certutil-sha256-single", "hashwiz-sha256-single"]),
        ("BLAKE3 · 24 files totaling 384 MiB",
         ["1 worker", "8 workers"],
         ["hashwiz-blake3-tree-1", "hashwiz-blake3-tree-8"]),
    ]
    axis_max = max(max(values) for values in samples.values()) * 1.28
    for axis, (title, labels, keys) in zip(axes, panels):
        axis.set_facecolor("#f4f8fa")
        axis.set_title(title, fontsize=11, loc="left", fontweight="bold", pad=10)
        axis.barh(labels, [statistics.median(samples[key]) for key in keys], height=0.55,
                  color=["#526c7c", "#117969"], zorder=2)
        for row, key in enumerate(keys):
            values = samples[key]
            axis.scatter(values, [row] * len(values), color="#142b35", s=9, zorder=3)
            axis.annotate(f"{statistics.median(values):.1f} ms", (max(values), row),
                          xytext=(7, 0), textcoords="offset points", va="center",
                          fontsize=9, fontweight="bold")
        axis.set_xlim(0, axis_max)
        axis.set_xlabel("Elapsed time (ms)", fontsize=9)
        axis.invert_yaxis()
        axis.xaxis.set_major_locator(MaxNLocator(4))
        axis.grid(axis="x", color="#d3e2e8", zorder=0)
        axis.tick_params(length=0, labelsize=9)
        for spine in axis.spines.values():
            spine.set_visible(False)

    figure.savefig(args.png, dpi=140, facecolor=figure.get_facecolor())


if __name__ == "__main__":
    main()
