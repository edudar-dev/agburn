// Side artwork in the margins: a fuse runs down beside the text, and sessions branch off it
// with their subagents, each as a bar of what it cost. All CSS and SVG, so it needs no script.

const WIDTH = 1200;
const FUSE_X = 46;
// Each branch is [y, agent, start, main cost, subagent costs], in drawing units.
const TREES = [
  { height: 330, branches: [[60, "codex", 96, 250, [110, 44]], [210, "claude", 150, 180, []], [280, "antigravity", 96, 84, [36]]] },
  { height: 250, branches: [[50, "claude", 130, 210, [70, 52, 30]], [200, "codex", 96, 120, []]] },
  { height: 300, branches: [[50, "antigravity", 110, 130, [60]], [140, "codex", 96, 300, [90, 60, 24]], [270, "claude", 170, 70, []]] },
];
const LAST = { height: 170, branches: [[36, "codex", 96, 220, [80]], [130, "claude", 140, 150, []]] };
const SUBAGENT_PITCH = 22;
const BAR_HEIGHT = 11;

function branch([y, agent, start, cost, subagents]) {
  const bar = (x, top, width, name) => `<rect class="${name}" x="${x}" y="${top - BAR_HEIGHT / 2}" width="${width}" height="${BAR_HEIGHT}"/>`;
  const subagentX = start + 34;
  const subagentBars = subagents.map((subagent, i) => {
    const top = y + SUBAGENT_PITCH * (i + 1);
    return `<path class="twig" d="M${start + 14} ${y + BAR_HEIGHT / 2}V${top}H${subagentX}"/>${bar(subagentX, top, subagent * 2.4, "subagent")}`;
  });
  return `<g style="color:var(--${agent})"><path class="twig" d="M${FUSE_X} ${y}H${start}"/>${bar(start, y, cost * 2.1, "main")}${subagentBars.join("")}
<rect class="knot" x="${FUSE_X - 5}" y="${y - 5}" width="10" height="10"/></g>`;
}
const tree = ({ height, branches }) => `<svg viewBox="0 0 ${WIDTH} ${height}"><path class="fuse" d="M${FUSE_X} 0V${height}"/>${branches.map(branch).join("")}</svg>`;

/** The artwork beside one row, on both sides. */
export function gutter(position, rows) {
  return ["left", "right"].map((side, i) => {
    const edge = position ? (position === rows - 1 ? " end" : "") : " start";
    const drawn = position === rows - 1 ? [LAST] : [TREES[(position + i) % TREES.length], ...(position < 2 ? [TREES[(position + i + 1) % TREES.length]] : [])];
    return `<div class="gutter ${side}${edge}" aria-hidden="true"><i style="flex-grow:${i + 1}"></i>${drawn.map(tree).join("<i></i>")}<i style="flex-grow:${2 - i}"></i>
<b style="--wait:-${position * 3 + i * 5}s"></b></div>`;
  }).join("\n");
}

const FUSE_LEFT = `calc(var(--art) * ${(FUSE_X / WIDTH).toFixed(4)})`;
export const gutterStyles = `
.gutter { display: none; }
@media screen and (min-width: 80rem) {
  .gutter {
    position: absolute; top: 0; bottom: -1px; left: 100%; width: calc(50vw - 50%); overflow: clip;
    display: flex; flex-direction: column; pointer-events: none; --art: clamp(720px, 52vw, 1000px);
    --fuse: light-dark(oklch(52% .09 var(--hue) / .55), oklch(76% .085 var(--hue) / .45));
    mask-image: linear-gradient(to right, #000 45%, transparent);
  }
  .gutter.left { left: auto; right: 100%; transform: scaleX(-1); }
  .gutter svg { flex: none; display: block; width: var(--art); height: auto; }
  .gutter i {
    flex: 1 1 0; background: repeating-linear-gradient(var(--fuse) 0 5px, transparent 5px 8px) calc(${FUSE_LEFT} - 1px) 0 / 2px 100% no-repeat;
  }
  .gutter.start i:first-child { mask-image: linear-gradient(transparent, #000); }
  .gutter.end i:last-of-type { mask-image: linear-gradient(#000, transparent); }
  .fuse { stroke: var(--fuse); stroke-width: 2; stroke-dasharray: 5 3; vector-effect: non-scaling-stroke; }
  .twig { fill: none; stroke: currentColor; opacity: .4; vector-effect: non-scaling-stroke; }
  .main { fill: currentColor; opacity: .3; }
  .subagent { fill: currentColor; opacity: .17; }
  .knot { fill: var(--page); stroke: currentColor; stroke-width: 2.4; }
  .gutter b { display: none; }
}
@media screen and (min-width: 80rem) and (prefers-reduced-motion: no-preference) {
  .gutter b {
    display: block; position: absolute; left: calc(${FUSE_LEFT} - 3px); top: 0; width: 6px; height: 6px; background: var(--flame);
    box-shadow: 0 0 0 2px var(--ember), 0 0 12px 5px color-mix(in oklch, var(--flame) 55%, transparent);
    animation: burn 17s linear var(--wait) infinite;
  }
  @keyframes burn { 0% { top: 0; opacity: 0; } 4%, 55% { opacity: 1; } 60%, 100% { top: 100%; opacity: 0; } }
}
`;
