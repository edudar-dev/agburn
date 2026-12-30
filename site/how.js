// What one row of a report covers, and the commands that print it.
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
<span class="caption">Example · Pick a report</span>
<div class="choices" role="group" aria-label="Report">
${REPORTS.map(report).join("\n")}
</div>
</section>`;

export const howStyles = `
#how .choices, #how .note { margin-bottom: 0; }
.call { margin: .4rem 0 .5rem; }
.call span { color: var(--link); font-weight: 650; }
`;
