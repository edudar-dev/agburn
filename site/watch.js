// Interactive watch as a working miniature: native radio buttons stand in for its keys.
import { subagentCost, SESSIONS, totalCost, usd } from "./sample.js";

const VIEWS = ["Explorer", "Dashboard", "Table"];
const REPORT_TOTAL = SESSIONS.reduce((sum, session) => sum + totalCost(session), 0);
const COSTLIEST = Math.max(...SESSIONS.map(totalCost));
const PARENT = SESSIONS.findIndex(({ subagents }) => subagents.length);
const [parent] = SESSIONS.slice(PARENT);

const AGENTS = [...new Set(SESSIONS.map(({ agent }) => agent))].sort().map((agent) => {
  const cost = SESSIONS.filter((session) => session.agent === agent).reduce((sum, session) => sum + totalCost(session), 0);
  return { agent, cost, share: (cost / REPORT_TOTAL) * 100 };
});
const ink = (agent) => `--ink:var(--${agent})`;

const head = (name, count) =>
  `<div class="line head"><span>Agent</span><span>${name}</span><span class="now">Updated ↓</span><span class="wide">Dur</span><span class="wide">${count}</span><span>Total</span></div>`;
const line = ({ agent, title, updated, live, duration }, count, cost, share) =>
  `<b class="agent">${agent}</b><span class="title">${title}</span><span class="dim">${live ? "<i>●</i> " : ""}${updated}</span>
<span class="dim wide">${duration}</span><span class="dim wide">${count}</span><span class="cost" style="--share:${Math.round(share * 100)}%">${usd(cost)}</span>`;
const subagentCount = ({ subagents }) => (subagents.length ? `<i>+${subagents.length}</i>` : "·");
const sessionLine = (session, i, view) => {
  const cost = totalCost(session);
  return `<label class="line row-${i}" for="session-${i}" style="${ink(session.agent)}">${line(session, subagentCount(session), cost, cost / COSTLIEST)}</label>`;
};

const facts = (entries) => `<dl>${entries.map(([name, value]) => `<div><dt>${name}</dt><dd>${value}</dd></div>`).join("")}</dl>`;
const usage = ({ input, cache, output, started, updated, hit }) =>
  facts([["Input", input], ["Cache", cache], ["Output", output]]) + facts([["Started", started], ["Updated", updated], ["Cache hit", `<i>${hit}</i>`]]);
const models = ({ models: used, model }) => used
  ? `<b>Model breakdown</b>${used.map(([name, cost, share]) => `<p class="model"><span>${name}</span><s style="--share:${share}%"></s><span>${usd(cost)}</span><span class="dim">${share}%</span></p>`).join("")}`
  : facts([["Model", model]]);

const toSubagents = (text) => `<label for="session-subagents"><i>${text}</i></label>`;
const inspector = (session, i) => `<div class="inspector" data-focus="${i}" style="${ink(session.agent)}">
<b>${session.title}</b><p class="who"><span class="agent">${session.agent}</span><span class="dim">#${session.id}</span></p>
${facts([["Main", usd(session.main)], ["Subagent cost", usd(subagentCost(session))], session.subagents.length
  ? [toSubagents("Subagents"), toSubagents(`${session.subagents.length} →`)] : ["Subagents", 0]])}
${usage(session)}
${models(session)}</div>`;

const [first] = parent.subagents;
const subagentInspector = `<div class="inspector" data-focus="subagents" style="${ink(parent.agent)}">
<b>${first.title}</b><p class="who"><span class="agent">${parent.agent}</span><span class="dim">#${first.id}</span></p>
${facts([["Total", usd(first.cost)], ["Duration", first.duration], ["Share of subagent cost", first.share]])}
${usage(first)}
${facts([["Model", first.model]])}</div>`;
const subagentLines = `<div class="list" data-focus="subagents" style="${ink(parent.agent)}">
<p><label for="session-${PARENT}"><i>← Parent</i></label> <span class="dim">2 subagents of</span> ${parent.title}</p>
${head("Subagent cost", "Share")}
${parent.subagents.map((subagent, i) => `<div class="line${i ? "" : " picked"}">${line({ ...subagent, agent: parent.agent }, subagent.share, subagent.cost, subagent.cost / first.cost)}</div>`).join("\n")}</div>`;

const explorer = `<div class="view explorer">
<div class="list" data-focus="sessions">${head("Session", "Subagents")}
${SESSIONS.map(sessionLine).join("\n")}</div>
${subagentLines}
${SESSIONS.map(inspector).join("\n")}
${subagentInspector}</div>`;

const dashboard = `<div class="view dashboard"><div class="list">
<p><b>Spend by agent</b> <span class="dim">all time · limit 15</span></p>
${AGENTS.map(({ agent, cost, share }) => `<p class="spent" style="${ink(agent)}"><b class="agent">${agent}</b><span>${usd(cost)}</span><span class="dim">${share.toFixed(1)}%</span><s style="--share:${share}%"></s></p>`).join("\n")}
${head("Session", "Subagents")}
${SESSIONS.map(sessionLine).join("\n")}</div></div>`;

const COLUMNS = [
  ["Agent", ({ agent }) => `<b class="agent">${agent}</b>`], ["ID", ({ id }) => id, "wide"],
  ["Updated ↓", ({ updated }) => updated, "wide"], ["Dur", ({ duration }) => duration, "wide"],
  ["Total", (session) => `<b class="agent">${usd(totalCost(session))}</b>`], ["Main", ({ main }) => usd(main)], ["Subagent cost", (session) => usd(subagentCost(session))],
  ["Subagents", subagentCount], ["In", ({ input }) => input, "wide"], ["Cache", ({ cache }) => cache, "wide"],
];
const cell = (tag, content, name) => `<${tag}${name ? ` class="${name}"` : ""}>${content}</${tag}>`;
const table = `<div class="view table"><table>
<thead><tr>${COLUMNS.map(([name, , width]) => cell("th", name, width)).join("")}</tr></thead>
<tbody>${SESSIONS.map((session, i) => `<tr class="row-${i}" style="${ink(session.agent)}">${COLUMNS.map(([, value, width]) => cell("td", value(session), width)).join("")}</tr>`).join("\n")}</tbody>
</table></div>`;

const FOCUS = [...SESSIONS.map(({ title }, i) => [String(i), title]), ["subagents", `Subagents of ${parent.title}`]];

const sessionInput = ([id, title]) =>
  `<input type="radio" name="session" id="session-${id}" aria-label="${title}"${id === "0" ? " checked" : ""}>`;
const viewTab = (view, i) => `<input type="radio" name="view" id="view-${view.toLowerCase()}"${i ? "" : " checked"}>
<label for="view-${view.toLowerCase()}">${i + 1} ${view}</label>`;
const KEYS = [["↑", "Prev"], ["↓", "Next"], ["↵", "Details"], ["→", "Subagents"], ["s", "Sort"], ["r", "Refresh"], ["q", "Quit"]];

// Each picked view, session and row, as CSS over the radio buttons.
const shownView = (view) =>
  `.tui:has(#view-${view.toLowerCase()}:checked) .${view.toLowerCase()} { display: ${view === "Explorer" ? "grid" : "block"}; }`;
const hiddenFocus = ([id]) => `.tui:not(:has(#session-${id}:checked)) [data-focus="${id}"]`;
const pickedRow = (_, i) => {
  // A parent stays picked in the other views while Explorer lists its subagents.
  const picked = i === PARENT ? `:is(#session-${i}, #session-subagents)` : `#session-${i}`;
  return `.tui:has(${picked}:checked) .row-${i} { background: var(--pick); }
.tui:has(${picked}:checked) .line.row-${i}::before { ${MARKER} }`;
};
const MARKER = 'content: "▸"; color: var(--accent); position: absolute; left: .8rem;';

export const watch = `<section id="watch">
<div class="heading"><h2>Watch it live</h2><span class="note">Sample data. Pick a view or a session.</span></div>
<div class="tui">
<fieldset><legend>Session</legend>${FOCUS.map(sessionInput).join("")}</fieldset>
<div class="bar"><b class="now">agburn</b>
<div class="tabs" role="group" aria-label="View">${VIEWS.map(viewTab).join("")}</div>
<span class="now clock wide">● 10:19:57</span></div>
<div class="bar"><b class="now">${usd(REPORT_TOTAL)}</b><span class="dim">${SESSIONS.length} sessions · all time</span><span class="dim wide"><i>●</i> updated within 5m</span><span class="dim clock">1–3 of 3 all</span></div>
<div class="strip">${AGENTS.map(({ agent, share }) => `<s style="width:${share}%;background:var(--${agent})"></s>`).join("")}</div>
${explorer}
${dashboard}
${table}
<div class="bar keys" aria-hidden="true">${KEYS.map(([key, name]) => `<span><b class="now">${key}</b> ${name}</span>`).join("")}</div>
</div>
</section>`;

export const watchStyles = `
/* Agent inks and, below, the two palettes of the terminal itself, from src/interactive/style.rs. */
:root {
  --codex: light-dark(rgb(0 89 128), rgb(129 199 242)); --claude: light-dark(rgb(122 58 87), rgb(237 165 195));
  --antigravity: light-dark(rgb(117 70 3), rgb(230 178 124));
}
.heading { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 0 1rem; }
fieldset { border: 0; margin: 0; padding: 0; position: absolute; }
legend { position: absolute; clip-path: inset(50%); }
.tui {
  --bg: light-dark(rgb(255 244 241), rgb(16 9 8)); --panel: light-dark(#fff, rgb(28 20 18));
  --fg: light-dark(rgb(33 24 22), rgb(238 230 228)); --accent: light-dark(rgb(144 49 26), rgb(240 150 127));
  --pick: light-dark(rgb(239 210 202), rgb(47 29 25)); --dim: light-dark(rgb(88 78 75), rgb(168 160 158));
  --track: light-dark(rgb(209 197 194), rgb(51 43 42));
  position: relative; background: var(--bg); color: var(--fg); border: 1px solid var(--border); border-radius: .5rem; overflow: hidden;
  font: .86rem/1.75 var(--mono); padding-top: .55rem; box-shadow: 0 .6rem 1.8rem oklch(25% .05 var(--hue) / .13);
}
.tui i, .tui .now { color: var(--accent); font-style: normal; }
.tui .dim { color: var(--dim); }
.tui .agent { color: var(--ink); }
.tui p { margin: 0; }
.bar { display: flex; flex-wrap: wrap; align-items: center; gap: 0 1.2rem; padding: 0 1rem; }
.clock { margin-left: auto; }
.tabs { display: flex; gap: .3rem; margin-left: 2.4rem; }
.tabs label { padding: .05rem .6rem; color: var(--dim); }
.tabs label:hover { color: var(--accent); }
.tabs input:checked + label { background: var(--accent); color: var(--bg); font-weight: 700; }
.strip { display: flex; height: 3px; margin: .35rem 1rem .2rem; }
.view { display: none; min-height: 22.3rem; }
.list { padding: .35rem 0; min-width: 0; }
.list > p { padding: 0 1rem; }
.line {
  display: grid; grid-template-columns: 8.4em minmax(0, 1fr) 6.6em 4.4em 7.6em 6.4em; gap: 0 1em; padding: 0 1rem 0 1.9rem; position: relative;
}
.line > :nth-child(n+3) { text-align: right; }
.head { color: var(--dim); background: var(--panel); text-transform: uppercase; font-weight: 600; }
.title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cost { color: var(--ink); background: linear-gradient(color-mix(in srgb, var(--ink) 19%, transparent) 0 0) 0 / var(--share) 100% no-repeat; }
.explorer { grid-template-rows: 1fr auto; }
.inspector {
  background: var(--panel); padding: .5rem 1rem .8rem; border-top: 1px solid var(--track);
  display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0 3rem; align-content: start;
}
.inspector > :is(b, .who, .model) { grid-column: 1 / -1; }
.who { display: flex; justify-content: space-between; }
.inspector dl { margin: .5rem 0; }
.inspector dl div { display: flex; justify-content: space-between; gap: .6rem; }
.inspector dt { color: var(--dim); }
.inspector dd { margin: 0; font-weight: 600; }
.model { display: grid; grid-template-columns: 8.4em 1fr 4.6em 2.6em; gap: 0 .7em; align-items: center; color: var(--ink); text-align: right; }
.model span:first-child { text-align: left; }
.tui s { text-decoration: none; }
.model s, .spent s { height: .95em; background: linear-gradient(var(--ink) 0 0) 0 / var(--share) 100% no-repeat var(--track); }
.spent { display: grid; grid-template-columns: 6.6em 4.6em 3.6em 1fr; gap: 0 1em; align-items: center; }
.spent + .head { margin-top: .8rem; }
.table table { border-collapse: collapse; width: 100%; }
.table th { color: var(--dim); background: var(--panel); text-transform: uppercase; }
.table th, .table td { text-align: right; padding: 0 .55rem; }
.table :is(th, td):first-child { text-align: left; padding-left: 1.9rem; }
.table :is(th, td):last-child { padding-right: 1rem; }
.keys { background: var(--panel); border-top: 1px solid var(--track); padding-block: .2rem; }
.picked { background: var(--pick); }
.picked::before { ${MARKER} }
label.line:hover { background: var(--pick); }
${VIEWS.map(shownView).join("\n")}
${FOCUS.map(hiddenFocus).join(",\n")},
.tui:has(#session-subagents:checked) [data-focus="sessions"] { display: none; }
${SESSIONS.map(pickedRow).join("\n")}
.tui:has([name="session"]:focus-visible) { outline: 2px solid var(--link); outline-offset: 2px; }
@media (max-width: 57rem) { .inspector { gap: 0 1.6rem; } }
@media (max-width: 46rem) {
  .tui { font-size: .74rem; }
  .tui .wide { display: none; }
  .bar { padding: 0 .6rem; gap: 0 .8rem; }
  .tabs { margin-left: auto; gap: 0; }
  .tabs label { padding: .35rem .42rem; }
  .view { min-height: 0; }
  .line { grid-template-columns: 4em minmax(0, 1fr) 4.4em 4.6em; gap: 0 .6em; padding: .4rem .6rem .4rem 1.2rem; }
  .line .title { white-space: normal; line-height: 1.35; }
  .line .agent { overflow: hidden; text-overflow: ellipsis; }
  .picked::before, .tui .line::before { left: .3rem !important; }
  .head .now { font-size: 0; } .head .now::before { content: "Upd ↓"; font-size: .74rem; }
  .inspector { grid-template-columns: 1fr; padding-inline: .7rem; }
  .model { grid-template-columns: 7.4em 1fr 4.4em 2.4em; }
  .spent { grid-template-columns: 4em 4.4em 3.4em 1fr; }
  .list > p { padding: 0 .6rem; }
  .table :is(th, td) { padding: .25rem .25rem; }
  .table th { font-size: .62rem; overflow-wrap: anywhere; }
  .table :is(th, td):first-child { padding-left: .6rem; }
}
`;
