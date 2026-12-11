#!/usr/bin/env python3
"""Build the public site of Intuence Operating System: a home page and a static, reviewed index of the public files.

Python's standard library alone. Only regular blobs in HEAD and files.json are read. No source
content is executed, no working-tree file is copied, and publication requires a live public-repo
check.
"""

import argparse
from collections import Counter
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

REPOSITORY = "vighnesha-os/intuence"
BASE_URL = "https://vighnesha-os.github.io/intuence/"
MANIFEST = "developer-tools/public-index/files.json"
GITHUB = "https://github.com/" + REPOSITORY
SPONSORS = "https://github.com/sponsors/vighnesha-os"
MAX_BYTES = 2 * 1024 * 1024
# The two images of the site, by the name each is published under, and the bytes each must begin with.
# files.json says which committed file each one is.
IMAGES = {"intuence-wordmark.png": b"\x89PNG\r\n\x1a\n", "intuence-icon.png": b"\x89PNG\r\n\x1a\n"}
MAX_IMAGE_BYTES = 256 * 1024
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
STYLE = """:root{color-scheme:light dark;--brand:#2804fb;--cream:#fff8a6;--text:#16142b;--soft:#55536b;
--page:#fff;--panel:#f4f3fb;--line:#dcdaec;--link:#2804fb;--done:#2804fb;--built:#8f80fc;--part:#c9c2fd;--rest:#e4e2ee}
@media(prefers-color-scheme:dark){:root{--text:#edecf7;--soft:#b0aec6;--page:#100e20;--panel:#1a1830;--line:#34314f;
--link:#b5acff;--done:#fff8a6;--built:#6a58f0;--part:#453c8e;--rest:#2b2842}}
*{box-sizing:border-box}body{font:17px/1.6 system-ui,sans-serif;margin:0;color:var(--text);background:var(--page)}
header,main,footer,.wrap{max-width:1060px;margin:auto;padding:24px}header{padding-block:16px}
a{color:var(--link);text-underline-offset:3px}a:focus-visible{outline:3px solid #e49e00;outline-offset:3px}
h1{font-size:clamp(1.5rem,4vw,2.4rem);line-height:1.2;overflow-wrap:anywhere;text-wrap:balance}
h2{font-size:1.45rem;line-height:1.3;margin:0 0 12px}h3{font-size:1.05rem;margin:0 0 4px}p{max-width:68ch;text-wrap:pretty}
nav{display:flex;gap:8px 24px;flex-wrap:wrap}nav a:first-child{font-weight:700;margin-right:auto}
pre{background:var(--panel);border:1px solid var(--line);padding:20px;
font:14px/1.6 ui-monospace,monospace;white-space:pre-wrap;overflow-wrap:anywhere;tab-size:4}
ul{padding-left:24px}li{margin:6px 0;overflow-wrap:anywhere}.muted,footer{color:var(--soft);font-size:15px}
footer{border-top:1px solid var(--line);margin-top:32px}
.skip{position:absolute;top:-100px}.skip:focus{top:0;background:var(--page);padding:10px}
main.home{max-width:none;padding:0}.home section{border-top:1px solid var(--line)}.home section:first-child{border:0}
.home .wrap{padding-block:40px}.hero{background:var(--brand);color:var(--cream)}.hero .wrap{padding-block:24px 48px}
.hero{overflow-x:clip}.hero img{--w:min(920px,122%);display:block;width:var(--w);height:auto;margin-left:calc(var(--w)*-.0985)}
.hero h1{margin:16px 0 8px;max-width:24ch}
.hero p{font-size:1.1rem}.hero a{color:var(--cream)}.hero a:focus-visible{outline-color:var(--cream)}
.actions{display:flex;gap:12px;flex-wrap:wrap;margin-top:24px}
.actions a{border:2px solid var(--cream);border-radius:6px;padding:9px 18px;font-weight:600;text-decoration:none}
.actions a:first-child{background:var(--cream);color:var(--brand)}.actions a:hover{text-decoration:underline}
.two{display:grid;gap:32px 56px;grid-template-columns:repeat(auto-fit,minmax(min(100%,340px),1fr))}
#files ul{columns:3 220px}#files li{margin:0;padding-bottom:12px;break-inside:avoid}
.plain{list-style:none;padding:0;margin:0}.plain li{margin:0 0 16px}
.bar{display:flex;height:18px;border-radius:4px;overflow:hidden;margin:20px 0 12px;max-width:68ch}
.key{display:flex;flex-wrap:wrap;gap:4px 24px;list-style:none;padding:0;margin:0}.key li{margin:0}
.key i{display:inline-block;width:12px;height:12px;border-radius:3px;margin-right:8px}
@media(max-width:520px){nav a:first-child{flex-basis:100%}}
.done{background:var(--done)}.built{background:var(--built)}.part{background:var(--part)}.rest{background:var(--rest)}
"""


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


def page(title, description, url, body, revision, verification="", noindex=False, home=False):
    esc = html.escape
    tag = f'<meta name="google-site-verification" content="{esc(verification, quote=True)}">' if verification else ""
    robots = '<meta name="robots" content="noindex">' if noindex else ""
    card = f'''<meta property="og:type" content="website"><meta property="og:site_name" content="Intuence Operating System">
<meta property="og:title" content="{esc(title, quote=True)}"><meta property="og:description" content="{esc(description, quote=True)}">
<meta property="og:url" content="{esc(url, quote=True)}"><meta property="og:image" content="{BASE_URL}intuence-wordmark.png">
<meta property="og:image:alt" content="The Intuence wordmark">''' if home else ""
    named = title if home else title + " · Intuence Operating System"
    return f'''<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{esc(named)}</title><meta name="description" content="{esc(description, quote=True)}">
<link rel="canonical" href="{esc(url, quote=True)}"><link rel="sitemap" type="application/xml" href="{BASE_URL}sitemap.xml">
<link rel="icon" type="image/png" href="{BASE_URL}intuence-icon.png">
{card}{tag}{robots}<style>{STYLE}</style></head><body><a class="skip" href="#main">Skip to content</a>
<header><nav aria-label="Main navigation"><a href="{BASE_URL}">Intuence Operating System</a><a href="{BASE_URL}#files">Files</a>
<a href="{GITHUB}/blob/main/PROGRESS.md">Progress</a><a href="{GITHUB}">GitHub</a><a href="{SPONSORS}">Sponsor</a></nav></header>
<main id="main"{' class="home"' if home else ""}>{body}</main><footer>Intuence Operating System is in early development. Its source and
documents keep their own licences: MIT or Apache 2.0 for the project's own.<br>Built from the main branch at
<a href="{GITHUB}/commit/{revision}">{revision[:12]}</a> · <a href="{BASE_URL}sitemap.xml">Sitemap</a></footer></body></html>\n'''


def home_page(figures, count, files):
    """The home page's body. Each claim in it is one that the README, docs/STATUS.md, docs/AUTHORSHIP.md
    or ADR-0009 makes, and the figures are PROGRESS.md's own."""
    doc = GITHUB + "/blob/main/"
    counted = ""
    if figures:
        kinds = ["done", "built", "part", "rest"]
        bar = "".join(f'<span class="{kind}" style="width:{share}%"></span>' for kind, (_, _, share) in zip(kinds, figures))
        key = "".join(f'<li><i class="{kind}"></i>{state}: {number} ({share}%)</li>' for kind, (state, number, share) in zip(kinds, figures))
        counted = f'''<div class="bar" aria-hidden="true">{bar}</div><ul class="key">{key}</ul>'''
    return f'''<section class="hero"><div class="wrap">
<img src="{BASE_URL}intuence-wordmark.png" width="2000" height="500" alt="Intuence">
<h1>An original operating system for desktops and servers</h1>
<p>Intuence Operating System has its own boot loader, its own kernel and its own drivers. It is written in Rust, in the open.</p>
<div class="actions"><a href="{GITHUB}">See the source</a><a href="{doc}PROGRESS.md">Follow the progress</a>
<a href="{SPONSORS}">Sponsor the work</a></div></div></section>

<section><div class="wrap"><h2>Where it stands</h2>
<p>Intuence Operating System is in early development, and there is nothing to download yet. The next step is a
<a href="{doc}docs/ALPHA_PLAN.md">developer alpha</a>: one file that starts the system in a virtual machine on a Mac, on Linux or on
Windows.</p>
<p>What the finished system needs is written down as requirements, and the <a href="{doc}PROGRESS.md">progress page</a> counts
them. "Done" means that a requirement has passed all of its tests. "Built" means that it is written and tested, but has not
passed all of them yet.</p>{counted}</div></section>

<section><div class="wrap two"><div><h2>What it does today</h2>
<p>In a virtual machine:</p>
<ul class="plain">
<li><h3>It starts on its own</h3>Its boot loader checks the kernel's signature and starts it, and the kernel starts every processor.</li>
<li><h3>It keeps programs apart</h3>A program that tries to change another program's memory is ended, and the other one goes on.</li>
<li><h3>It lets programs talk</h3>Programs send each other messages through the kernel.</li>
<li><h3>It reaches a disk and a network</h3>Its own drivers write to a disk and read it back, get a network address and fetch a file.</li>
<li><h3>It draws</h3>A program has drawn its first full-screen picture.</li>
</ul></div>
<div><h2>What it does not do yet</h2>
<ul class="plain">
<li><h3>Run on a real computer</h3>The kernel has run only in virtual machines. No computer is supported yet.</li>
<li><h3>Give you a desktop</h3>It has no windows and no installer, and you cannot type into it.</li>
<li><h3>Keep your data</h3>It is not ready for real work. Do not trust it with anything you need.</li>
</ul></div></div></section>

<section><div class="wrap two"><div><h2>What it is being built for</h2>
<p>Two editions are planned, Desktop and Server, with one kernel, one set of programming interfaces and one native desktop.</p>
<p>64-bit Intel and AMD computers of a generation introduced in 2026 or later. The
<a href="{doc}docs/adr/ADR-0009-hardware-targets.md">hardware decision</a> says exactly which.</p></div>
<div><h2>How it is made</h2>
<p>Its founder and maintainer is <a href="https://github.com/vighnesha-os">VIGHNESHA BOJJA</a>. AI tools, mostly
Anthropic's Claude models, wrote almost all of the code and the documents, under a <a href="{doc}CLAUDE.md">written directive</a>.</p>
<p>No person has reviewed the code line by line yet. The directive forbids copying code from other operating systems. The
<a href="{doc}docs/AUTHORSHIP.md">statement of authorship</a> says who wrote what, what was compared, and what that cannot
prove.</p></div></div></section>

<section><div class="wrap"><h2>Take part</h2>
<ul>
<li><a href="{GITHUB}/discussions">Ask a question or share an idea</a> in the discussions.</li>
<li><a href="{doc}CONTRIBUTING.md">Contribute</a>: what a change needs before it can be taken.</li>
<li><a href="{doc}SECURITY.md">Report a security problem privately</a>, never in a public issue.</li>
<li><a href="{SPONSORS}">Sponsor the work</a> on GitHub.</li>
</ul>
<p class="muted">The project was first called Origin OS, then ORIGINS, and its public pages used Arnava OS. Records written
before the rename keep those names, and the rest of the repository carries the new ones.</p></div></section>

<section id="files"><div class="wrap"><h2>Browse the files</h2>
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
        parent = str(p.parent)
        back = BASE_URL if parent == "." else tree_url(parent)
        body = f'<p><a href="{esc(back)}">Browse containing folder</a></p><h1>{esc(path)}</h1>'
        body += f'<p class="muted">Public repository file · <a href="{esc(source)}">View this revision on GitHub</a></p>'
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
        links = [f'<li><a href="{esc(tree_url(d))}">{esc(PurePosixPath(d).name)}/</a></li>' for d in direct_dirs]
        links += [f'<li><a href="{esc(file_url(p))}">{esc(PurePosixPath(p).name)}</a></li>' for p in direct_files]
        return "<ul>" + "\n".join(links) + "</ul>"

    for folder in sorted(directories):
        target = output / "tree" / web_path(folder) / "index.html"
        target.parent.mkdir(parents=True, exist_ok=True)
        body = f'<h1>{esc(folder)}/</h1>' + listing(folder)
        target.write_text(page(folder + "/", f"Browse the public files in {folder} of Intuence Operating System.", tree_url(folder), body, revision), encoding="utf-8")
        urls.append(tree_url(folder))
    home = home_page(progress(texts.get("PROGRESS.md")), len(texts), listing(""))
    (output / "index.html").write_text(page("Intuence Operating System: original, open and written in Rust", "Intuence Operating System is an original operating system for desktops and servers, with its own boot loader, kernel and drivers, written in Rust. It is in early development.", BASE_URL, home, revision, verification, home=True), encoding="utf-8")
    for name, raw in images.items():
        (output / name).write_bytes(raw)
    (output / "404.html").write_text(page("File not found", "This public file page does not exist.", BASE_URL + "404.html", '<h1>File not found</h1><p><a href="' + BASE_URL + '">Browse the current file index</a>.</p>', revision, noindex=True), encoding="utf-8")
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
