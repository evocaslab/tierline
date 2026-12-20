// Search over the headings and text of every page. Without JavaScript the button stays hidden. The index is a file of
// this site, loaded when the search opens; the query is kept in ?q= so a result list can be linked.
const item = document.getElementById("search-item");
const opener = document.getElementById("search-open");
const panel = document.getElementById("search");
const input = document.getElementById("search-input");
const count = document.getElementById("search-status");
const list = document.getElementById("search-results");
const SHOWN = 10;
let index;

function matches(words) {
  const scored = [];
  for (const [title, url, text] of index) {
    const heading = title.toLowerCase();
    const all = `${heading} ${text.toLowerCase()}`;
    if (words.every((word) => all.includes(word))) {
      scored.push({ title, url, score: words.filter((word) => heading.includes(word)).length });
    }
  }
  return scored.sort((a, b) => b.score - a.score);
}

async function search() {
  const query = input.value.trim();
  const address = new URL(location.href);
  if (query) {
    address.searchParams.set("q", query);
  } else {
    address.searchParams.delete("q");
  }
  history.replaceState(null, "", address);
  index ??= (await import("./search-index.js")).default;
  if (query !== input.value.trim()) {
    return; // typed on while the index was loading
  }
  const found = query ? matches(query.toLowerCase().split(/\s+/)) : [];
  list.replaceChildren(
    ...found.slice(0, SHOWN).map(({ title, url }) => {
      const link = document.createElement("a");
      link.href = url;
      link.textContent = title;
      const row = document.createElement("li");
      row.append(link);
      return row;
    }),
  );
  const shown = found.length > SHOWN ? `, the first ${SHOWN} shown` : "";
  count.textContent = query ? `Results: ${found.length}${shown}` : "";
}

function show(open) {
  panel.hidden = !open;
  opener.setAttribute("aria-expanded", String(open));
}

opener.addEventListener("click", () => {
  show(panel.hidden);
  if (!panel.hidden) {
    input.focus();
  }
});
panel.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    show(false);
    opener.focus();
  }
});
input.addEventListener("input", search);
item.hidden = false;

const asked = new URL(location.href).searchParams.get("q");
if (asked) {
  input.value = asked;
  show(true);
  search();
}
