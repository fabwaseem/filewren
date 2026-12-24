# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum
"""Write THIRD-PARTY.md from what is shipped on any system: Rust crates, npm packages, fonts, PDFium and the
text reader. Stops when a licence may not be combined with AGPL-3.0. Needs one finished build, because Tesseract
is unpacked by it, or TESSERACT_RS_CACHE_DIR pointing to that folder. Run: python tools/notices.py"""
import collections, glob, hashlib, json, os, re, subprocess, sys

meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked"], cwd="src-tauri", capture_output=True, check=True).stdout)
# "cargo tree" knows what ends up in the program. The metadata would also count what only the build uses.
tree = subprocess.run(["cargo", "tree", "--locked", "--target", "all", "-e", "normal", "--prefix", "none", "--format", "{p}"], cwd="src-tauri", capture_output=True, check=True, text=True, encoding="utf8").stdout
used = {tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()}
items = [(p["name"], p["version"], p["license"], os.path.dirname(p["manifest_path"])) for p in meta["packages"] if (p["name"], "v" + p["version"]) in used and p["name"] != "filewren"]
npm = json.loads(subprocess.run("pnpm licenses list --prod --json", shell=True, capture_output=True, check=True).stdout)
for kind, ps in npm.items():
    items += [(p["name"], ", ".join(p["versions"]), kind, p["paths"][0]) for p in ps]
fonts = json.load(open("package.json", encoding="utf8"))["devDependencies"]
for name in fonts:
    if name.startswith("@expo-google-fonts/"):
        d = f"node_modules/{name}"
        items.append((name, json.load(open(d + "/package.json", encoding="utf8"))["version"], "OFL-1.1 (font), MIT (package)", d))
third = ".native/build/0.6.1/third_party"
items.append(("Tesseract OCR", open(third + "/tesseract/VERSION").read().strip(), "Apache-2.0", third + "/tesseract"))
items.append(("Leptonica", "1.87.0", "BSD-2-Clause", third + "/leptonica"))
# Licences that may be combined and passed on with AGPL-3.0, by the lists of the FSF and SPDX.
FINE = {"MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "Unlicense", "CC0-1.0", "BSL-1.0", "MPL-2.0", "OFL-1.1", "Unicode-3.0", "Unicode-DFS-2016", "bzip2-1.0.6", "LGPL-2.1-or-later", "NCSA"}


def fits(licence):
    """AND needs every part, OR needs one. "/" is an old way to write OR."""
    t = re.findall(r"[()]|[^\s()]+", licence.replace("/", " OR ").replace(" (font), ", " AND ").replace(" (package)", "").replace(" (font)", ""))
    def either():
        v = both()
        while t and t[0] == "OR":
            t.pop(0); v = both() or v
        return v
    def both():
        v = one()
        while t and t[0] == "AND":
            t.pop(0); v = one() and v
        return v
    def one():
        x = t.pop(0)
        if x == "(":
            v = either(); t.pop(0); return v
        if t and t[0] == "WITH":
            t.pop(0); t.pop(0)
        return x in FINE
    return either()


bad = [i[:3] for i in items if not i[2] or not fits(i[2])]
if bad:
    sys.exit(f"Licences to look at: {bad}")
texts, users, bare = {}, collections.defaultdict(list), []
for name, version, kind, d in sorted(items):
    found = [f for f in glob.glob(d + "/*") if os.path.isfile(f) and re.search(r"licen[cs]e|copying|notice|copyright|unlicense", os.path.basename(f), re.I) and not f.endswith((".rs", ".js", ".html"))]
    for f in found:
        t = open(f, encoding="utf8", errors="replace").read().strip()
        k = hashlib.sha1(re.sub(r"\s+", " ", t).encode()).hexdigest()
        texts[k] = t
        users[k].append(f"{name} {version}")
    if not found:
        bare.append(f"{name} {version} ({kind})")
out = ["# Third-party software", "", "Filewren is built with the software below. Each part keeps its own licence. All of them may be combined with the GNU AGPL, version 3, which covers Filewren itself. The list names every part used on Windows, Linux or macOS; no single system uses all of them.", "",
       "**PDFium** (chromium/8179, BSD-3-Clause and Apache-2.0) is shipped unmodified, as `pdfium.dll`, `libpdfium.so` or `libpdfium.dylib`. Its full notices are in `licences/pdfium.txt`.", "",
       "**Tesseract language files** (tessdata_fast: eng, deu, fra, spa, ita, nld, por, pol; Apache-2.0) are shipped unmodified in `tessdata`. The Apache text is below.", "",
       "Crates under MPL-2.0 are used unmodified. Their source is at https://crates.io under the names and versions listed.", "", "## Parts", ""]
out += [f"- {n} {v}: {k}" for n, v, k, _ in sorted(items)]
if bare:
    out += ["", "These packages publish no separate licence file; the licence named above applies: " + ", ".join(bare) + "."]
out += ["", "## Licence texts"]
for k, t in sorted(texts.items(), key=lambda x: -len(users[x[0]])):
    out += ["", "### " + ", ".join(users[k]), "", "```text", t.replace("```", "'''"), "```"]
open("THIRD-PARTY.md", "w", encoding="utf8", newline="\n").write("\n".join(out) + "\n")
print(len(items), "parts,", len(texts), "texts,", len(bare), "without a file,", os.path.getsize("THIRD-PARTY.md") // 1024, "KB")
