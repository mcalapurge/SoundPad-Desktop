"""Collects the licences of every crate that ends up in the programs into assets/THIRD-PARTY.txt."""
import json
import subprocess
from pathlib import Path

root = Path(__file__).parent.parent
used, crates = set(), {}
for t in ("aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-gnu", "x86_64-unknown-linux-gnu"):
    out = subprocess.check_output(["cargo", "tree", "-e", "normal", "--prefix", "none", "--target", t, "--format", "{p}"], cwd=root, text=True)
    used |= {tuple(l.split()[:2]) for l in out.splitlines() if l.strip()}
for p in json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1"], cwd=root))["packages"]:
    crates[(p["name"], "v" + p["version"])] = p
texts = {}
lines = ["SoundPad contains the open-source software below. The source of each crate is at the address given and on crates.io.", "Font: Roboto, Apache License 2.0 (see Roboto-LICENSE.txt).", ""]
for k in sorted(used):
    p = crates[k]
    if p["name"] == "soundpad":
        continue
    lines.append(f"{k[0]} {k[1]}  {p['license'] or 'see source'}  {p['repository'] or 'https://crates.io/crates/' + k[0]}")
    for f in sorted(Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT")):
            texts.setdefault(f.read_text(errors="replace").strip(), []).append(k[0])
for t, names in texts.items():
    lines += ["", "=" * 80, ", ".join(sorted(set(names))), "=" * 80, "", t]
(root / "assets/THIRD-PARTY.txt").write_text("\n".join(lines) + "\n")
print(len(used) - 1, "crates,", len(texts), "licence texts")
