#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.14"
# dependencies = ["markdown-it-py>=4", "pygments>=2.19", "typer>=0.15"]
# ///
"""Build the docs site of docs/site/ from docs/site-src/, the README and the method documents.

Usage: scripts/docs/site.py build      write the pages of docs/site/, its 404 page, llms.txt and sitemap.xml
       scripts/docs/site.py check      exit 1 when a page or a diagram is not what `build` and `diagrams` would write
       scripts/docs/site.py diagrams   render the Atlas diagrams (needs evocaslab-atlas; ATLAS_BIN names it)

Every page is committed. The menu, the icons and the page frame are written here once; a page's own text comes from a
file in docs/site-src/, from sections of README.md or from a method document, so the site cannot drift from them.
"""

import hashlib
import html as escaping
import json
import os
import re
import shutil
import subprocess
from collections.abc import MutableMapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Annotated, Final, TypedDict, cast
from urllib.parse import urlsplit

import typer
from markdown_it import MarkdownIt
from markdown_it.renderer import RendererHTML
from markdown_it.token import Token
from markdown_it.utils import OptionsDict
from pygments import highlight
from pygments.formatters import HtmlFormatter
from pygments.lexers import find_lexer_class_by_name

ROOT: Final = Path(__file__).resolve().parents[2]
SITE: Final = ROOT / "docs/site"
SOURCES: Final = ROOT / "docs/site-src"
LOCK: Final = SOURCES / "diagrams.lock.json"
REPOSITORY: Final = "https://github.com/evocaslab/tierline"
PUBLISHED: Final = "https://docs.evocaslab.com/tierline/"
TAGLINE: Final = "Every gate tier wired, timed and checked."
NOT_FOUND: Final = "docs/site-src/404.html"
DOCS_ROOT: Final = "https://docs.evocaslab.com/"
# The repository has no SECURITY.md of its own; the organisation's policy covers it.
SECURITY: Final = "https://github.com/evocaslab/.github/blob/main/SECURITY.md"
# The recorded run shown on the first screen: a kind of repository and one broken thing, from data.js.
EXAMPLE: Final = ("tool", "tier")
CSP: Final = (
    "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; base-uri 'none'; form-action 'none'"
)

# 24 by 24 line drawings, drawn for this site. Every one is decoration: the words beside it say the same.
ICONS: Final = {
    "book": "M12 6c-2-1.5-5-2-8-1.5v14c3-.5 6 0 8 1.5 2-1.5 5-2 8-1.5v-14c-3-.5-6 0-8 1.5zM12 6v14",
    "bot": "M6 9h12v10H6zM12 9V5M10 13h.01M14 13h.01",
    "box": "M12 3l8 4v10l-8 4-8-4V7zM4 7l8 4 8-4M12 11v10",
    "break": "M13 3L5 13h6l-1 8 8-10h-6z",
    "check": "M5 13l4 4 10-10",
    "clock": "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M12 7v5l3 2",
    "code": "M9 7l-5 5 5 5M15 7l5 5-5 5",
    "cross": "M6 6l12 12M18 6L6 18",
    "dash": "M6 12h12",
    "desktop": "M3 5h18v11H3zM9 20h6M12 16v4",
    "download": "M12 4v11M7 10l5 5 5-5M5 20h14",
    "globe": "M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M3 12h18M12 3c4 4 4 14 0 18c-4-4-4-14 0-18",
    "hook": "M13 4v10a4 4 0 0 1-8 0v-2M13 4h4",
    "layers": "M12 4l9 5-9 5-9-5zM3 14l9 5 9-5",
    "library": "M5 4v16M10 4v16M14 5l5 14",
    "list": "M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01",
    "notes": "M7 3h7l4 4v14H7zM14 3v4h4M10 12h5M10 16h5",
    "page": "M5 4h14v16H5zM5 9h14",
    "phone": "M8 3h8v18H8zM11 18h2",
    "play": "M8 5l11 7-11 7z",
    "question": "M9 9a3 3 0 1 1 4 2.8c-.8.3-1 .9-1 1.7M12 18h.01",
    "search": "M11 4a7 7 0 1 0 0 14a7 7 0 1 0 0-14M16 16l4 4",
    "share": "M12 15V4M8 8l4-4 4 4M5 12v8h14v-8",
    "spark": "M12 4l2 6 6 2-6 2-2 6-2-6-6-2 6-2z",
    "tag": "M4 12V4h8l8 8-8 8zM8 8h.01",
    "terminal": "M4 5h16v14H4zM7 9l3 3-3 3M13 15h4",
    "trash": "M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13",
    "warn": "M12 4l9 16H3zM12 10v4M12 17h.01",
}


@dataclass(frozen=True)
class Diagram:
    name: str
    model: str
    view: str
    alt: str
    caption: str


@dataclass(frozen=True)
class Page:
    file: str
    menu: str
    icon: str
    title: str
    description: str
    source: str
    sections: tuple[str, ...] = ()
    script: str = ""
    lead: str = ""
    diagram: Diagram | None = None


FLOW: Final = Diagram(
    name="dev-flow",
    model="docs/architecture/dev-flow",
    view="dev-flow",
    alt=(
        "This repository's flow: a work item is branched, passes T0 at commit, T1 at push and the T2 landing gate, and "
        "reaches main. From main, T3 runs after the merge, T4 runs periodically and files new work, and a tag releases."
    ),
    caption="The flow of this repository, generated from its Atlas model in docs/architecture/dev-flow/.",
)

PAGES: Final = (
    Page(
        "index.html",
        "Try it",
        "play",
        "tierline: try the check",
        "Check a repository's development flow offline: gate tiers, time budgets and wiring.",
        "docs/site-src/index.html",
        script="app.js",
    ),
    Page(
        "start.html",
        "Get started",
        "download",
        "tierline: get started",
        "Install tierline, set up a repository and read its commands and rules.",
        "README.md",
        sections=("Install", "Start a repository", "Use", "Use with AI agents"),
        lead="# Get started",
    ),
    Page(
        "setup.html",
        "Setup and rules",
        "check",
        "tierline: setup and rules",
        "The hook forms, the rules of check and the CI workflow tierline writes.",
        "docs/reference/setup.md",
    ),
    Page(
        "gate.html",
        "Running the gate",
        "terminal",
        "tierline: running the gate",
        "Run only the hooks a change needs, fail-first, side by side and in shards.",
        "docs/reference/gate.md",
    ),
    Page(
        "records.html",
        "Records",
        "check",
        "tierline: tier records and verdicts",
        "Tier records as git notes, what counts as proof, and a verdict over several checks.",
        "docs/reference/records.md",
    ),
    Page(
        "limits.html",
        "Time limits",
        "clock",
        "tierline: time limits",
        "Time limits on a loaded machine, waits that do not count and callers with their own limits.",
        "docs/reference/time-limits.md",
    ),
    Page(
        "method.html",
        "The method",
        "book",
        "tierline: the development flow",
        "The method tierline checks: short branches, checks in tiers, one build promoted by tag.",
        "docs/methodology/dev-flow.md",
        diagram=FLOW,
    ),
    Page(
        "tiers.html",
        "Gate tiers",
        "layers",
        "tierline: gate tiers",
        "Which check runs in which tier, and the time budget of each.",
        "docs/methodology/gate-tiers.md",
    ),
)

# One heading is no list.
LIST_FROM: Final = 2

# The icon of a section, by its heading's anchor; any other section has the plain page.
SECTION_ICONS: Final = {
    "book": "M12 6c-2-1.5-5-2-8-1.5v14c3-.5 6 0 8 1.5 2-1.5 5-2 8-1.5v-14c-3-.5-6 0-8 1.5zM12 6v14",
    "install": "download",
    "start-a-repository": "spark",
    "use": "terminal",
    "a-verdict-over-the-flow-and-other-checks": "check",
    "use-with-ai-agents": "bot",
    "rules": "list",
    "time-budgets": "clock",
    "dev-flow-toml": "code",
    "dev-flowtoml": "code",
    "proving-the-flow": "check",
    "measuring-speed": "clock",
    "sources": "book",
    "what-goes-where": "list",
    "budgets": "clock",
}


def icon(name: str) -> str:
    return f'<svg class="icon" aria-hidden="true" focusable="false"><use href="#i-{name}"/></svg>'


def slug(heading: str) -> str:
    """The anchor GitHub gives a heading, so the documents' own links work here too."""
    return re.sub(r"[^\w\- ]", "", heading.strip().lower()).replace(" ", "-")


def readme_sections(text: str, names: Sequence[str]) -> str:
    """The named `##` sections of the README, in that order; a missing one stops the build."""
    parts = dict[str, str]()
    for block in re.split(r"(?m)^(?=## )", text):
        heading, _, _ = block.partition("\n")
        parts[heading.removeprefix("## ").strip()] = block
    missing = [name for name in names if name not in parts]
    if missing:
        message = f"README.md has no section: {', '.join(missing)}"
        raise typer.BadParameter(message)
    return "".join(parts[name] for name in names)


def link(target: str, source: str) -> str:
    """A link of a document, as the site needs it: another page of the site, or the file on GitHub."""
    if re.match(r"[a-z]+:", target) or target.startswith("#"):
        return target
    path, mark, anchor = target.partition("#")
    resolved = os.path.normpath(Path(source).parent / path)
    for page in PAGES:
        if page.source == resolved and not page.sections:
            return f"{page.file}{mark}{anchor}"
    kind = "tree" if (ROOT / resolved).is_dir() else "blob"
    return f"{REPOSITORY}/{kind}/main/{resolved}{mark}{anchor}"


def figure(diagram: Diagram) -> str:
    wide = f"diagrams/{diagram.name}.svg"
    return (
        '<figure class="diagram"><picture>'
        f'<source media="(max-width: 40rem)" srcset="diagrams/{diagram.name}-tall.svg">'
        f'<img src="{wide}" alt="{diagram.alt}"></picture>'
        f'<figcaption>{diagram.caption} <a href="{wide}">Open the diagram alone</a>.</figcaption></figure>\n'
    )


def decorate(tokens: list[Token], source: str) -> None:
    """Give headings an anchor and an icon, and point links where the site has them."""
    for position, token in enumerate(tokens):
        if token.type == "heading_open" and token.tag in {"h2", "h3"}:
            inline = tokens[position + 1]
            anchor = slug(inline.content.replace("`", ""))
            token.attrSet("id", anchor)
            if token.tag == "h2" and inline.children is not None:
                mark = Token("html_inline", "", 0)
                mark.content = icon(SECTION_ICONS.get(anchor, "page"))
                inline.children.insert(0, mark)
        for child in token.children or []:
            if child.type == "link_open":
                child.attrSet("href", link(str(child.attrGet("href")), source))


# A fence's word, the label of its block and the Pygments lexer; an unlisted one is plain text.
LANGUAGES: Final = {
    "bash": ("Shell", "bash"),
    "json": ("JSON", "json"),
    "toml": ("TOML", "toml"),
    "yaml": ("YAML", "yaml"),
}
# Stands for a block's id until the page is whole; Markdown input cannot hold this character.
CODE_ID: Final = "\0"


def code_block(code: str, language: str) -> str:
    """The shared code block of evocaslab/ui (code.css): language, `<ui-copy>`, coloured text; `numbered` ids it."""
    label, lexer = LANGUAGES.get(language, ("Text", "text"))
    formatter: HtmlFormatter[str] = HtmlFormatter(nowrap=True)
    coloured = highlight(code.rstrip("\n"), find_lexer_class_by_name(lexer)(), formatter).rstrip("\n")
    return (
        f'<div class="code"><div class="code-bar"><span>{label}</span>'
        f'<ui-copy data-target="#{CODE_ID}"><button type="button" aria-label="Copy the {label} code">'
        '<span data-when="idle">Copy</span><span data-when="copied" role="status">Copied</span>'
        '<span data-when="failed" role="status">Not copied: select the text</span></button></ui-copy></div>'
        f'<pre tabindex="0"><code id="{CODE_ID}">{coloured}</code></pre></div>\n'
    )


def fence(
    _renderer: RendererHTML,
    tokens: Sequence[Token],
    position: int,
    _options: OptionsDict,
    _env: MutableMapping[str, object],
) -> str:
    token = tokens[position]
    return code_block(token.content, token.info.strip().partition(" ")[0])


def numbered(html: str) -> str:
    """Give each block of a page its id: the copy element's target and the code it names."""
    first, *rest = html.split(CODE_ID)
    return first + "".join(f"code-{position // 2 + 1}{part}" for position, part in enumerate(rest))


def markdown(text: str, source: str) -> str:
    parser = MarkdownIt("commonmark", {"html": False}).enable("table")
    parser.add_render_rule("fence", fence)
    tokens = parser.parse(text)
    decorate(tokens, source)
    renderer = parser.renderer
    if not isinstance(renderer, RendererHTML):
        message = "the Markdown parser has no HTML renderer"
        raise typer.BadParameter(message)
    html = renderer.render(tokens, parser.options, {})
    # A wide table or code block scrolls by itself and takes the keyboard focus, so it can be scrolled without a mouse.
    html = html.replace("<table>", '<div class="scroll" tabindex="0" role="group" aria-label="Table"><table>')
    html = html.replace("</table>", "</table></div>")
    return html.replace("<pre>", '<pre tabindex="0">')


class Run(TypedDict):
    id: str
    exit: int
    lines: list[str]


class Kind(TypedDict):
    kind: str
    runs: list[Run]


class Recording(TypedDict):
    kinds: list[Kind]


def example() -> str:
    """One recorded run as a terminal block. `tests/docs_site.rs` compares data.js with the real program."""
    text = (SITE / "data.js").read_text(encoding="utf-8")
    # The file is written by the test, to this shape.
    recorded = text.partition("export default ")[2].rstrip().removesuffix(";")
    recording = cast("Recording", json.loads(recorded))
    kind, broken = EXAMPLE
    runs = next(one["runs"] for one in recording["kinds"] if one["kind"] == kind)
    run = next(one for one in runs if one["id"] == broken)
    lines = ["$ tierline check", *run["lines"], "$ echo $?", str(run["exit"])]
    return escaping.escape("\n".join(lines), quote=False)


def body(page: Page) -> str:
    text = (ROOT / page.source).read_text(encoding="utf-8")
    if page.source.endswith(".html"):
        text = re.sub(r"\{\{icon:([a-z]+)\}\}", lambda found: icon(found[1]), text)
        return text.replace("{{example}}", example())
    if page.sections:
        text = f"{page.lead}\n\n{readme_sections(text, page.sections)}"
    html = markdown(text, page.source)
    if page.diagram:
        html = html.replace("</h1>\n", f"</h1>\n{figure(page.diagram)}", 1)
    return html


def contents(html: str) -> str:
    """The table of contents of a page, from its `h2` and `h3`; none for a page with fewer than two."""
    found = re.finditer(r'(?s)<h([23]) id="([^"]+)"[^>]*>(.*?)</h\1>', html)
    headings = [(str(one[1]), str(one[2]), str(one[3])) for one in found]
    if len(headings) < LIST_FROM:
        return ""
    items = "\n".join(
        f'        <li class="level-{level}"><a href="#{anchor}">{re.sub(r"<[^>]+>", "", text).strip()}</a></li>'
        for level, anchor, text in headings
    )
    return (
        '    <nav class="toc" aria-labelledby="toc-title">\n      <p id="toc-title">On this page</p>\n'
        f"      <ul>\n{items}\n      </ul>\n    </nav>\n"
    )


def anchored(html: str) -> str:
    """Every `h2` and `h3` gets a visible link to itself. After `contents`, which reads the plain headings."""

    def add(found: re.Match[str]) -> str:
        level, anchor, rest, inner = (str(found[number]) for number in (1, 2, 3, 4))
        name = re.sub(r"<[^>]+>", "", inner).strip()
        link_to_self = f'<a class="anchor" href="#{anchor}" aria-label="Link to {name}">#</a>'
        return f'<h{level} id="{anchor}"{rest}>{inner} {link_to_self}</h{level}>'

    return re.sub(r'(?s)<h([23]) id="([^"]+)"([^>]*)>(.*?)</h\1>', add, html)


def sprite() -> str:
    symbols = "".join(
        f'<symbol id="i-{name}" viewBox="0 0 24 24"><path d="{path}"/></symbol>' for name, path in sorted(ICONS.items())
    )
    return f'<svg class="sprite" aria-hidden="true" focusable="false">{symbols}</svg>'


def menu(current: Page | None, base: str) -> str:
    items = list[str]()
    for page in PAGES:
        here = ' aria-current="page"' if page == current else ""
        items.append(f'        <li><a href="{base}{page.file}"{here}>{icon(page.icon)}{page.menu}</a></li>')
    items.append(f'        <li><a href="{REPOSITORY}">{icon("code")}Source</a></li>')
    if current:
        items.append(
            '        <li id="search-item" hidden><button type="button" id="search-open" aria-expanded="false"'
            f' aria-controls="search">{icon("search")}Search</button></li>'
        )
    return "\n".join(items)


# The box `search.js` opens under the header.
SEARCH: Final = """
    <div id="search" class="search" role="search" hidden>
      <label for="search-input">Search these docs</label>
      <input type="search" id="search-input" autocomplete="off">
      <p id="search-status" role="status"></p>
      <ul id="search-results"></ul>
    </div>"""


@dataclass(frozen=True)
class Frame:
    """What differs between two pages around their menu, header and footer."""

    source: str
    head: str
    content: str
    current: Page | None = None
    # What goes before every address of the site's own files; empty for a page at the site's root.
    base: str = ""


def frame(parts: Frame) -> str:
    base = parts.base
    share = ""
    searching = SEARCH if parts.current else ""
    if parts.current:
        share = (
            f'\n        <button type="button" id="share" hidden>{icon("share")}Share</button>'
            '\n        <span id="share-status" role="status"></span>'
        )
    return f"""<!doctype html>
<!-- Written by scripts/docs/site.py from {parts.source}; change that file and run `just docs-site`. -->
<html lang="en">
  <head>
    <meta charset="utf-8">
    <meta http-equiv="Content-Security-Policy"
      content="{CSP}">
    <meta name="viewport" content="width=device-width, initial-scale=1">
{parts.head}
    <link rel="icon" href="{base}favicon.svg" type="image/svg+xml">
    <link rel="stylesheet" href="{base}layout.css">
    <link rel="stylesheet" href="{base}ui.css">
    <link rel="stylesheet" href="{base}code.css">
    <link rel="stylesheet" href="{base}style.css">
    <script defer src="{base}ui.js"></script>
  </head>
  <body>
    <a class="skip" href="#main">Skip to the content</a>
    {sprite()}
    <header>
      <div class="top">
        <p class="crumb"><a href="{DOCS_ROOT}">EvoCASLab docs</a>
          <span aria-hidden="true">&rsaquo;</span> tierline</p>{share}
      </div>
      <img src="{base}logo.svg" alt="" width="56" height="56">
      <p class="brand"><a href="{base}index.html">tierline</a> <span>{TAGLINE}</span></p>
      <nav aria-label="Site">
        <ul>
{menu(parts.current, base)}
        </ul>
      </nav>
    </header>{searching}
    <div class="page">
{contents(parts.content)}    <main id="main" tabindex="-1">
{anchored(parts.content)}
    </main>
    </div>
    <footer>
      <ul>
        <li><a href="{REPOSITORY}/blob/main/LICENSE">Licence: MIT or Apache-2.0</a></li>
        <li><a href="{SECURITY}">Security policy</a></li>
        <li><a href="{REPOSITORY}/blob/main/CHANGELOG.md">Changelog</a></li>
        <li><a href="{REPOSITORY}/releases">Releases</a></li>
        <li><a href="{DOCS_ROOT}">Back to all projects</a></li>
      </ul>
    </footer>
  </body>
</html>
"""


def address(page: Page) -> str:
    """The canonical address of a page."""
    return PUBLISHED if page.file == "index.html" else f"{PUBLISHED}{page.file}"


def preview(title: str, description: str) -> str:
    """What a shared link shows (Open Graph)."""
    return (
        '    <meta property="og:type" content="website">\n'
        '    <meta property="og:site_name" content="tierline">\n'
        f'    <meta property="og:title" content="{title}">\n'
        f'    <meta property="og:description" content="{description}">\n'
    )


def render(page: Page) -> str:
    scripts = [name for name in (page.script, "share.js", "search.js") if name]
    tags = "".join(f'\n    <script type="module" src="{name}"></script>' for name in scripts)
    head = (
        f'    <meta name="description" content="{page.description}">\n'
        f'    <link rel="canonical" href="{address(page)}">\n'
        f"{preview(page.title, page.description)}"
        f'    <meta property="og:url" content="{address(page)}">\n'
        f"    <title>{page.title}</title>{tags}"
    )
    return frame(Frame(page.source, head, numbered(body(page)).rstrip(), current=page))


def not_found() -> str:
    """The 404 page. It is served at any missing address, however deep, so its own addresses start at the root."""
    title, description = "tierline: page not found", "There is no page at this address of the tierline docs."
    head = (
        f'    <meta name="description" content="{description}">\n'
        '    <meta name="robots" content="noindex">\n'
        f"{preview(title, description)}"
        f"    <title>{title}</title>"
    )
    content = (ROOT / NOT_FOUND).read_text(encoding="utf-8").rstrip()
    return frame(Frame(NOT_FOUND, head, content, base=urlsplit(PUBLISHED).path))


def llms() -> str:
    """The site for a language model, as https://llmstxt.org/ lays it out."""
    pages = "\n".join(f"- [{page.menu}]({address(page)}): {page.description}" for page in PAGES)
    return (
        f"# tierline\n\n> {TAGLINE} {PAGES[0].description}\n\n## Docs\n\n{pages}\n\n"
        f"## Source\n\n- [Repository]({REPOSITORY}): code, README and changelog\n"
    )


def sitemap() -> str:
    urls = "\n".join(f"  <url><loc>{address(page)}</loc></url>" for page in PAGES)
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n{urls}\n</urlset>\n'
    )


def plain(html: str) -> str:
    """The words of a piece of a page: no markup and no copy buttons."""
    words = re.sub(r'(?s)<div class="code-bar">.*?</ui-copy></div>', " ", html)
    words = escaping.unescape(re.sub(r"<[^>]+>", " ", words))
    return " ".join(words.split())


def search_index() -> str:
    """What `search.js` looks through: a title, an address and the text of every section of every page."""
    entries = list[tuple[str, str, str]]()
    for page in PAGES:
        anchor, title = "", page.menu
        for part in re.split(r'(?s)(<h[23] id="[^"]+"[^>]*>.*?</h[23]>)', body(page)):
            heading = re.match(r'(?s)<h[23] id="([^"]+)"', part)
            if heading:
                anchor, title = f"#{heading[1]}", f"{page.menu} \u203a {plain(part)}"
            elif text := plain(part):
                entries.append((title, f"{page.file}{anchor}", text))
    rows = ",\n".join(json.dumps(entry, ensure_ascii=False) for entry in entries)
    return f"// Written by scripts/docs/site.py for search.js. Do not edit.\nexport default [\n{rows},\n];\n"


def tidy(text: str) -> str:
    """What the whitespace hooks accept, so a generated file stays as written."""
    return "\n".join(line.rstrip() for line in text.rstrip().splitlines()) + "\n"


def outputs() -> dict[Path, str]:
    files = {SITE / page.file: tidy(render(page)) for page in PAGES}
    files[SITE / "404.html"] = tidy(not_found())
    files[SITE / "search-index.js"] = tidy(search_index())
    files[SITE / "llms.txt"] = tidy(llms())
    files[SITE / "sitemap.xml"] = tidy(sitemap())
    files[SITE / "favicon.svg"] = tidy((ROOT / "brand/favicon.svg").read_text(encoding="utf-8"))
    return files


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def diagrams_of_pages() -> list[Diagram]:
    return [page.diagram for page in PAGES if page.diagram]


def lock() -> dict[str, str]:
    """The model files and the rendered pictures, by content: a stale or hand-edited picture changes this."""
    paths = list[Path]()
    for diagram in diagrams_of_pages():
        paths += sorted((ROOT / diagram.model).rglob("*.yaml"))
        paths += [SITE / f"diagrams/{diagram.name}{suffix}.svg" for suffix in ("", "-tall")]
    return {str(path.relative_to(ROOT)): digest(path) if path.is_file() else "missing" for path in paths}


app: Final = typer.Typer(add_completion=False, no_args_is_help=True)


@app.command()
def build() -> None:
    """Write the pages of docs/site/."""
    for path, text in outputs().items():
        _ = path.write_text(text, encoding="utf-8")


@app.command()
def check() -> None:
    """Exit 1 when a page or a diagram is stale."""
    stale = [
        str(path.relative_to(ROOT))
        for path, text in outputs().items()
        if not path.is_file() or path.read_text(encoding="utf-8") != text
    ]
    known = {path.name for path in outputs()}
    stale += [f"docs/site/{path.name} (no page writes it)" for path in SITE.glob("*.html") if path.name not in known]
    for path in stale:
        typer.echo(f"stale: {path}: run `just docs-site`")
    pictures_stale = not LOCK.is_file() or json.loads(LOCK.read_text(encoding="utf-8")) != lock()
    if pictures_stale:
        typer.echo("stale: the diagrams differ from their model: run `just docs-site-diagrams`")
    if stale or pictures_stale:
        raise typer.Exit(1)


@app.command()
def diagrams(
    atlas: Annotated[str, typer.Option(envvar="ATLAS_BIN", help="The atlas binary.")] = "evocaslab-atlas",
) -> None:
    """Render every diagram, wide and tall (views NAME and NAME-tall), and record what it was rendered from."""
    binary = shutil.which(atlas)
    if binary is None:
        typer.echo(f"no {atlas}: cargo install --locked --git https://github.com/evocaslab/atlas evocaslab-atlas")
        raise typer.Exit(2)
    (SITE / "diagrams").mkdir(parents=True, exist_ok=True)
    for diagram in diagrams_of_pages():
        # A second view of the same model, top to bottom, for a phone.
        for suffix in ("", "-tall"):
            target = SITE / f"diagrams/{diagram.name}{suffix}.svg"
            command = [binary, "render", f"{diagram.view}{suffix}", str(ROOT / diagram.model), "--format", "svg"]
            _ = subprocess.run([*command, "-o", str(target)], check=True)  # noqa: S603 (a resolved path, no shell)
            _ = target.write_text(tidy(target.read_text(encoding="utf-8")), encoding="utf-8")
    _ = LOCK.write_text(json.dumps(lock(), indent=2, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    app()
