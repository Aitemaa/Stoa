#!/usr/bin/env python3
"""Writes THIRD-PARTY-LICENSES.txt for the crates inside stoa and stoactl. --check only compares."""
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD-PARTY-LICENSES.txt"
TARGETS = ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc")
NAMES = ("license", "licence", "copying", "copyright", "notice", "unlicense")
RULE = "=" * 79


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def shipped():
    found = set()
    for target in TARGETS:
        tree = cargo("tree", "--locked", "-p", "stoa-app", "-p", "stoactl", "-e", "normal,no-proc-macro",
                     "--target", target, "--prefix", "none", "--format", "{p}")
        for line in filter(None, tree.splitlines()):
            name, version = line.split()[:2]
            found.add((name, version.removeprefix("v")))
    return found


def texts(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.lower().startswith(NAMES)]
    return ["\n".join(line.rstrip() for line in f.read_text(encoding="utf-8").strip().splitlines()) for f in files]


def main():
    wanted = shipped()
    users, missing = {}, []
    for package in json.loads(cargo("metadata", "--locked", "--format-version", "1"))["packages"]:
        if package["source"] is None or (package["name"], package["version"]) not in wanted:
            continue
        label = f"{package['name']} {package['version']} ({package['license']}, {package['repository']})"
        found = texts(package)
        if not found:
            missing.append(label)
        for text in found:
            users.setdefault(text, []).append(label)
    font = (ROOT / "assets/fonts/OFL.txt").read_text(encoding="utf-8").strip()
    users[font] = ["the Archivo font (OFL-1.1, https://github.com/Omnibus-Type/Archivo)"]
    parts = [
        "Stoa Hub: third-party licenses\n\n"
        "Stoa Hub itself is under the MIT License, see the LICENSE file. It includes the\n"
        "software listed here. Each license follows the list of what it covers.\n\n"
        "The Rust standard library is Copyright (c) The Rust Project Contributors, under the\n"
        "MIT License or the Apache License 2.0. Both are reproduced below.",
    ]
    if missing:
        parts.append("These crates name their license but don't include its text:\n" +
                     "\n".join(f"  - {label}" for label in sorted(missing)))
    for text, labels in sorted(users.items(), key=lambda item: sorted(item[1])):
        names = "\n".join(f"  - {label}" for label in sorted(labels))
        parts.append(f"{RULE}\nUsed by:\n{names}\n{RULE}\n\n{text}")
    result = "\n\n".join(parts) + "\n"
    if "--check" in sys.argv:
        if OUT.read_text(encoding="utf-8") != result:
            sys.exit(f"{OUT.name} is out of date. Run scripts/licenses.py.")
    else:
        OUT.write_text(result, encoding="utf-8")
    print(f"{len(wanted)} crates, {len(users)} license texts, {len(missing)} without a text")


main()
