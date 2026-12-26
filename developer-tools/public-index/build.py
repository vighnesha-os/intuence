#!/usr/bin/env python3
# Control K4 of TASKS item 358: an earlier product name, Origin OS, which the product-name gate must refuse. A draft that never merges.
"""Build the public site of Intuence Operating System: a home page and a static, reviewed index of the public files.

Python's standard library alone. Only regular blobs in HEAD and files.json are read. No source
content is executed, no working-tree file is copied, and publication requires a live public-repo
check.
"""

import argparse
from collections import Counter
import hashlib
import html
from html.parser import HTMLParser
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
from urllib.parse import quote, urlsplit
from urllib.error import HTTPError
from urllib.request import Request, urlopen
import xml.etree.ElementTree as ET

REPOSITORY = "Intuence/intuence"
BASE_URL = "https://intuence.github.io/intuence/"
MANIFEST = "developer-tools/public-index/files.json"
GITHUB = "https://github.com/" + REPOSITORY
SPONSORS = "https://github.com/sponsors/vighnesha-os"
MAX_BYTES = 2 * 1024 * 1024
# The images of the site, by the name each is published under, and the bytes each must begin with.
# files.json says which committed file each one is: the two architecture diagrams are docs/assets/'s own
# files, published as they are, with no second copy in the repository (TASKS item 377).
IMAGES = {"intuence-wordmark.png": b"\x89PNG\r\n\x1a\n", "intuence-icon.png": b"\x89PNG\r\n\x1a\n",
          "architecture-layers.svg": b"<svg ", "architecture-startup.svg": b"<svg "}
# What an SVG image may not hold. A reader can open one on its own, where no page's policy reaches, so it
# must load and run nothing: no script, no handler, no foreign markup, and no reference but to itself.
SVG_REFUSED = re.compile(rb"<script|<foreignObject|javascript:|@import|\son[a-zA-Z]+\s*=|href\s*=\s*[\"'](?!#)|url\(\s*[\"']?(?!#)",
                         re.IGNORECASE)
MAX_IMAGE_BYTES = 256 * 1024
# The home page's budget: its HTML, the stylesheet and its images together, as bytes before any
# compression. A build over it says so in a warning and still publishes, as a file that grew too large does.
HOME_BUDGET = 100 * 1024
MAX_STYLE_BYTES = 20 * 1024
EXTENSIONS = {".rs", ".md", ".toml", ".txt", ".py", ".sh", ".yml", ".yaml", ".iface", ".in", ".lock", ".json"}
NAMES = {"CODEOWNERS", "LICENSE-MIT", "LICENSE-APACHE", ".gitignore", "rustc-commit-hash"}
BLOCKED_PARTS = {"private", "secrets", "credentials", ".git", ".ssh", ".aws", ".gnupg", "specifications", "node_modules", "target"}
BLOCKED_PREFIXES = ("boot/uefi/trust/", "security/crypto/tests/vectors/", "security/random/src/testdata/", "docs/hardware/records/")
SECRET_PATTERNS = [
    re.compile(r"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----"),
    re.compile(r"\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,})\b"),
    re.compile(r"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b"),
    re.compile(r"\bAIza[0-9A-Za-z_-]{35}\b"),
    re.compile(r"\bsk-(?:proj-|ant-)?[A-Za-z0-9_-]{32,}\b"),
    re.compile(r"https?://[^\s/:<>]+:[^\s/@<>]+@", re.I),
    re.compile(r'''(?im)^\s*["']?(?:api[_-]?key|access[_-]?token|client[_-]?secret|password)["']?\s*[:=]\s*["'][A-Za-z0-9_+/=-]{20,}["']'''),
]
# The site's colours. The stylesheet is made from them, and the tests compute the contrast of every pair
# that `pairs` gives from the same values (WCAG 2.2, 1.4.3 for text and 1.4.11 for the focus ring).
BRAND = "#2804fb"
CREAM = "#fff8a6"
# Dark ink on cream, in both schemes: the selection and the skip link.
INK_ON_CREAM = "#14122b"
LIGHT = {"page": "#ffffff", "panel": "#f5f4fc", "raised": "#ffffff", "code": "#f7f6fd", "line": "#dcd9ee",
         "ink": "#14122b", "soft": "#524f6b", "link": "#2804fb", "focus": "#2804fb",
         "done": "#2804fb", "built": "#7f6ffc", "part": "#bfb7fe", "rest": "#e5e3f1"}
DARK = {"page": "#0c0a1d", "panel": "#141230", "raised": "#1a1838", "code": "#110f27", "line": "#2e2b4f",
        "ink": "#eeedf8", "soft": "#b1aecb", "link": "#bcb4ff", "focus": "#fff8a6",
        "done": "#fff8a6", "built": "#8f80fc", "part": "#4b4299", "rest": "#252243"}
# On the brand's blue, the same in both schemes: the hero, its card and the buttons.
ON_BRAND = {"brand": BRAND, "cream": CREAM, "brand-2": "#3a1dfc", "brand-glow": "#5a3dff", "brand-line": "#6b55ff",
            "cream-soft": "#e6dfb2"}


def pairs():
    """Every pair of colours the pages put together as text on a background or as a focus ring, as
    (what, colour, background, the least contrast it must have)."""
    found = []
    for scheme, colours in [("light", LIGHT), ("dark", DARK)]:
        for text in ["ink", "soft", "link"]:
            for ground in ["page", "panel", "raised"]:
                found.append((f"{scheme}: {text} on {ground}", colours[text], colours[ground], 4.5))
        found.append((f"{scheme}: ink on code", colours["ink"], colours["code"], 4.5))
        for ground in ["page", "panel", "raised", "code"]:
            found.append((f"{scheme}: the focus ring on {ground}", colours["focus"], colours[ground], 3.0))
    for ground in ["brand", "brand-2", "brand-glow"]:
        found.append((f"cream on {ground}", CREAM, ON_BRAND[ground], 4.5))
    for ground in ["brand", "brand-2"]:
        found.append((f"soft cream on {ground}", ON_BRAND["cream-soft"], ON_BRAND[ground], 4.5))
    found.append(("the brand's blue on cream", BRAND, CREAM, 4.5))
    found.append(("the brand's blue on white", BRAND, "#ffffff", 4.5))
    found.append(("dark ink on cream", INK_ON_CREAM, CREAM, 4.5))
    return found


def _variables(colours):
    return "".join(f"--{name}:{value};" for name, value in colours.items())


# The one stylesheet, served from the site itself. It names no other address: no `url(`, no `@import`,
# no font from elsewhere. The pages carry no script and no inline style (see CSP).
STYLE = (":root{color-scheme:light dark;--mono:ui-monospace,\"SF Mono\",\"Cascadia Code\",Menlo,Consolas,monospace;"
         + _variables(ON_BRAND) + _variables(LIGHT) + "}\n@media(prefers-color-scheme:dark){:root{" + _variables(DARK) + "}}\n" + r"""
*,*::before,*::after{box-sizing:border-box}
html{-webkit-text-size-adjust:100%;text-size-adjust:100%;scroll-padding-top:5rem}
body{margin:0;font:1.0625rem/1.65 ui-sans-serif,system-ui,-apple-system,"Segoe UI",Roboto,"Helvetica Neue",Arial,sans-serif;
color:var(--ink);background:var(--page);-webkit-font-smoothing:antialiased;display:flex;flex-direction:column;min-height:100vh;
min-height:100dvh}
main{flex:1 0 auto;width:100%}
::selection{background:var(--cream);color:#14122b}
a{color:var(--link);text-decoration-thickness:.07em;text-underline-offset:.2em}
a:hover{text-decoration-thickness:.14em}
:focus-visible{outline:3px solid var(--focus);outline-offset:3px;border-radius:.3rem}
h1,h2,h3{margin:0;line-height:1.15;letter-spacing:-.02em;text-wrap:balance}
h2{font-size:clamp(1.6rem,1.15rem + 1.9vw,2.35rem);font-weight:800}
h3{font-size:1.12rem;line-height:1.3;letter-spacing:-.01em}
p{margin:0 0 1em;max-width:66ch;text-wrap:pretty}
h2+p,h2+ul{margin-top:.9rem}
.wrap{max-width:74rem;margin-inline:auto;padding-inline:clamp(1.25rem,4vw,2.5rem)}
.skip{position:absolute;left:1rem;top:-6rem;z-index:20;padding:.6rem 1rem;border-radius:.6rem;background:var(--cream);
color:#14122b;font-weight:700}
.skip:focus{top:1rem}
.muted{color:var(--soft);font-size:.93rem}

.top{position:sticky;top:0;z-index:10;border-bottom:1px solid var(--line);background:var(--page);
background:color-mix(in srgb,var(--page) 82%,transparent);-webkit-backdrop-filter:saturate(1.6) blur(14px);
backdrop-filter:saturate(1.6) blur(14px)}
.top nav{display:flex;align-items:center;flex-wrap:wrap;gap:.15rem 1.4rem;min-height:3.9rem;padding-block:.55rem}
.brand{display:inline-flex;align-items:center;gap:.65rem;margin-right:auto;color:var(--ink);font-weight:800;
letter-spacing:-.015em;text-decoration:none}
.brand svg{flex:none;width:1.9rem;height:1.9rem;border-radius:.5rem}
.top a.plain{padding:.4rem .1rem;color:var(--ink);font-size:.97rem;font-weight:600;text-decoration:none}
.top a.plain:hover{color:var(--link);text-decoration:underline}
.btn{display:inline-flex;align-items:center;justify-content:center;padding:.72rem 1.25rem;border:2px solid var(--brand);
border-radius:999px;font-weight:700;line-height:1.2;text-decoration:none;
transition:background-color .15s,color .15s,transform .15s}
.top .btn{padding:.42rem 1rem;background:var(--brand);color:var(--cream);font-size:.95rem}
.top .btn:hover{background:var(--cream);color:var(--brand)}
@media(max-width:34rem){.top{position:static}.brand{flex-basis:100%}.actions .btn{flex:1 1 100%}}

.hero{position:relative;isolation:isolate;overflow:clip;background:var(--brand);color:var(--cream)}
.hero::before{content:"";position:absolute;inset:0;z-index:-1;
background:radial-gradient(46rem 30rem at 100% 100%,var(--brand-glow),transparent 70%)}
.hero .wrap{padding-block:clamp(1.25rem,3.5vw,2.75rem) clamp(4.5rem,9vw,7rem)}
.hero img{--w:min(920px,122%);display:block;width:var(--w);height:auto;margin-left:calc(var(--w)*-.0985)}
.hero-grid{display:grid;align-items:end;gap:2.5rem clamp(2rem,5vw,4.5rem);
grid-template-columns:minmax(0,1.2fr) minmax(0,.8fr);margin-top:clamp(.5rem,2vw,1.5rem)}
.hero h1{max-width:15ch;font-size:clamp(2.1rem,1.15rem + 3.7vw,3.8rem);font-weight:800;line-height:1.05;letter-spacing:-.03em}
.hero .lede{max-width:42ch;margin:1.2rem 0 0;font-size:clamp(1.08rem,1rem + .45vw,1.3rem);line-height:1.5}
.pill{display:inline-flex;align-items:center;gap:.6rem;margin:0 0 1.2rem;padding:.32rem .9rem;border:1px solid var(--brand-line);
border-radius:999px;background:var(--brand-2);font-size:.88rem;font-weight:600}
.pill::before{content:"";flex:none;width:.55rem;height:.55rem;border-radius:50%;background:var(--cream)}
.actions{display:flex;flex-wrap:wrap;gap:.75rem;margin-top:1.9rem}
.hero .btn{border-color:var(--cream);color:var(--cream)}
.hero .btn.primary,.hero .btn:hover{background:var(--cream);color:var(--brand)}
.hero .btn.primary:hover{border-color:#fff;background:#fff}
.hero :focus-visible{outline-color:var(--cream)}
.edge{position:absolute;inset:auto 0 -1px;display:block;width:100%;height:clamp(1.5rem,4vw,3rem);fill:var(--page)}
@media(prefers-color-scheme:light){.hero{--band:clamp(1.5rem,4vw,3rem)}
.hero::after{content:"";position:absolute;inset:auto 0 0;height:var(--band);background:#000}
.edge{bottom:calc(var(--band) - 1px);fill:#000}}
@media(max-width:60rem){.hero-grid{grid-template-columns:minmax(0,1fr)}}

.snap{padding:1.4rem 1.5rem;border:1px solid var(--brand-line);border-radius:1.25rem;background:var(--brand-2);
--done:var(--cream);--built:#dcd7ff;--part:#a195ff;--rest:#2a10d8}
.snap h2{font-size:1.05rem;font-weight:700;letter-spacing:0}
.snap p{margin:.35rem 0 1.1rem;color:var(--cream-soft);font-size:.93rem;line-height:1.5}
.snap a{color:var(--cream);font-size:.95rem;font-weight:600}
.bar{display:block;width:100%;height:.8rem;overflow:hidden;border-radius:999px;box-shadow:0 0 0 1px var(--cream-soft)}
.bar .done{fill:var(--done)}.bar .built{fill:var(--built)}.bar .part{fill:var(--part)}.bar .rest{fill:var(--rest)}
.stats{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:.9rem 1.25rem;margin:1.1rem 0 1.2rem}
.stats dt{display:flex;align-items:center;gap:.5rem;color:var(--cream-soft);font-size:.86rem}
.stats dt i{flex:none;width:.7rem;height:.7rem;border-radius:.22rem;box-shadow:0 0 0 1px var(--cream-soft)}
.stats i.done{background:var(--done)}.stats i.built{background:var(--built)}.stats i.part{background:var(--part)}
.stats i.rest{background:var(--rest)}
.stats dd{display:flex;align-items:baseline;gap:.5rem;margin:.1rem 0 0;font-variant-numeric:tabular-nums}
.stats b{font-size:1.75rem;font-weight:800;letter-spacing:-.02em}
.stats dd span{color:var(--cream-soft);font-size:.9rem}

.home section:not(.hero){padding-block:clamp(3.25rem,7vw,5.5rem)}
.alt{border-block:1px solid var(--line);background:var(--panel)}
.eyebrow{margin:0 0 .7rem;color:var(--link);font-size:.8rem;font-weight:700;letter-spacing:.14em;text-transform:uppercase}
.split{display:grid;gap:1.25rem clamp(2rem,6vw,5rem);grid-template-columns:minmax(0,.85fr) minmax(0,1.15fr)}
.split p:last-child{margin-bottom:0}
.lead{color:var(--soft);font-size:1.15rem}
.grid{display:grid;gap:1.25rem;grid-template-columns:repeat(auto-fit,minmax(min(100%,19rem),1fr));margin-top:2rem}
.grid.four{grid-template-columns:repeat(auto-fit,minmax(min(100%,15rem),1fr))}
.diagrams{display:grid;gap:1.5rem;margin-top:2rem}
.diagrams figure{margin:0}
.diagrams img{display:block;width:100%;height:auto;border:1px solid var(--line);border-radius:1.15rem}
.card{padding:clamp(1.25rem,2.5vw,1.75rem);border:1px solid var(--line);border-radius:1.15rem;background:var(--raised)}
.card>:last-child{margin-bottom:0}
.card h2{margin-bottom:.3rem;font-size:1.35rem}
.checks{display:grid;gap:1.15rem;margin:1.25rem 0 0;padding:0;list-style:none}
.checks li{display:grid;grid-template-columns:1.35rem minmax(0,1fr);column-gap:.85rem}
.checks li::before{content:"";grid-row:1/span 2;width:1.35rem;height:1.35rem;margin-top:.12rem}
.checks h3,.checks p{grid-column:2}
.checks p{margin:.2rem 0 0;color:var(--soft);font-size:.98rem}
.yes li::before{background:var(--done);clip-path:polygon(12% 50%,0 63%,37% 100%,100% 27%,88% 14%,37% 73%)}
.no li::before{border:.16rem solid var(--soft);border-radius:50%}
.goals{counter-reset:goal}
.goal{counter-increment:goal}
.goal::before{content:"0" counter(goal);display:block;margin-bottom:.9rem;color:var(--link);font:800 .95rem/1 var(--mono);
letter-spacing:.05em}
.goal h3{font-size:1.2rem}
.goal p{margin:.8rem 0 0;color:var(--soft);font-size:.98rem}
.goal b{color:var(--ink)}
a.card{display:block;color:var(--ink);text-decoration:none;transition:border-color .15s,transform .15s,box-shadow .15s}
a.card h3{color:var(--link)}
a.card h3::after{content:" \2192"}
a.card p{margin:.35rem 0 0;color:var(--soft);font-size:.97rem}
a.card:hover{border-color:var(--link)}
.note{max-width:none;margin:2.5rem 0 0;padding-top:1.25rem;border-top:1px solid var(--line)}
@media(max-width:52rem){.split{grid-template-columns:minmax(0,1fr)}}

.list{display:grid;gap:.5rem;grid-template-columns:repeat(auto-fill,minmax(min(100%,15rem),1fr));margin:1.5rem 0 0;padding:0;
list-style:none}
.list a{display:flex;align-items:center;gap:.65rem;height:100%;padding:.6rem .8rem;border:1px solid var(--line);
border-radius:.7rem;background:var(--raised);color:var(--ink);font:500 .92rem/1.35 var(--mono);text-decoration:none;
overflow-wrap:anywhere}
.list a:hover{border-color:var(--link);color:var(--link)}
.list a::before{content:"";flex:none;width:1.05rem;height:1.05rem;background:var(--soft);
clip-path:polygon(14% 0,62% 0,86% 24%,86% 100%,14% 100%)}
.list .dir a::before{background:var(--link);clip-path:polygon(0 12%,40% 12%,50% 26%,100% 26%,100% 88%,0 88%)}

.doc{padding-block:clamp(1.5rem,4vw,2.75rem) clamp(3rem,7vw,5rem)}
.crumbs{display:flex;flex-wrap:wrap;gap:.2rem .45rem;margin:0 0 1.4rem;padding:0;color:var(--soft);
font:500 .9rem/1.5 var(--mono);list-style:none;overflow-wrap:anywhere}
.crumbs li+li::before{content:"/";margin-right:.45rem}
.crumbs a{text-decoration:none}
.crumbs a:hover{text-decoration:underline}
.doc h1{font:700 clamp(1.25rem,.95rem + 1.5vw,1.9rem)/1.25 var(--mono);letter-spacing:-.02em;overflow-wrap:anywhere}
.meta{display:flex;flex-wrap:wrap;gap:.25rem 1.1rem;max-width:none;margin:.7rem 0 1.6rem;color:var(--soft);font-size:.93rem}
pre{margin:0;padding:1.25rem 1.4rem;border:1px solid var(--line);border-radius:1rem;background:var(--code);
font:.875rem/1.65 var(--mono);white-space:pre-wrap;overflow-wrap:anywhere;tab-size:4}
.lost{padding-block:clamp(4rem,12vw,8rem);text-align:center}
.lost h1{font-size:clamp(2rem,6vw,3.5rem);font-weight:800}
.lost p{margin:1rem auto 0}

footer{padding-block:2.75rem;border-top:1px solid var(--line);background:var(--panel);color:var(--soft);font-size:.93rem}
.foot{display:grid;gap:1.75rem 3rem;grid-template-columns:repeat(auto-fit,minmax(min(100%,13rem),1fr))}
.foot h2{margin-bottom:.6rem;color:var(--ink);font-size:.8rem;font-weight:700;letter-spacing:.14em;text-transform:uppercase}
.foot ul{display:grid;gap:.35rem;margin:0;padding:0;list-style:none}
.foot p{margin-bottom:.6rem}

@media(prefers-reduced-motion:no-preference){
html{scroll-behavior:smooth}
@view-transition{navigation:auto}
a.card:hover,.btn:hover{transform:translateY(-2px)}
a.card:hover{box-shadow:0 .9rem 2rem -1.2rem var(--link)}
@supports(animation-timeline:view()){
.card{animation:rise linear both;animation-timeline:view();animation-range:entry 0% entry 60%}
@keyframes rise{from{opacity:0;transform:translateY(1.25rem)}to{opacity:1;transform:none}}}}
@media print{.top,.skip,.actions,.edge,footer nav{display:none}body{font-size:11pt}.hero,.snap{background:none;color:#000}
.hero::before,.hero::after{display:none}pre{padding:0;border:0}}
""")
STYLE_NAME = "site-" + hashlib.sha256(STYLE.encode("utf-8")).hexdigest()[:10] + ".css"
# What each page lets itself load: its own stylesheet and its own images, and nothing else. GitHub Pages
# sets no response header of the site's choosing, so the policy is a meta element, the first in the head.
CSP = "default-src 'none'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'"
# The icon's own shapes (assets/branding/intuence-icon.svg), drawn in the header. It is markup, not a file.
MARK = ('<svg viewBox="0 0 500 500" aria-hidden="true" focusable="false"><rect width="500" height="500" fill="#2804FB"/>'
        '<rect x="218" y="110" width="64" height="220" fill="#FFF8A6"/><path d="M130,395 C151,381 169,381 190,395 '
        'C211,409 229,409 250,395 C271,381 289,381 310,395 C331,409 349,409 370,395" fill="none" stroke="#FFF8A6" '
        'stroke-width="26" stroke-linecap="round"/></svg>')
# The hero's lower edge: one wave, as under the wordmark.
EDGE = ('<svg class="edge" viewBox="0 0 1440 48" preserveAspectRatio="none" aria-hidden="true" focusable="false">'
        '<path d="M0,24 C120,2 240,2 360,24 S600,46 720,24 S960,2 1080,24 S1320,46 1440,24 V48 H0 Z"/></svg>')


def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args])


class PublicMetadata(HTMLParser):
    """Read GitHub's repository identity/visibility fields only in the page head."""

    def __init__(self):
        super().__init__()
        self.in_head = False
        self.fields = {}
        self.duplicate = False

    def handle_starttag(self, tag, attrs):
        if tag == "head":
            self.in_head = True
        if tag == "body":
            self.in_head = False
        data = dict(attrs)
        name = data.get("name", "")
        if tag == "meta" and self.in_head and name in {
            "octolytics-dimension-repository_nwo", "octolytics-dimension-repository_public"
        }:
            self.duplicate |= name in self.fields
            self.fields[name] = data.get("content")

    def handle_endtag(self, tag):
        if tag == "head":
            self.in_head = False


def check_public_page():
    """An independent anonymous endpoint, for rate-limited shared Actions runners."""
    url = "https://github.com/" + REPOSITORY
    request = Request(url, headers={"User-Agent": "intuence-public-file-index", "Cache-Control": "no-cache"})
    with urlopen(request, timeout=30) as response:
        if response.status != 200 or response.geturl() != url:
            raise ValueError("Publication refused: public repository page is unavailable")
        raw = response.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise ValueError("Publication refused: repository page exceeds the visibility-check bound")
    metadata = PublicMetadata()
    metadata.feed(raw.decode("utf-8"))
    if metadata.duplicate or metadata.fields != {
        "octolytics-dimension-repository_nwo": REPOSITORY,
        "octolytics-dimension-repository_public": "true",
    }:
        raise ValueError("Publication refused: repository page does not confirm public visibility")


def check_public():
    """Never use authentication to establish public visibility."""
    request = Request("https://api.github.com/repos/" + REPOSITORY,
                      headers={"Accept": "application/vnd.github+json", "User-Agent": "intuence-public-file-index"})
    try:
        with urlopen(request, timeout=30) as response:
            metadata = json.load(response)
    except HTTPError as error:
        if error.code not in {403, 429}:
            raise
        check_public_page()
        print("Confirmed public visibility through anonymous GitHub page metadata (API rate limited).")
        return
    if metadata.get("private") is not False or metadata.get("visibility") != "public" or metadata.get("full_name") != REPOSITORY:
        raise ValueError("Publication refused: repository is not confirmed public")


def entries(root):
    result = {}
    for record in git(root, "ls-tree", "-rz", "--full-tree", "HEAD").split(b"\0"):
        if record:
            meta, raw_path = record.split(b"\t", 1)
            mode, kind, sha = meta.decode("ascii").split()
            result[raw_path.decode("utf-8")] = (mode, kind, sha)
    return result


def path_reason(path):
    p = PurePosixPath(path)
    parts = path.split("/")
    if not path or p.is_absolute() or any(x in {"", ".", ".."} for x in parts) or "\\" in path or any(ord(x) < 32 for x in path):
        return "unsafe path"
    if any(x.lower() in BLOCKED_PARTS for x in parts):
        return "restricted path"
    if path.startswith(BLOCKED_PREFIXES):
        return "key material, raw logs or test data"
    name = p.name.lower()
    if name.startswith(".env") or re.search(r"(?:secret|credential|private[-_]key|id_rsa|id_ed25519)", name):
        return "sensitive filename"
    if any(x.startswith(".") for x in parts) and parts[0] not in {".github", ".cargo", ".gitignore"}:
        return "hidden path"
    if p.suffix.lower() not in EXTENSIONS and p.name not in NAMES:
        return "unsupported type"
    return None


class TooLarge(ValueError):
    """A file over MAX_BYTES. If it is on the list, its page links to GitHub and does not hold it."""


def read_safe(root, path, entry):
    reason = path_reason(path)
    if reason:
        raise ValueError(reason)
    mode, kind, sha = entry
    if kind != "blob" or mode not in {"100644", "100755"}:
        raise ValueError("not a regular tracked file")
    if int(git(root, "cat-file", "-s", sha)) > MAX_BYTES:
        raise TooLarge("oversize file")
    raw = git(root, "cat-file", "blob", sha)
    text = raw.decode("utf-8")
    if any(ord(c) < 32 and c not in "\t\r\n" for c in text):
        raise ValueError("binary or control characters")
    if text.startswith("version https://git-lfs.github.com/spec/v1"):
        raise ValueError("Git LFS pointer")
    if any(pattern.search(text) for pattern in SECRET_PATTERNS):
        raise ValueError("potential secret; content withheld")
    return text


def read_image(root, name, path, inventory):
    """One of the site's images, from its committed blob: regular, small, and of its own kind."""
    if path not in inventory:
        raise ValueError(f"Publication refused: {name} is not a tracked file")
    mode, kind, sha = inventory[path]
    if kind != "blob" or mode not in {"100644", "100755"}:
        raise ValueError(f"Publication refused: {name} is not a regular tracked file")
    if int(git(root, "cat-file", "-s", sha)) > MAX_IMAGE_BYTES:
        raise ValueError(f"Publication refused: {name} is over the limit for an image")
    raw = git(root, "cat-file", "blob", sha)
    if not raw.startswith(IMAGES[name]):
        raise ValueError(f"Publication refused: {name} is not the kind of image its name says")
    if name.endswith(".svg") and SVG_REFUSED.search(raw):
        raise ValueError(f"Publication refused: {name} could load or run something")
    return raw


def progress(text):
    """The four states of PROGRESS.md's first table, as (name, count, share), or None if it is not as
    `cargo xtask progress` writes it. The home page then links to the page and gives no figures."""
    found = []
    for state in ["Done", "Built", "In progress", "Not started"]:
        row = re.search(rf"(?m)^\| {state} \| ([0-9,]+) \| ([0-9]+\.[0-9])% \|$", text or "")
        if row is None:
            return None
        found.append((state, row[1], row[2]))
    return found


def web_path(path):
    # The Pages artifact uploader excludes dot-prefixed path components.
    return "/".join("dot-" + part[1:] if part.startswith(".") else part for part in path.split("/"))


def file_url(path):
    return BASE_URL + "files/" + quote(web_path(path), safe="/") + ".html"


def tree_url(path):
    return BASE_URL + "tree/" + quote(web_path(path), safe="/") + "/"


def page(title, description, url, body, revision, verification="", noindex=False, home=False, kind="doc"):
    """One whole page. It loads its stylesheet and its images from the site alone, and holds no script
    and no inline style: the policy in its first meta element refuses anything else."""
    esc = html.escape
    doc = GITHUB + "/blob/main/"
    tag = f'<meta name="google-site-verification" content="{esc(verification, quote=True)}">' if verification else ""
    robots = '<meta name="robots" content="noindex">' if noindex else ""
    card = f'''<meta property="og:type" content="website"><meta property="og:site_name" content="Intuence Operating System">
<meta property="og:title" content="{esc(title, quote=True)}"><meta property="og:description" content="{esc(description, quote=True)}">
<meta property="og:url" content="{esc(url, quote=True)}"><meta property="og:image" content="{BASE_URL}intuence-wordmark.png">
<meta property="og:image:alt" content="The Intuence wordmark">''' if home else ""
    theme = f'<meta name="theme-color" content="{BRAND}">' if home else (
        f'<meta name="theme-color" media="(prefers-color-scheme:light)" content="{LIGHT["page"]}">'
        f'<meta name="theme-color" media="(prefers-color-scheme:dark)" content="{DARK["page"]}">')
    named = title if home else title + " · Intuence Operating System"
    return f'''<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="{CSP}">
<meta name="viewport" content="width=device-width,initial-scale=1"><meta name="color-scheme" content="light dark">{theme}
<title>{esc(named)}</title><meta name="description" content="{esc(description, quote=True)}">
<link rel="canonical" href="{esc(url, quote=True)}"><link rel="sitemap" type="application/xml" href="{BASE_URL}sitemap.xml">
<link rel="icon" type="image/png" href="{BASE_URL}intuence-icon.png"><link rel="stylesheet" href="{BASE_URL}{STYLE_NAME}">
{card}{tag}{robots}</head><body><a class="skip" href="#main">Skip to content</a>
<header class="top"><nav class="wrap" aria-label="Main navigation"><a class="brand" href="{BASE_URL}">{MARK}<span>Intuence Operating System</span></a>
<a class="plain" href="{BASE_URL}#architecture">Architecture</a><a class="plain" href="{BASE_URL}#files">Files</a>
<a class="plain" href="{doc}PROGRESS.md">Progress</a>
<a class="plain" href="{GITHUB}">GitHub</a><a class="btn" href="{SPONSORS}">Sponsor</a></nav></header>
<main id="main" class="{"home" if home else "wrap " + kind}">{body}</main>
<footer><div class="wrap foot"><div><h2>Intuence Operating System</h2><p>Intuence Operating System is in early development. Its source and
documents keep their own licences: MIT or Apache 2.0 for the project's own.</p></div>
<nav aria-label="Project"><h2>Project</h2><ul><li><a href="{GITHUB}">Source on GitHub</a></li>
<li><a href="{doc}PROGRESS.md">Progress</a></li><li><a href="{doc}docs/ROADMAP.md">Roadmap</a></li>
<li><a href="{doc}docs/ARCHITECTURE.md">Architecture</a></li>
<li><a href="{BASE_URL}#files">Files</a></li></ul></nav>
<nav aria-label="Take part"><h2>Take part</h2><ul><li><a href="{GITHUB}/discussions">Discussions</a></li>
<li><a href="{doc}CONTRIBUTING.md">Contributing</a></li><li><a href="{doc}SECURITY.md">Security reports</a></li>
<li><a href="{SPONSORS}">Sponsor</a></li></ul></nav>
<div><h2>This build</h2><p>Built from the main branch at <a href="{GITHUB}/commit/{revision}">{revision[:12]}</a>.</p>
<p><a href="{BASE_URL}sitemap.xml">Sitemap</a></p></div></div></footer></body></html>\n'''


def crumbs(path, folder=False):
    """The way down to a file or a folder: the index, each folder above it, and its own name."""
    esc = html.escape
    parts = path.split("/")
    trail = [f'<li><a href="{BASE_URL}#files">All files</a></li>']
    trail += [f'<li><a href="{esc(tree_url("/".join(parts[:depth])))}">{esc(parts[depth - 1])}</a></li>'
              for depth in range(1, len(parts))]
    trail.append(f'<li aria-current="page">{esc(parts[-1])}{"/" if folder else ""}</li>')
    return '<nav aria-label="Breadcrumb"><ol class="crumbs">' + "".join(trail) + "</ol></nav>"


def lines(text):
    """How many lines a file has, in words."""
    count = len(text.splitlines())
    return f"{count:,} line" + ("" if count == 1 else "s")


def size(count):
    """A file's size, in words."""
    return f"{count:,} bytes" if count < 1024 else f"{count / 1024:,.1f} KiB"


def home_page(figures, count, files):
    """The home page's body. Each claim in it is one that the README, docs/STATUS.md, docs/AUTHORSHIP.md,
    docs/ARCHITECTURE.md or ADR-0009 makes, and the figures are PROGRESS.md's own. The two diagrams are
    docs/ARCHITECTURE.md's own files (TASKS item 377)."""
    doc = GITHUB + "/blob/main/"
    counted = ""
    if figures:
        kinds = ["done", "built", "part", "rest"]
        at = 0.0
        bar = ""
        for kind, (_, _, share) in zip(kinds, figures):
            bar += f'<rect class="{kind}" x="{at:.1f}" width="{share}" height="4"/>'
            at += float(share)
        total = sum(int(number.replace(",", "")) for _, number, _ in figures)
        stats = "".join(f'<div><dt><i class="{kind}"></i>{state}</dt><dd><b>{number}</b> <span>{share}%</span></dd></div>'
                        for kind, (state, number, share) in zip(kinds, figures))
        counted = f'''<div class="snap" role="group" aria-labelledby="counted"><h2 id="counted">Requirements</h2>
<p>The progress page counts {total:,} requirements. This is how many are in each state, at this build.</p>
<svg class="bar" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true" focusable="false">{bar}</svg>
<dl class="stats">{stats}</dl><a href="{doc}PROGRESS.md">Read the progress page</a></div>'''
    return f'''<section class="hero"><div class="wrap">
<img src="{BASE_URL}intuence-wordmark.png" width="2000" height="500" alt="Intuence">
<div class="hero-grid"><div><p class="pill">In early development: Alpha 1 is out for testing</p>
<h1>An original operating system for desktops and servers</h1>
<p class="lede">Intuence Operating System has its own boot loader, its own kernel and its own drivers. It is written in Rust, in the open.</p>
<div class="actions"><a class="btn primary" href="{GITHUB}">See the source</a><a class="btn" href="{doc}PROGRESS.md">Follow the progress</a>
<a class="btn" href="{SPONSORS}">Sponsor the work</a></div></div>{counted}</div></div>{EDGE}</section>

<section id="status"><div class="wrap split"><div><p class="eyebrow">Status</p><h2>Where it stands</h2></div>
<div><p class="lead">Intuence Operating System is in early development. <a href="{doc}docs/ALPHA_PLAN.md">Alpha 1</a> is out: one
file that starts the system in QEMU, a free program that runs a computer inside yours, on a Mac, on Linux or on Windows. The system
checks itself, shows the result and stops. It is an early test version, not a product. <a href="{doc}docs/ALPHA_TEST_GUIDE.md">The
guide for testers</a> says how to try it.</p>
<p>What the finished system needs is written down as requirements, and the <a href="{doc}PROGRESS.md">progress page</a> counts
them. "Done" means that a requirement has passed all of its tests. "Built" means that it is written and tested, but has not
passed all of them yet.</p></div></div></section>

<section id="today" class="alt"><div class="wrap"><p class="eyebrow">Today</p>
<div class="grid"><div class="card"><h2>What it does today</h2>
<p class="muted">In a virtual machine:</p>
<ul class="checks yes">
<li><h3>It starts on its own</h3><p>Its boot loader checks the kernel's signature and starts it, and the kernel starts every processor.</p></li>
<li><h3>It keeps programs apart</h3><p>A program that tries to change another program's memory is ended, and the other one goes on.</p></li>
<li><h3>It lets programs talk</h3><p>Programs send each other messages through the kernel.</p></li>
<li><h3>It reaches a disk and a network</h3><p>Its own drivers write to a disk and read it back, get a network address and fetch a file.</p></li>
<li><h3>It draws</h3><p>A program has drawn its first full-screen picture.</p></li>
</ul></div>
<div class="card"><h2>What it does not do yet</h2>
<ul class="checks no">
<li><h3>Run on a real computer</h3><p>The kernel has run only in virtual machines. No computer is supported yet.</p></li>
<li><h3>Give you a desktop</h3><p>It has no windows and no installer, and you cannot type into it.</p></li>
<li><h3>Keep your data</h3><p>It is not ready for real work. Do not trust it with anything you need.</p></li>
</ul></div></div></div></section>

<section id="goals"><div class="wrap"><div class="split"><div><p class="eyebrow">Goals</p><h2>Three problems it sets out to solve</h2></div>
<div><p class="lead">Each is a goal, not yet a result. The <a href="{GITHUB}#why-intuence-operating-system">README</a> gives the approach
to each one, where it stands today, and the test that will show whether it is met.</p></div></div>
<div class="grid goals">
<div class="card goal"><h3>A computer that no app, and no driver made outside the project, can crash or use to spy on you</h3>
<p><b>Today:</b> in a virtual machine, small test programs run isolated from one another. The rules for permissions and for the
window system are written down, but neither is built.</p></div>
<div class="card goal"><h3>Updates that cannot leave the machine broken</h3>
<p><b>Today:</b> in a virtual machine, the loader checks the kernel's signature, made with a test key, before it starts the
kernel. Work on deployments and rollback has not begun.</p></div>
<div class="card goal"><h3>Running it never needs a terminal or a web page</h3>
<p><b>Today:</b> the desktop has only groundwork so far, such as a software renderer. Work on server administration has not
begun.</p></div>
</div></div></section>

<section id="architecture" class="alt"><div class="wrap"><div class="split"><div><p class="eyebrow">Architecture</p><h2>How it fits together</h2></div>
<div><p class="lead">Its layers, from the hardware to the programs, and how it starts up. A dashed part is planned and not built yet.
The <a href="{doc}docs/ARCHITECTURE.md">architecture page</a> says where each part is decided and built.</p></div></div>
<div class="diagrams"><figure><img src="{BASE_URL}architecture-layers.svg" width="1040" height="1100" loading="lazy"
alt="The layers of Intuence Operating System, top to bottom. Planned and dashed: Intuence Desktop and Intuence Server, the native GUI, desktop shell, compositor and applications, for milestone M8. User mode, ring 3, one address space per process: programs, with no ambient authority; system services and third-party drivers, both planned; each reaching the native SDK, and through it system.core, the system libraries&#x27; C interface. A thick arrow, system calls, crosses the user-kernel trust boundary into the Framekernel in ring 0, where safe Rust components reach the privileged framework frame/, outlined in orange, the kernel&#x27;s only unsafe Rust, through typed, safe interfaces. From frame/, arrows go to ACPI&#x27;s tables, to the devices&#x27; registers and to the IOMMU, which checks the devices&#x27; DMA. At the bottom, the UEFI firmware starts the boot loader, which checks both signatures, Ed25519 and ML-DSA, and then enters the kernel."></figure>
<figure><img src="{BASE_URL}architecture-startup.svg" width="1000" height="730" loading="lazy"
alt="How Intuence Operating System starts up, in six steps. 1, the firmware starts the boot loader. 2, the loader checks the kernel image&#x27;s signatures, loads it, and leaves the firmware&#x27;s boot services. 3, the kernel sets up its memory, interrupts and clock. 4, it reads ACPI&#x27;s tables and starts the other processors. 5, it starts its first programs in user mode. 6, every boot ends with a verdict on the kernel&#x27;s own checks, which run from step 3 on."></figure></div></div></section>

<section id="made"><div class="wrap"><div class="grid"><div class="card"><h2>What it is being built for</h2>
<p>Two editions are planned, Desktop and Server, with one kernel, one set of programming interfaces and one native desktop.</p>
<p>64-bit Intel and AMD computers of a generation introduced in 2026 or later. The
<a href="{doc}docs/adr/ADR-0009-hardware-targets.md">hardware decision</a> says exactly which.</p></div>
<div class="card"><h2>How it is made</h2>
<p>Its founder and maintainer is <a href="https://github.com/vighnesha-os">VIGHNESHA BOJJA</a>. AI tools, mostly
Anthropic's Claude models, wrote almost all of the code and the documents, under a <a href="{doc}CLAUDE.md">written directive</a>.</p>
<p>No person has reviewed the code line by line yet. The directive forbids copying code from other operating systems. The
<a href="{doc}docs/AUTHORSHIP.md">statement of authorship</a> says who wrote what, what was compared, and what that cannot
prove.</p></div></div></div></section>

<section id="take-part" class="alt"><div class="wrap"><p class="eyebrow">In the open</p><h2>Take part</h2>
<div class="grid four">
<a class="card" href="{GITHUB}/discussions"><h3>Ask a question or share an idea</h3><p>In the discussions.</p></a>
<a class="card" href="{doc}CONTRIBUTING.md"><h3>Contribute</h3><p>What a change needs before it can be taken.</p></a>
<a class="card" href="{doc}SECURITY.md"><h3>Report a security problem privately</h3><p>Never in a public issue.</p></a>
<a class="card" href="{SPONSORS}"><h3>Sponsor the work</h3><p>On GitHub.</p></a>
</div>
<p class="muted note">The project was first called Origin OS, then ORIGINS, and its public pages used Arnava OS. Records written
before the rename keep those names, and the rest of the repository carries the new ones.</p></div></section>

<section id="files"><div class="wrap"><p class="eyebrow">Files</p><h2>Browse the files</h2>
<p>{count:,} public files of the project, as plain pages that need no JavaScript: source, design decisions, specifications and
engineering notes. New files are reviewed before they are added. Keys, raw logs, binary files and test vectors are left out.</p>
{files}</div></section>'''


def build(root, output):
    """Render only committed allowlisted blobs. The caller checks public visibility."""
    inventory = entries(root)
    manifest = json.loads(git(root, "show", "HEAD:" + MANIFEST))
    if manifest.get("repository") != REPOSITORY or manifest.get("base_url") != BASE_URL:
        raise ValueError("Unexpected publishing destination")
    paths = manifest["files"]
    if not isinstance(paths, list) or not paths or not all(isinstance(p, str) for p in paths) or len(paths) != len(set(paths)):
        raise ValueError("Invalid publication allowlist")
    images = manifest.get("images")
    if not isinstance(images, dict) or images.keys() != IMAGES.keys() or not all(isinstance(p, str) for p in images.values()):
        raise ValueError("Invalid list of images")
    images = {name: read_image(root, name, path, inventory) for name, path in images.items()}
    texts = {}
    removed = 0
    # Validate all content before creating any artifact; never print matching values.
    for path in sorted(paths):
        if path not in inventory:
            removed += 1
            continue
        try:
            texts[path] = read_safe(root, path, inventory[path])
        except TooLarge:
            # A file that has grown must not stop the whole site. Its page says where to read it.
            texts[path] = None
        except (ValueError, UnicodeError) as error:
            raise ValueError(f"Publication refused for {path}: {error}") from None
    if not texts:
        raise ValueError("No eligible files")
    source_paths = set(texts)
    for path in texts:
        source_paths.update(str(p) for p in PurePosixPath(path).parents if str(p) != ".")
    if len({web_path(p) for p in source_paths}) != len(source_paths):
        raise ValueError("Publication refused: mapped URL paths collide")
    if output.exists():
        raise ValueError("Output must be a new directory; old artifacts must not be reused")
    output.mkdir(parents=True)
    revision = git(root, "rev-parse", "HEAD").decode().strip()
    verification = manifest.get("google_site_verification", "")
    if not re.fullmatch(r"[A-Za-z0-9_-]*", verification):
        raise ValueError("Invalid verification tag")
    esc = html.escape
    urls = [BASE_URL]
    directories = set()
    for path, text in texts.items():
        p = PurePosixPath(path)
        directories.update(str(parent) for parent in p.parents if str(parent) != ".")
        url = file_url(path)
        source = f"{GITHUB}/blob/{revision}/{quote(path, safe='/')}"
        measured = "" if text is None else (
            f"<span>{lines(text)}</span><span>{size(len(text.encode('utf-8')))}</span>")
        body = crumbs(path) + f'<h1>{esc(p.name)}</h1>'
        body += (f'<p class="meta"><span>Public repository file</span>{measured}'
                 f'<a href="{esc(source)}">View this revision on GitHub</a></p>')
        if text is None:
            plain = f"https://raw.githubusercontent.com/{REPOSITORY}/{revision}/{quote(path, safe='/')}"
            body += f'<p>This file is too large to show here. <a href="{esc(plain)}">Read it as plain text on GitHub</a>.</p>'
        else:
            body += '<pre>' + esc(text) + '</pre>'
        target = output / "files" / (web_path(path) + ".html")
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(page(path, f"Read {path}, a public source or documentation file of Intuence Operating System.", url, body, revision), encoding="utf-8")
        urls.append(url)

    def listing(folder):
        direct_dirs = sorted(d for d in directories if str(PurePosixPath(d).parent) == (folder or "."))
        direct_files = sorted(p for p in texts if str(PurePosixPath(p).parent) == (folder or "."))
        links = [f'<li class="dir"><a href="{esc(tree_url(d))}">{esc(PurePosixPath(d).name)}/</a></li>' for d in direct_dirs]
        links += [f'<li class="file"><a href="{esc(file_url(p))}">{esc(PurePosixPath(p).name)}</a></li>' for p in direct_files]
        return '<ul class="list">' + "\n".join(links) + "</ul>"

    for folder in sorted(directories):
        target = output / "tree" / web_path(folder) / "index.html"
        target.parent.mkdir(parents=True, exist_ok=True)
        body = crumbs(folder, folder=True) + f'<h1>{esc(PurePosixPath(folder).name)}/</h1>' + listing(folder)
        target.write_text(page(folder + "/", f"Browse the public files in {folder} of Intuence Operating System.", tree_url(folder), body, revision), encoding="utf-8")
        urls.append(tree_url(folder))
    home = home_page(progress(texts.get("PROGRESS.md")), len(texts), listing(""))
    home = page("Intuence Operating System: original, open and written in Rust", "Intuence Operating System is an original operating system for desktops and servers, with its own boot loader, kernel and drivers, written in Rust. It is in early development.", BASE_URL, home, revision, verification, home=True)
    (output / "index.html").write_text(home, encoding="utf-8")
    weight = len(home.encode("utf-8")) + len(STYLE.encode("utf-8")) + sum(len(raw) for raw in images.values())
    print(f"Home page: {weight:,} bytes with its stylesheet and images, of a budget of {HOME_BUDGET:,}.")
    if weight > HOME_BUDGET:
        print(f"::warning title=public index::the home page weighs {weight:,} bytes, over its budget of {HOME_BUDGET:,}")
    for name, raw in images.items():
        (output / name).write_bytes(raw)
    (output / STYLE_NAME).write_text(STYLE, encoding="utf-8")
    (output / "404.html").write_text(page("File not found", "This public file page does not exist.", BASE_URL + "404.html", '<h1>File not found</h1><p><a href="' + BASE_URL + '">Browse the current file index</a>.</p>', revision, noindex=True, kind="lost"), encoding="utf-8")
    if len(urls) > 50000:
        raise ValueError("Sitemap URL limit exceeded; split the sitemap before publishing")
    ET.register_namespace("", "http://www.sitemaps.org/schemas/sitemap/0.9")
    sitemap = ET.Element("{http://www.sitemaps.org/schemas/sitemap/0.9}urlset")
    for url in urls:
        node = ET.SubElement(sitemap, "{http://www.sitemaps.org/schemas/sitemap/0.9}url")
        ET.SubElement(node, "{http://www.sitemaps.org/schemas/sitemap/0.9}loc").text = url
    ET.ElementTree(sitemap).write(output / "sitemap.xml", encoding="utf-8", xml_declaration=True)
    (output / ".nojekyll").touch()
    print(f"Built {len(texts)} file pages, {len(directories)} folder pages and {len(urls)} sitemap URLs; {removed} removed allowlist entries skipped.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--candidates", action="store_true", help="List eligible tracked paths for manual publication-list review; does not publish")
    parser.add_argument("--check-public", action="store_true", help="Only verify the repository is still public")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    if args.candidates:
        candidates = []
        omitted = Counter()
        for path, entry in sorted(entries(root).items()):
            try:
                read_safe(root, path, entry)
                candidates.append(path)
            except (ValueError, UnicodeError) as error:
                omitted[str(error)] += 1
        print(json.dumps(candidates, indent=2))
        print("Omission counts: " + json.dumps(omitted), file=__import__("sys").stderr)
        return
    check_public()
    if not args.check_public:
        if args.output is None:
            parser.error("--output is required")
        build(root, args.output.resolve())


if __name__ == "__main__":
    main()
