// Shows the recorded runs of data.js. It decides nothing itself: every line and state comes from `tierline check`.
import data from "./data.js";

const RULES = [
  ["agents", "AGENTS.md and dev-flow.toml name the repo kind and link the flow"],
  ["tiers", "each tier names a recipe, hook or workflow that exists; heavy e2e is not in the landing tier"],
  ["release", "a shipping repo has its release recipe and tag; a deployed one a smoke recipe too"],
  ["changelog", "a changelog rule, and with --base an entry for a user-visible change"],
  ["diagram", "the dev-flow model exists, is current and passes atlas check"],
  ["ci", "the workflows exist and the required checks are jobs of the landing tier"],
  ["no-vendored", "no copied check script"],
  ["wiring", "the hook and the CI job that run the check exist, can fail and pin the version of dev-flow.toml"],
];

const DEPLOYED =
  "A deployed kind needs a release recipe, a smoke recipe and a deploy-* tag. tierline init does not write this kind:" +
  "these runs are the tool setup with the kind changed, so they show what is still missing.";
const KIND_NOTES = {
  tool: "A tool needs a release recipe that tags vX.Y.Z.",
  library: "A library needs a release recipe that tags vX.Y.Z.",
  "desktop-app": "A desktop app needs a release recipe that tags vX.Y.Z.",
  notes: "Notes ship nothing, so the release rule does not apply.",
  "web-app": DEPLOYED,
  bot: DEPLOYED,
  "client-app": DEPLOYED,
  "static-site": DEPLOYED,
};

const WORDS = { fail: "fails", unknown: "unknown", ok: "passes", "n.a.": "does not apply" };
const RANK = ["n.a.", "ok", "unknown", "fail"];

const KIND_ICONS = {
  tool: "terminal",
  library: "library",
  "desktop-app": "desktop",
  notes: "notes",
  "web-app": "globe",
  bot: "bot",
  "client-app": "phone",
  "static-site": "page",
};
const BREAK_ICONS = { nothing: "check", "no-hook": "hook", warn: "warn", tier: "layers", release: "tag", model: "trash" };
const STATE_ICONS = { fail: "cross", unknown: "question", ok: "check", "n.a.": "dash" };

// A drawing from the page's own set. It is decoration: the words beside it say the same.
function icon(name) {
  const space = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(space, "svg");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("focusable", "false");
  const use = document.createElementNS(space, "use");
  use.setAttribute("href", `#i-${name}`);
  svg.append(use);
  return svg;
}

function element(name, text, className) {
  const node = document.createElement(name);
  node.textContent = text;
  if (className) {
    node.className = className;
  }
  return node;
}

function choices(box, name, icons, options) {
  for (const [value, text] of options) {
    const input = document.createElement("input");
    input.type = "radio";
    input.name = name;
    input.value = value;
    input.checked = value === options[0][0];
    const label = document.createElement("label");
    label.append(input, icon(icons[value]), text);
    box.append(label);
  }
}

function ruleRow([rule, asks], findings) {
  const own = findings.filter((finding) => finding.rule === rule);
  const state = own.reduce((worst, { state: next }) => (RANK.indexOf(next) > RANK.indexOf(worst) ? next : worst), "n.a.");
  const row = document.createElement("tr");
  const head = element("th", rule);
  head.scope = "row";
  const result = element("td", WORDS[state], `state ${state === "n.a." ? "na" : state}`);
  // What a passing rule says (a kind, a version) explains nothing here.
  const messages = own.filter((finding) => state !== "ok" && finding.state === state && finding.message);
  result.prepend(icon(STATE_ICONS[state]), " ");
  for (const { message } of messages) {
    result.append(element("span", message, "why"));
  }
  row.append(head, element("td", asks), result);
  return row;
}

function show() {
  const chosen = new FormData(document.querySelector("#pick"));
  const kind = data.kinds.find((entry) => entry.kind === chosen.get("kind"));
  const run = kind.runs.find((entry) => entry.id === chosen.get("break"));
  const failed = new Set(run.findings.filter((finding) => finding.state === "fail").map((finding) => finding.rule));
  document.querySelector("#kind-note").textContent = KIND_NOTES[kind.kind];
  document.querySelector("#summary").textContent =
    run.exit === 0 ? "No broken rule: exit 0." : `Broken: ${[...failed].join(", ")}. Exit ${run.exit}.`;
  document.querySelector("#terminal").textContent = ["$ tierline check", ...run.lines, `$ echo $?`, run.exit].join("\n");
  document.querySelector("#rules").replaceChildren(...RULES.map((rule) => ruleRow(rule, run.findings)));
}

choices(document.querySelector("#kinds"), "kind", KIND_ICONS, data.kinds.map(({ kind }) => [kind, kind]));
choices(
  document.querySelector("#breaks"),
  "break",
  BREAK_ICONS,
  data.breaks.map(({ id, label }) => [id, label]),
);
for (const cell of document.querySelectorAll("[data-budget]")) {
  cell.textContent = `${data.budgets[cell.dataset.budget]} s`;
}
// The choice is in the address, so a run can be linked to.
const linked = new URLSearchParams(location.hash.slice(1));
for (const name of ["kind", "break"]) {
  const input = [...document.querySelectorAll(`input[name="${name}"]`)].find((one) => one.value === linked.get(name));
  if (input) {
    input.checked = true;
  }
}
document.querySelector("#pick").addEventListener("change", () => {
  history.replaceState(null, "", `#${new URLSearchParams(new FormData(document.querySelector("#pick")))}`);
  show();
});
show();
