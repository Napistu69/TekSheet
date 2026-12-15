#!/usr/bin/env python3
"""License audit for TekSheet.

Every npm package and every Rust crate is checked. The rules:
  * Shipped in the app: only MIT, Apache-2.0, BSD, ISC, Zlib or Unicode licences
    (when a package offers a choice, the most permissive choice is used),
    No MPL-2.0 code may ship: option-ext is replaced by patches/option-ext (MIT); Tauri's MPL HTML crates run only at compile time.
  * Anywhere (shipped, build or dev tools): no GPL, AGPL, LGPL, SSPL, no proprietary,
    no unknown licence.
Writes docs/license-audit.txt. Exit 0 = clean, 1 = problem.
Usage: python3 scripts/license_audit.py
"""
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OURS = {"teksheet", "teksheet-core"}
ALLOWED = {
    "MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "0BSD", "ISC", "Zlib",
    "Unicode-3.0", "Unicode-DFS-2016",
}
# Permissive but outside the shipped allow-list: fine for build/dev tools only.
OTHER_PERMISSIVE = {"Unlicense", "CC0-1.0", "BSL-1.0", "CC-BY-4.0", "BlueOak-1.0.0", "Python-2.0", "CDLA-Permissive-2.0"}
WEAK = {"MPL-2.0"}
COPYLEFT = re.compile(r"\b(A?GPL|LGPL|SSPL|EUPL|CDDL|OSL|BUSL|Commons-Clause)", re.I)
RANK = {"ok": 0, "permissive": 1, "mpl": 2, "unknown": 3, "copyleft": 4}


def classify(expr):
    """Best way to take an SPDX expression: ok, permissive, mpl, unknown or copyleft."""
    if not expr:
        return "unknown"
    e = re.sub(r"\s+", " ", expr.replace("/", " OR ").replace("(", " ").replace(")", " ")).strip()
    best = "copyleft"
    for alt in re.split(r" OR ", e, flags=re.I):
        worst = "ok"
        for ident in re.split(r" AND ", alt, flags=re.I):
            ident = re.sub(r" WITH .*", "", ident, flags=re.I).strip().rstrip("+")
            if ident in ALLOWED:
                c = "ok"
            elif ident in OTHER_PERMISSIVE:
                c = "permissive"
            elif ident in WEAK:
                c = "mpl"
            elif COPYLEFT.search(ident):
                c = "copyleft"
            else:
                c = "unknown"
            if RANK[c] > RANK[worst]:
                worst = c
        if RANK[worst] < RANK[best]:
            best = worst
    return best


def npm_packages():
    lock = json.loads((ROOT / "package-lock.json").read_text(encoding="utf8"))
    out = []
    for path, info in lock["packages"].items():
        if not path:
            continue
        name = info.get("name") or path.split("node_modules/")[-1]
        lic = info.get("license")
        if not lic:
            try:
                pj = json.loads((ROOT / path / "package.json").read_text(encoding="utf8"))
                lic = pj.get("license") or " OR ".join(l.get("type", "") if isinstance(l, dict) else str(l) for l in pj.get("licenses", []))
            except OSError:
                pass
        if isinstance(lic, dict):
            lic = lic.get("type")
        out.append({"eco": "npm", "name": name, "version": info.get("version"), "license": lic or None,
                    "shipped": not info.get("dev") and not info.get("optional") and not info.get("devOptional")})
    return out


TREE_LINE = re.compile(r"^(\S+) v(\S+)")


def shipped_closure(target, root_pkg):
    """Crates compiled into the app for one target, as name@version (TekWave 0.2's method).

    "cargo tree" resolves features the way the build does: build scripts, dev dependencies and proc-macros (with
    everything below them) are left out. "cargo metadata" merged those, which wrongly counted Tauri's compile-time
    HTML crates (cssparser, selectors, ...) and proc-macros as shipped."""
    r = subprocess.run(["cargo", "tree", "--locked", "-p", root_pkg, "--target", target, "-e", "normal,no-proc-macro",
                        "--prefix", "none", "--format", "{p}"], cwd=ROOT, check=True, capture_output=True, text=True)
    out = set()
    for line in r.stdout.splitlines():
        m = TREE_LINE.match(line.strip())
        if m:
            out.add(m.group(1) + "@" + m.group(2))
    return out


def cargo_packages():
    def run(extra):
        r = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", *extra], cwd=ROOT, check=True, capture_output=True)
        return json.loads(r.stdout)

    allm = run([])
    shipped = set()
    for target in ["x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin"]:
        shipped |= shipped_closure(target, 'teksheet')
    out = []
    for p in allm["packages"]:
        if p["name"] in OURS and not p.get("source"):
            continue
        lic = p.get("license") or ("file:" + p["license_file"] if p.get("license_file") else None)
        out.append({"eco": "cargo", "name": p["name"], "version": p["version"], "license": lic,
                    "shipped": (p["name"] + "@" + p["version"]) in shipped})
    return out


def main():
    pkgs = npm_packages() + cargo_packages()
    for p in pkgs:
        p["class"] = classify(p["license"])
    bad = [p for p in pkgs if p["class"] in ("copyleft", "unknown") or (p["shipped"] and p["class"] == "permissive") or (p["shipped"] and p["class"] == "mpl")]
    mpl = [p for p in pkgs if p["class"] == "mpl" and not p["shipped"]]   # build tools only; shipped MPL is a problem above
    tools_only = [p for p in pkgs if p["class"] == "permissive" and not p["shipped"]]
    counts = {}
    for p in pkgs:
        k = p["license"] or "(none)"
        counts[k] = counts.get(k, 0) + 1

    tag = lambda p: "  [shipped]" if p["shipped"] else "  [build/dev only]"
    lines = ["TekSheet license audit", ""]
    for eco in ("npm", "cargo"):
        e = [p for p in pkgs if p["eco"] == eco]
        lines.append(f"{eco}: {len(e)} packages ({sum(p['shipped'] for p in e)} shipped in the app)")
    lines += ["", f"Problems (GPL/AGPL/LGPL/SSPL, unknown, or a shipped licence outside the allow-list): {len(bad)}"]
    lines += [f"  {p['eco']} {p['name']}@{p['version']}  {p['license'] or '(no license field)'}{tag(p)}" for p in bad]
    lines += ["", f"MPL-2.0 in build tools only (not in the app; shipped MPL counts as a problem): {len(mpl)}"]
    lines += [f"  {p['eco']} {p['name']}@{p['version']}  {p['license']}{tag(p)}" for p in mpl]
    lines += ["", f"Other permissive licences, build/dev tools only (not in the app): {len(tools_only)}"]
    lines += [f"  {p['eco']} {p['name']}@{p['version']}  {p['license']}" for p in tools_only]
    lines += ["", "License expressions seen:"]
    lines += [f"  {n:4d}  {l}" for l, n in sorted(counts.items(), key=lambda x: -x[1])]
    lines += ["", "RESULT: FAIL" if bad else "RESULT: PASS - zero GPL/AGPL/LGPL/SSPL, zero unknown, shipped parts all on the allow-list"]
    text = "\n".join(lines)
    print(text)
    (ROOT / "docs").mkdir(exist_ok=True)
    (ROOT / "docs" / "license-audit.txt").write_text(text + "\n", encoding="utf8")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
