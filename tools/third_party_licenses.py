"""Write THIRD-PARTY-LICENSES.txt: the components shipped with RustPlayer and their license texts.

Run from the repository root with Python 3 and cargo on PATH.
"""
import json
import re
import subprocess
from pathlib import Path

TARGET = "x86_64-pc-windows-gnullvm"
# Crates published without their license file; texts taken from their repositories.
EXTRA = {
    **dict.fromkeys(["ecolor", "eframe", "egui", "egui-winit", "egui_glow", "emath", "epaint"], "egui.txt"),
    "clipboard-win": "clipboard-win.txt",
    "profiling": "profiling.txt",
}
TEXT_NAME = re.compile(r"^(licen[sc]e|copying|copyright|notice|unlicense|ofl|ufl)", re.I)

HEAD = """Third-party software in RustPlayer
==================================

RustPlayer itself is licensed under the GNU General Public License v3.0 (see LICENSE).
The components below keep their own licenses.

libmpv-2.dll (shipped next to RustPlayer.exe)
---------------------------------------------
An unmodified build of mpv and its dependencies, including FFmpeg, x264 and x265,
distributed under the GNU General Public License.

  Build:         https://github.com/shinchiro/mpv-winbuild-cmake/releases/tag/20261207
  Build scripts: https://github.com/shinchiro/mpv-winbuild-cmake
                 (these fetch the source of every bundled library)
  mpv source:    https://github.com/mpv-player/mpv/commit/afd386480c
  FFmpeg source: https://github.com/FFmpeg/FFmpeg/commit/20ecb7c5b

vulkan\\vulkan-1.dll (only used on PCs without their own copy)
-----------------------------------------------------------
The unmodified Vulkan loader from the Vulkan Runtime 1.4.357.0 by LunarG and The Khronos
Group, under the Apache License 2.0 and the MIT License. See vulkan\\VulkanRT-License.txt.

  Download: https://vulkan.lunarg.com/sdk/home#windows
  Source:   https://github.com/KhronosGroup/Vulkan-Loader

Rust crates (compiled into RustPlayer.exe)
------------------------------------------
"""


def run(*args):
    return subprocess.run(args, capture_output=True, text=True, encoding="utf-8", check=True).stdout


tree = run("cargo", "tree", "--locked", "-e", "normal", "--target", TARGET, "--prefix", "none", "-f", "{p}")
used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
packages = {
    (p["name"], "v" + p["version"]): p
    for p in json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))["packages"]
}

index, texts, missing = [], {}, []
for key in sorted(used):
    package = packages[key]
    if package["source"] is None:  # RustPlayer itself
        continue
    name = f"{key[0]} {key[1][1:]}"
    index.append(f"  {name}  ({package['license'] or 'see text'})")
    root = Path(package["manifest_path"]).parent
    files = [f for f in sorted(root.rglob("*")) if f.is_file() and TEXT_NAME.match(f.name) and f.suffix not in (".rs", ".toml")]
    if not files and key[0] in EXTRA:
        files = [Path(__file__).parent / "licenses" / EXTRA[key[0]]]
    if not files:
        missing.append(name)
    for f in files:
        body = "\n".join(line.rstrip() for line in f.read_text(encoding="utf-8", errors="replace").strip().splitlines())
        texts.setdefault(body, []).append(f"{name}: {f.name}")

out = [HEAD, "\n".join(index), "\n"]
if missing:
    raise SystemExit("no license text for: " + ", ".join(missing))
for body, users in texts.items():
    out.append("\n" + "=" * 80 + "\n" + "\n".join(users) + "\n" + "-" * 80 + "\n" + body + "\n")
Path("THIRD-PARTY-LICENSES.txt").write_text("".join(out), encoding="utf-8", newline="\n")
print(len(index), "crates,", len(texts), "texts")
