#!/usr/bin/env python3
"""Static site generator for Capsule documentation & landing site (zero external deps)."""

from __future__ import annotations

import html
import json
import re
import shutil
from datetime import date
from pathlib import Path

from pages_core import GITHUB_URL, get_core_pages
from pages_extra import get_extra_pages

# Production GitHub Pages URL & subpath. Change these two values for a custom domain.
SITE_URL = "https://abhi-khade.github.io/capsule"
BASE_PATH = "/capsule"
BUILD_DATE = date.today().isoformat()

ROOT = Path(__file__).resolve().parent
DIST = ROOT / "dist"
ASSETS = ROOT / "assets"

BRAND_SVG = (
    '<svg class="brand-logo" viewBox="0 0 24 24" fill="none" aria-hidden="true">'
    '<rect x="2" y="5" width="20" height="14" rx="7" stroke="currentColor" stroke-width="1.8"/>'
    '<line x1="12" y1="5" x2="12" y2="19" stroke="currentColor" stroke-width="1.5"/>'
    '<path d="M5 12h4.5M14.5 10h4M14.5 14h2.5" stroke="var(--accent)" stroke-width="1.8" stroke-linecap="round"/>'
    '</svg>'
)

SIDEBAR_ORDER = [
    ("Documentation", [
        "/docs/quickstart/",
        "/docs/install/",
        "/docs/commands/",
        "/docs/concepts/",
        "/docs/limitations/",
        "/security/",
    ]),
    ("Guides", [
        "/guides/works-locally-fails-in-ci/",
        "/guides/debug-intermittent-failures/",
        "/guides/compare-command-output/",
        "/guides/github-actions/",
    ]),
    ("Compare", [
        "/compare/rr/",
        "/compare/reprozip/",
        "/compare/script-command/",
    ]),
    ("Project", [
        "/examples/",
        "/blog/",
        "/roadmap/",
        "/faq/",
        "/changelog/",
        "/about/",
        "/contributing/",
        "/license/",
    ]),
]


def full_url(rel_path: str) -> str:
    if rel_path.startswith("http://") or rel_path.startswith("https://") or rel_path.startswith("#"):
        return rel_path
    if rel_path == "/":
        return f"{BASE_PATH}/" if BASE_PATH else "/"
    return f"{BASE_PATH}{rel_path}"


def rewrite_links(markup: str) -> str:
    def _replace_href(match: re.Match[str]) -> str:
        href = match.group(1)
        if href.startswith("https://") or href.startswith("http://"):
            return f'href="{href}" rel="noopener noreferrer"'
        if href.startswith("/") and not href.startswith("//"):
            if BASE_PATH and not href.startswith(f"{BASE_PATH}/") and href != BASE_PATH:
                return f'href="{BASE_PATH}{href}"'
        return match.group(0)

    return re.sub(r'href="([^"]+)"', _replace_href, markup)


def extract_toc(body_html: str) -> list[tuple[str, str]]:
    matches = re.findall(r'<h2\s+id="([^"]+)"[^>]*>(.*?)</h2>', body_html, flags=re.S)
    out = []
    for hid, inner in matches:
        text = re.sub(r"<[^>]+>", "", inner)
        text = html.unescape(text).strip()
        out.append((hid, text))
    return out


def build_sidebar(pages_by_url: dict, active_url: str) -> str:
    parts = []
    for group_name, urls in SIDEBAR_ORDER:
        parts.append(f'<div class="sidebar-group"><p class="sidebar-heading">{html.escape(group_name)}</p><ul class="sidebar-list">')
        for url in urls:
            page = pages_by_url[url]
            current = ' aria-current="page"' if url == active_url else ""
            parts.append(
                f'<li><a class="sidebar-link"{current} href="{url}">{html.escape(page["nav_title"])}</a></li>'
            )
        parts.append("</ul></div>")
    return "\n".join(parts)


def build_toc_html(toc: list[tuple[str, str]]) -> str:
    if not toc:
        return '<aside class="toc" aria-label="On this page"></aside>'
    items = "\n".join(f'<li><a href="#{html.escape(hid)}">{html.escape(label)}</a></li>' for hid, label in toc)
    return f'<aside class="toc" aria-label="On this page"><p class="toc-title">On this page</p><ul>{items}</ul></aside>'


def build_json_ld(page: dict, canonical: str) -> str:
    st = page.get("schema_type", "TechArticle")
    graph: list[dict] = []

    if st == "SoftwareApplication":
        graph.append({
            "@context": "https://schema.org",
            "@type": "SoftwareApplication",
            "name": "Capsule",
            "operatingSystem": "Linux",
            "applicationCategory": "DeveloperApplication",
            "license": "https://www.apache.org/licenses/LICENSE-2.0",
            "url": canonical,
            "codeRepository": GITHUB_URL,
            "softwareVersion": "0.1.0",
            "description": page["description"],
        })
    elif st == "FAQPage":
        qa = re.findall(r'<h2[^>]*>(.*?)</h2>\s*<p>(.*?)</p>', page["body"], flags=re.S)
        entities = []
        for q, a in qa:
            entities.append({
                "@type": "Question",
                "name": html.unescape(re.sub(r"<[^>]+>", "", q)).strip(),
                "acceptedAnswer": {
                    "@type": "Answer",
                    "text": html.unescape(re.sub(r"<[^>]+>", "", a)).strip(),
                },
            })
        graph.append({"@context": "https://schema.org", "@type": "FAQPage", "mainEntity": entities})
    else:
        graph.append({
            "@context": "https://schema.org",
            "@type": "TechArticle",
            "headline": page["title"],
            "description": page["description"],
            "url": canonical,
            "dateModified": BUILD_DATE,
            "author": {"@type": "Person", "name": "Abhi-Khade", "url": "https://github.com/Abhi-Khade"},
        })

    if page.get("group"):
        graph.append({
            "@context": "https://schema.org",
            "@type": "BreadcrumbList",
            "itemListElement": [
                {"@type": "ListItem", "position": 1, "name": "Capsule", "item": f"{SITE_URL}/"},
                {"@type": "ListItem", "position": 2, "name": page["nav_title"], "item": canonical},
            ],
        })

    payload = graph[0] if len(graph) == 1 else {"@context": "https://schema.org", "@graph": graph}
    return json.dumps(payload, ensure_ascii=False)


def render_page(page: dict, pages_by_url: dict) -> str:
    url = page["url"]
    canonical = f"{SITE_URL}{url}"
    title = html.escape(page["title"])
    desc = html.escape(page["description"])
    sidebar = build_sidebar(pages_by_url, url)
    toc_html = build_toc_html(extract_toc(page["body"]))
    json_ld = build_json_ld(page, canonical)
    breadcrumb = (
        f'<div class="breadcrumb"><a href="/">Capsule</a> / {html.escape(page["group"])} / {html.escape(page["nav_title"])}</div>'
        if page.get("group")
        else ""
    )

    csp = (
        "default-src 'self'; "
        "script-src 'self'; "
        "style-src 'self'; "
        "img-src 'self' data:; "
        "connect-src 'self'; "
        "object-src 'none'; "
        "base-uri 'self'; "
        "form-action 'self'"
    )

    doc = f"""<!DOCTYPE html>
<html lang="en" data-base="{BASE_PATH}">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta http-equiv="Content-Security-Policy" content="{csp}">
  <meta name="referrer" content="strict-origin-when-cross-origin">
  <title>{title}</title>
  <meta name="description" content="{desc}">
  <link rel="canonical" href="{canonical}">
  <link rel="icon" type="image/svg+xml" href="{BASE_PATH}/assets/favicon.svg">
  <meta property="og:site_name" content="Capsule">
  <meta property="og:title" content="{title}">
  <meta property="og:description" content="{desc}">
  <meta property="og:type" content="website">
  <meta property="og:url" content="{canonical}">
  <meta name="twitter:card" content="summary">
  <meta name="twitter:title" content="{title}">
  <meta name="twitter:description" content="{desc}">
  <script src="{BASE_PATH}/assets/theme.js"></script>
  <link rel="stylesheet" href="{BASE_PATH}/assets/styles.css">
  <script type="application/ld+json">{json_ld}</script>
</head>
<body>
  <a class="skip-link" href="#main-content">Skip to content</a>
  <header class="topbar">
    <div class="topbar-inner">
      <div class="topbar-left">
        <button type="button" id="menu-toggle" class="icon-btn menu-btn" aria-label="Toggle navigation" aria-controls="sidebar" aria-expanded="false">&#9776;</button>
        <a class="brand" href="/">{BRAND_SVG}<span>Capsule</span></a>
        <a class="version-pill" href="/changelog/" title="View changelog">v0.1.0</a>
        <span class="topbar-sep" aria-hidden="true"></span>
        <a class="nav-link" href="/docs/quickstart/">Docs</a>
      </div>
      <div class="topbar-right">
        <div class="search-wrap">
          <input id="site-search" class="search-input" type="search" placeholder="Search docs..." aria-label="Search documentation" autocomplete="off">
          <div id="search-results" class="search-results" role="listbox" hidden></div>
        </div>
        <button type="button" id="theme-toggle" class="icon-btn theme-btn" aria-label="Toggle theme">Theme</button>
        <a class="nav-link" href="{GITHUB_URL}">GitHub</a>
      </div>
    </div>
  </header>

  <div id="drawer-backdrop" class="drawer-backdrop" hidden></div>

  <div class="shell">
    <nav id="sidebar" class="sidebar" aria-label="Documentation">
      {sidebar}
    </nav>
    <main id="main-content" class="content">
      {breadcrumb}
      {page["body"]}
      <footer class="site-footer">
        <span>Capsule 0.1.0 &middot; <a href="/license/">Apache-2.0</a></span>
        <span>
          <a href="/docs/limitations/">Limitations</a> &middot;
          <a href="/security/">Security</a> &middot;
          <a href="/license/">Legal</a> &middot;
          <a href="/llms.txt">llms.txt</a> &middot;
          <a href="{GITHUB_URL}">GitHub</a>
        </span>
      </footer>
    </main>
    {toc_html}
  </div>

  <script src="{BASE_PATH}/assets/site.js" defer></script>
</body>
</html>
"""
    return rewrite_links(doc)


def build_llms_txt(pages: list[dict]) -> str:
    lines = [
        "# Capsule",
        "",
        "> Linux-native execution forensics CLI in Rust. Supervises non-interactive commands, saves raw output and integrity-checkable artifacts, and compares runs with honest capture limits.",
        "",
        f"Website: {SITE_URL}/",
        f"Repository: {GITHUB_URL}",
        "License: Apache-2.0",
        "Version: 0.1.0 (schema 1.0.0)",
        "Platform: Linux x86_64 (no root, daemon, ptrace, or eBPF required for default capture)",
        "",
        "## Pages",
        "",
    ]
    for p in pages:
        lines.append(f"- [{p['nav_title']}]({SITE_URL}{p['url']}): {p['description']}")
    lines.extend([
        "",
        "## Key limitations",
        "",
        "- Non-interactive Linux commands only (no PTY recording).",
        "- /proc process observation is sampled_best_effort; short-lived children may exit between samples.",
        "- wait4(rusage) measures the waited root child, not guaranteed whole-tree totals.",
        "- If a detached descendant keeps an inherited stdout/stderr pipe open after the root process exits, pipe draining waits until that fd closes.",
        "- Environment values are excluded unless allowlisted; redaction is best-effort.",
        "- SHA-256 verifies internal consistency against the manifest, not cryptographic proof of origin.",
        "- Observed differences never prove root cause.",
        "- Prebuilt release binaries are not published yet; install from source via Cargo.",
    ])
    return "\n".join(lines) + "\n"


def build_llms_full_txt(pages: list[dict]) -> str:
    chunks = [build_llms_txt(pages), "\n---\n"]
    for p in pages:
        text = re.sub(r"<svg[^>]*>.*?</svg>", "", p["body"], flags=re.S)
        text = re.sub(r"<[^>]+>", " ", text)
        text = html.unescape(re.sub(r"[ \t]+", " ", text))
        text = re.sub(r"\n\s*\n+", "\n\n", text).strip()
        chunks.append(f"\n## {p['title']}\nURL: {SITE_URL}{p['url']}\n\n{text}\n")
    return "\n".join(chunks)


def main() -> None:
    if DIST.exists():
        shutil.rmtree(DIST)
    DIST.mkdir(parents=True)
    shutil.copytree(ASSETS, DIST / "assets")
    (DIST / ".nojekyll").write_text("", encoding="utf-8")

    pages = get_core_pages() + get_extra_pages()
    pages_by_url = {p["url"]: p for p in pages}

    search_index = []
    for p in pages:
        out_html = render_page(p, pages_by_url)
        rel = p["url"].lstrip("/")
        dest = DIST / rel / "index.html" if rel else DIST / "index.html"
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(out_html, encoding="utf-8")
        search_index.append({
            "title": p["nav_title"],
            "description": p["description"],
            "keywords": p["keywords"],
            "url": full_url(p["url"]),
        })

    not_found = {
        "url": "/404.html",
        "title": "Page not found — Capsule",
        "nav_title": "404",
        "description": "The requested Capsule documentation page could not be found.",
        "keywords": "",
        "group": None,
        "schema_type": "TechArticle",
        "body": """
<p class="eyebrow">404</p>
<h1>Page not found</h1>
<p>That page does not exist. Try one of the main sections below.</p>
<ul>
  <li><a href="/">Home</a></li>
  <li><a href="/docs/quickstart/">Quickstart</a></li>
  <li><a href="/docs/install/">Installation</a></li>
  <li><a href="/docs/commands/">Command reference</a></li>
  <li><a href="/docs/limitations/">Limitations</a></li>
</ul>
""",
    }
    (DIST / "404.html").write_text(render_page(not_found, pages_by_url), encoding="utf-8")
    (DIST / "search-index.json").write_text(json.dumps(search_index, indent=2), encoding="utf-8")

    urls_xml = "\n".join(
        f"  <url><loc>{SITE_URL}{p['url']}</loc><lastmod>{BUILD_DATE}</lastmod></url>" for p in pages
    )
    (DIST / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
        f"{urls_xml}\n</urlset>\n",
        encoding="utf-8",
    )
    (DIST / "robots.txt").write_text(
        f"User-agent: *\nAllow: /\n\nSitemap: {SITE_URL}/sitemap.xml\n",
        encoding="utf-8",
    )
    (DIST / "llms.txt").write_text(build_llms_txt(pages), encoding="utf-8")
    (DIST / "llms-full.txt").write_text(build_llms_full_txt(pages), encoding="utf-8")
    print(f"Built {len(pages)} pages + 404 + sitemap.xml + robots.txt + llms.txt + llms-full.txt + search-index.json -> {DIST}")


if __name__ == "__main__":
    main()
