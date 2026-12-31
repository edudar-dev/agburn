// How a report is made, and the receipt that one session tree adds up to.
import { sprite } from "./pixels.js";
import { subagentCost, RECEIPTS, totalCost, usd } from "./sample.js";

const LOG_FILES = sprite(
  [
    "......ooooooooooooo...", "......ommmmmmmmmmoo...", "......ommmmmmmmmmooo..", "...oooooooooooommmmo..", "...obbbbbbbbbooommmo..",
    "...obbbbbbbbbobommmo..", "oooooooooooobbboommo..", "ommmmmmmmmoobbbbommo..", "ommmmmmmmmomobbbommo..", "ommmmmmmmmooobbbommo..",
    "omccccmmmmmmobbbommo..", "ommmmmmmmmmmobbbommo..", "omxxxxxxxmmmobbbommo..", "ommmmmmmmmmmobbbommo..", "omccccccmmmmobbbommo..",
    "ommmmmmmmmmmobbboooo..", "omaaaammmmmmobbbo.....", "ommmmmmmmmmmobbbo.....", "omxxxxxmmmmmoooo......", "ommmmmmmmmmmo.........", "ooooooooooooo.........",
  ],
  { o: 'fill="var(--rim-ink)"', m: 'fill="var(--mark)"', b: 'fill="var(--brand)"', c: 'fill="oklch(52% .11 353)"', x: 'fill="oklch(52% .1 236)"', a: 'fill="oklch(58% .11 67)"' },
);
const COIN = sprite(
  [
    "......ooooooo......", "....oobbbbbbboo....", "...obbbbbbbbbsso...", "..obbmmmmmmmbbsso..", ".obbmbbbobbbbbbsso.", ".obmbbooooobbbbsso.",
    "obbmbobbobbbbbbssso", "obbmbobbobbbbbbssso", "obbbbooooobbbbbssso", "obbbbbbbobobbbbssso", "obbbbbbbobobbbbssso", "obbbbooooobbbbbssso",
    ".obbbbbbobbbbbbsso.", ".obbbbbbbbbbbbbsso.", "..obbbbbbbbbbbsso..", "...ossssssssssso...", "....oosssssssoo....", "......ooooooo......",
  ],
  { o: 'fill="var(--rim-ink)"', b: 'fill="var(--flame)"', m: 'fill="var(--core)"', s: 'fill="var(--ember)"' },
);

// The logo as pixels.
const PLAIN = "ommmmmmmmmmmmmmmo";
const TORN = ["..o...o...o...o..", ".omo.omo.omo.omo.", "ommmommmommmommmo"];
const RECEIPT = sprite(
  [
    ...TORN, PLAIN, "ommbbbbbbbbbbbmmo", "ommbbbbbbbbbbbmmo", PLAIN, PLAIN, "ommkkkkkkmmkkkmmo", PLAIN,
    "ommmmmmmmmmkkkmmo", PLAIN, "ommkkkkmmmmkkkmmo", PLAIN, PLAIN, ...TORN.toReversed(),
  ],
  { o: 'fill="var(--rim-ink)"', m: 'fill="var(--mark)"', b: 'fill="var(--flame)"', k: 'fill="var(--char)"' },
);

const step = (viewBox, art, name, caption) => `<div><svg aria-hidden="true" viewBox="${viewBox}"
shape-rendering="crispEdges">${art}</svg><strong>${name}</strong><small>${caption}</small></div>`;

const REPORTS = [
  { id: "today", label: "Today", command: "--today", note: "Every session active today, all agents." },
  { id: "models", label: "By model", command: "--today --by-model", note: "Splits each session’s cost by model." },
  { id: "agent", label: "One agent", command: "-a claude -p", note: "One agent, with each session’s share of the total." },
  { id: "export", label: "Export", command: "-f csv &gt; usage.csv", note: "Also <code>json</code> and <code>jsonl</code>." },
];
const report = ({ id, label, command, note }, i) => `<input type="radio" name="report" id="report-${id}"${i ? "" : " checked"}>
<label for="report-${id}">${label}</label>
<div><pre class="call"><code><span>agburn</span> ${command}</code></pre><p class="note">${note}</p></div>`;

export const howItWorks = `<section id="how">
<h2>How it works</h2>
<p>agburn prints one row per coding session: what it was about, how long it ran and what it cost.
Everything its subagents spent is folded into the session that started them.</p>
<div class="flow">
${step("0 0 20 21", LOG_FILES, "Your agents", "Keep local logs")}<i></i>
${step("0 -1 19 20", COIN, "ccusage", "Prices the tokens")}<i></i>
${step("0 0 17 18", RECEIPT, "agburn", "Adds titles, folds subagents")}
</div>
<span class="caption">Example · Pick a report</span>
<div class="choices" role="group" aria-label="Report">
${REPORTS.map(report).join("\n")}
</div>
</section>`;

const receipt = (session) => {
  const { agent, title, id, main, subagents, duration } = session;
  return `<div class="receipt" data-session="${agent}">
<div class="paper"><p class="shop">agburn</p><p>${agent} #${id}</p><p class="job">${title}</p>
<dl><dt>Main</dt><dd>${usd(main)}</dd>
${subagents.map(({ title: subagent, cost }) => `<dt>${subagent}</dt><dd>${usd(cost)}</dd>`).join("\n") || "<dt>No subagents</dt><dd>–</dd>"}</dl>
<dl class="total"><dt>Total</dt><dd>${usd(totalCost(session))}</dd></dl>
<i class="barcode"></i></div></div>`;
};

const choice = ({ agent, label }, i) =>
  `<input type="radio" name="receipt" id="receipt-${agent}"${i ? "" : " checked"}><label for="receipt-${agent}">${label}</label>`;
const reading = (session) => `<div class="reading" data-session="${session.agent}">
<dl><dt>Cost and tokens</dt><dd>ccusage</dd><dt>Titles and times</dt><dd><code>${session.files}</code></dd>
<dt>Main</dt><dd>${usd(session.main)}</dd><dt>Subagent cost</dt><dd>${usd(subagentCost(session))}</dd></dl>
<pre class="call"><code><span>agburn</span> -a ${session.agent}</code></pre></div>`;

export const wholeBill = `<section id="agents">
<h2>The whole bill</h2>
<div class="choices" role="group" aria-label="Agent">
${RECEIPTS.map(choice).join("\n")}
</div>
<div class="bill"><div>
<p>A session’s own cost can hide what it delegated. agburn itemizes both.</p>
${RECEIPTS.map(reading).join("\n")}
</div>
${RECEIPTS.map(receipt).join("\n")}
</div>
<p class="note">Sample data. Antigravity covers its IDE and CLI.</p>
</section>`;

export const howStyles = `
.frame { --rim-ink: light-dark(var(--tile), oklch(56% .1 var(--hue))); }
.flow {
  display: grid; grid-template-columns: 1fr 12% 1fr 12% 1fr; text-align: center; align-items: start; margin: 1.45rem 0;
}
.flow div { display: grid; justify-items: center; }
.flow svg { width: 5rem; height: 4.5rem; }
.flow strong { font: 600 1.02rem/1.45 var(--mono); margin: .5rem 0 .15rem; }
.flow small { color: var(--muted); font-size: .86rem; line-height: 1.35; text-wrap: balance; }
.flow i { border-top: 2px dashed var(--brand); margin: 2.3rem .2rem 0; position: relative; }
.flow i:after {
  content: ""; width: .52rem; height: .52rem; position: absolute; right: 0; top: -.38rem;
  border-right: 2px solid var(--link); border-top: 2px solid var(--link); transform: rotate(45deg);
}
#how .choices, #how .note { margin-bottom: 0; }
.call { margin: .4rem 0 .5rem; }
.call span { color: var(--link); font-weight: 650; }
.bill { display: grid; grid-template-columns: minmax(0, 1fr) 13.6rem; gap: 1.6rem; align-items: start; margin-bottom: 1rem; }
.reading dl, .receipt dl { display: grid; grid-template-columns: auto auto; margin: 0; }
.reading dt, .reading dd { margin: 0; padding: .42rem 0; border-top: 1px solid var(--border); font-size: .9rem; }
.reading dd { text-align: right; color: var(--link); font-weight: 550; }
.reading .call { margin-top: .7rem; }
.receipt { transform: rotate(3deg); margin: -3.4rem .4rem 0 0; filter: drop-shadow(.5rem .5rem 0 light-dark(oklch(88% .02 var(--hue)), oklch(10% .01 var(--hue)))); }
.paper {
  --tooth: .8rem; background: oklch(98% .012 80); color: oklch(24% .03 var(--hue)); padding: 1.3rem 1rem 1.5rem;
  font: .78rem/1.5 var(--mono);
  mask: conic-gradient(from 135deg at top, #000 90deg, #0000 0) top / var(--tooth) calc(var(--tooth) / 2) repeat-x,
    conic-gradient(from -45deg at bottom, #000 90deg, #0000 0) bottom / var(--tooth) calc(var(--tooth) / 2) repeat-x,
    linear-gradient(#000 0 0) center / 100% calc(100% - var(--tooth) + 2px) no-repeat;
}
.paper p { margin: 0; text-align: center; }
.paper .shop { font: bold 1.5rem/1.1 var(--serif); letter-spacing: -.05em; }
.paper .job { margin: .7rem 0 .5rem; padding: .45rem 0; border-block: 1px dashed currentColor; font-weight: 700; text-wrap: balance; }
.paper dt, .paper dd { margin: 0; padding: .1rem 0; }
.paper dd { text-align: right; }
.paper .total { margin-top: .5rem; padding-top: .35rem; border-top: 1px dashed currentColor; font-weight: 700; font-size: 1.08rem; color: oklch(47% .15 33); }
.barcode {
  display: block; height: 2rem; margin-top: .9rem;
  background: repeating-linear-gradient(90deg, currentColor 0 2px, #0000 2px 4px, currentColor 4px 5px, #0000 5px 9px, currentColor 9px 12px, #0000 12px 14px, currentColor 14px 15px, #0000 15px 17px);
}
@media screen {
  ${RECEIPTS.map(({ agent }) => `main:has(#receipt-${agent}:not(:checked)) .bill [data-session="${agent}"] { display: none; }`).join("\n  ")}
}
@media (max-width: 69rem) { .bill { grid-template-columns: minmax(0, 1fr); } .receipt { margin: .4rem auto 0; width: 15rem; } }
@media (max-width: 39rem) {
  .flow { grid-template-columns: 1fr 5% 1fr 5% 1fr; margin: 1.15rem 0; }
  .flow i { margin: 1.75rem 0 0; }
  .flow svg { width: 3.9rem; height: 3.5rem; }
  .flow small { font-size: .8rem; }
  .flow strong { font-size: .9rem; }
  .flow i:after { width: .36rem; height: .36rem; top: -.29rem; }
}
`;
