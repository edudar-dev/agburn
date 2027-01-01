// The synthetic report that the page shows. Its sessions add up to $20.

const SUBAGENTS = [
  { title: "Audit rounding", id: "5d0e61aa", cost: 3, share: "75.0%", updated: "10:07", duration: "18m",
    input: "95k", cache: "1.90M", output: "30k", started: "09:49", hit: "95%", model: "gpt-5.4-mini" },
  { title: "Check fixtures", id: "91bc3f20", cost: 1, share: "25.0%", updated: "10:04", duration: "9m",
    input: "40k", cache: "700k", output: "10k", started: "09:55", hit: "95%", model: "gpt-5.4-mini" },
];

export const SESSIONS = [
  { agent: "codex", title: "Refactor billing export", id: "c7a129be", main: 8, subagents: SUBAGENTS,
    updated: "10:18", live: true, duration: "42m", input: "435k", cache: "9.60M", output: "135k",
    started: "09:36", hit: "96%", models: [["gpt-5.4", 8, 67], ["gpt-5.4-mini", 4, 33]] },
  { agent: "codex", title: "Check keyboard navigation", id: "3b77d1e4", main: 2, subagents: [],
    updated: "10:09", duration: "40m", input: "60k", cache: "1.20M", output: "20k",
    started: "09:29", hit: "95%", model: "gpt-5.4-mini" },
  { agent: "claude", title: "Review billing migration", id: "e2f40c96", main: 6, subagents: [],
    updated: "09:59", duration: "40m", input: "120k", cache: "4.10M", output: "52k",
    started: "09:19", hit: "97%", model: "claude-opus-5" },
];

// The receipts add one Antigravity session, which the watch preview leaves out.
export const RECEIPTS = [
  { ...SESSIONS[0], label: "Codex CLI", files: "~/.codex/" },
  { ...SESSIONS[2], label: "Claude Code", files: "~/.claude/projects/" },
  { agent: "antigravity", label: "Antigravity", files: "~/.gemini/antigravity*/", title: "Draft release notes",
    id: "a40c7de3", main: 2.5, duration: "26m", subagents: [{ title: "Collect changes", cost: 1 }] },
];

export const subagentCost = ({ subagents }) => subagents.reduce((sum, { cost }) => sum + cost, 0);
export const totalCost = (session) => session.main + subagentCost(session);
export const usd = (cost) => `$${cost.toFixed(3)}`;
