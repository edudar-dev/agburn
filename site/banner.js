// The banner: a campfire on a desert ledge. The picked receipt sets its flames and price tags.
import { subagentFlame, logs, parentFlame, twigs } from "./flames.js";
import { disc, ground, skyline, sprite, turf } from "./pixels.js";
import { RECEIPTS, totalCost } from "./sample.js";

const EDGE_LEFT = -800;
const EDGE_RIGHT = 1280;
const FLOOR = 214;

const SAGUARO = [
  "......ttt......", ".....ttttt.....", ".....ttttt.....", ".....ttttt.....", ".tt..ttttt.....", "tttt.ttttt.....",
  "tttt.ttttt..tt.", "tttt.ttttt.tttt", "tttt.ttttt.tttt", "tttt.ttttt.tttt", "tttttttttt.tttt", ".ttttttttttttt.",
  "..tttttttttttt.", ".....tttttttt..", ".....ttttt.....", ".....ttttt.....", ".....ttttt.....", ".....ttttt.....",
  ".....ttttt.....", ".....ttttt.....", ".....ttttt.....", ".....ttttt.....",
];
const BRUSH = ["..t...t....", ".tt.t.tt.t.", "..ttttttt..", "ttttttttttt", ".ttttttttt."];
const PLANTS = { saguaro: { rows: SAGUARO, width: 15, height: 22 }, brush: { rows: BRUSH, width: 11, height: 5 } };

// Every layer's ground, far to near. Steep pairs of points make the mesas. Plants stand on it.
const LAYERS = [
  { fill: "far", step: 4, points: [[EDGE_LEFT, 128], [-420, 124], [-408, 92], [-250, 92], [-236, 122], [-90, 126], [-78, 104], [-10, 104], [2, 126], [150, 130], [162, 112], [176, 110], [186, 92], [236, 92], [246, 112], [262, 116], [270, 130], [404, 128], [418, 98], [430, 96], [438, 78], [540, 78], [552, 104], [566, 122], [760, 120], [774, 90], [900, 90], [914, 124], [EDGE_RIGHT, 126]], plants: [] },
  { fill: "ridge", step: 4, points: [[EDGE_LEFT, 140], [-300, 134], [-150, 140], [-138, 118], [-112, 116], [-104, 106], [-56, 106], [-46, 128], [-30, 142], [90, 147], [230, 146], [340, 146], [448, 140], [460, 118], [474, 116], [482, 104], [610, 104], [622, 132], [EDGE_RIGHT, 134]],
    plants: [["saguaro", 118, 0.5], ["saguaro", 206, 0.6], ["saguaro", 219, 0.42], ["brush", 160, 0.6], ["saguaro", 438, 0.8], ["brush", -20, 0.8]] },
  { fill: "woods", step: 3, points: [[EDGE_LEFT, 146], [-120, 140], [-20, 148], [70, 160], [170, 165], [262, 154], [330, 150], [430, 148], [500, 136], [600, 126], [EDGE_RIGHT, 134]],
    plants: [["saguaro", -88, 2.2], ["saguaro", -40, 1.7], ["saguaro", 6, 1.1], ["brush", 34, 1], ["brush", 92, 0.8], ["saguaro", 236, 1], ["brush", 214, 0.8], ["saguaro", 462, 1.7], ["saguaro", 556, 2.2], ["brush", 508, 1.6], ["saguaro", 660, 2.4], ["saguaro", -240, 2]] },
  { fill: "near", step: 2, points: [[EDGE_LEFT, 160], [-60, 156], [24, 166], [90, 174], [210, 178], [244, 170], [262, 156], [290, 149], [440, 149], [462, 154], [500, 146], [560, 138], [EDGE_RIGHT, 144]],
    plants: [["saguaro", -62, 2.9], ["brush", -20, 2], ["saguaro", -160, 3.2], ["brush", 22, 1.4], ["brush", 472, 1.8], ["saguaro", 512, 3.3], ["brush", 566, 2.6], ["saguaro", 620, 3.6], ["saguaro", -330, 3.4], ["brush", 700, 3]] },
];

const heightAt = (corners, x) => corners.findLast(([left]) => left <= x)[1];

function layer({ fill, step, points, plants }) {
  const corners = skyline(points, step);
  const planted = plants.map(([kind, x, scale]) => {
    const { width, height } = PLANTS[kind];
    const y = heightAt(corners, x) - (height - 1) * scale;
    return `<use href="#${kind}" transform="translate(${(x - (width * scale) / 2).toFixed(1)} ${y.toFixed(1)}) scale(${scale})"/>`;
  });
  return `<g fill="var(--${fill})"><path d="${ground(corners, FLOOR)}"/>${planted.join("")}</g>`;
}

const LEDGE = skyline([[250, 166], [262, 156], [290, 149], [440, 149], [462, 154], [476, 160]], 2);
const ledge = `<path fill="var(--soil)" d="${turf(LEDGE, 9)}"/><path fill="var(--brand)" d="${turf(LEDGE, 4)}"/>
<path fill="var(--glow)" d="M306 149h112v2h-112zM322 151h80v1h-80z"/>
<path fill="var(--near)" d="M292 152h16v1h-16zM420 151h14v2h-14z"/>
<path fill="var(--soil)" d="M296 166h14v2h-14zM330 162h22v2h-22zM376 168h16v2h-16zM414 163h12v2h-12z"/>`;

const CLOUD = [
  "..........ccccccccc...................", "....cccccccccccccccccccccc............", "cccccccccccccccccccccccccccccccccccccc",
  "......................................", ".........ccccccccccccccccccc..........",
];
const clouds = [[208, 44, 0.8], [400, 34, 1.1], [250, 82, 0.6], [30, 38, 0.9], [-150, 58, 1.3], [560, 52, 1.4], [-420, 40, 1.3], [780, 60, 1.3]]
  .map(([x, y, scale]) => `<use href="#cloud" transform="translate(${x} ${y}) scale(${scale})"/>`).join("");
const stars = [[262, 50], [300, 26], [440, 60], [392, 20], [24, 54], [190, 28], [500, 34], [120, 22], [-90, 40], [590, 30]]
  .map(([x, y], i) => (i % 3 ? `M${x} ${y}h1v1h-1z` : `M${x} ${y - 3}h1v3h3v1h-3v3h-1v-3h-3v-1h3z`)).join("");

// Price tags in a 3 by 5 pixel face.
const DIGITS = {
  $: [".d.", "ddd", "dd.", "ddd", ".dd", "ddd", ".d."], ".": [".", ".", ".", ".", "d"],
  0: ["ddd", "d.d", "d.d", "d.d", "ddd"], 1: [".d.", "dd.", ".d.", ".d.", "ddd"], 2: ["ddd", "..d", "ddd", "d..", "ddd"],
  3: ["ddd", "..d", "ddd", "..d", "ddd"], 5: ["ddd", "d..", "ddd", "..d", "ddd"], 6: ["ddd", "d..", "ddd", "d.d", "ddd"],
};
const TAG_PADDING = 4;
function tag(cost, scale, [x, y]) {
  const glyphs = [...`$${cost}`].map((digit) => DIGITS[digit]);
  // The dollar sign is a pixel taller at each end than the digits.
  const rows = DIGITS.$.map((_, row) => glyphs.map((glyph) => (glyph.length > 5 ? glyph[row] : glyph[row - 1] ?? ".".repeat(glyph[0].length))).join("."));
  const width = rows[0].length + TAG_PADDING * 2;
  return `<g transform="translate(${x - (width * scale) / 2} ${y}) scale(${scale})">
<path fill="var(--char)" stroke="var(--rim)" stroke-width=".6" d="M1 0h${width - 2}v1h1v10h-1v1h-${width / 2 - 3}v1h-1v1h-2v-1h-1v-1h-${width / 2 - 3}v-1h-1v-10h1z"/>
<g transform="translate(${TAG_PADDING} 2.5)">${sprite(rows, { d: 'fill="currentColor"' })}</g></g>`;
}

const FIREPLACE = [364, 149];
const SUBAGENT_SPOTS = [303, 425];
const fire = (session) => {
  const [x, y] = FIREPLACE;
  const small = session.subagents.map(({ cost }, i) => `<g class="small" transform="translate(${SUBAGENT_SPOTS[i]} ${y})">
<ellipse class="light" rx="24" ry="5"/><g transform="translate(-8 -3) scale(1.25)">${twigs}</g>
<g transform="translate(-7.7 -20) scale(1.4)">${subagentFlame}</g>${tag(cost, 1.15, [0, -39])}</g>`);
  return `<g data-session="${session.agent}" style="color:var(--${session.agent}-tag)">${small.join("")}
<g transform="translate(${x} ${y})">${tag(totalCost(session), 1.9, [0, -83])}</g></g>`;
};
const EMBERS = [[350, 104, 0], [372, 96, 1.4], [383, 110, 2.6], [340, 116, 3.3], [364, 92, 4.4]];
const embers = EMBERS.map(([x, y, wait]) =>
  `<rect class="spark" x="${x}" y="${y}" width="1.6" height="1.6" style="--wait:-${wait}s"/>`).join("");

const plant = ([name, { rows }]) => `<g id="${name}">${sprite(rows, { t: "" })}</g>`;
const scene = `<svg class="scene" viewBox="0 0 480 180" shape-rendering="crispEdges" aria-hidden="true">
<defs>${Object.entries(PLANTS).map(plant).join("")}<g id="cloud">${sprite(CLOUD, { c: "" })}</g>
<radialGradient id="glow"><stop stop-color="var(--flame)" stop-opacity=".55"/><stop offset="1" stop-color="var(--flame)" stop-opacity="0"/></radialGradient></defs>
<g fill="var(--cloud)">${clouds}</g>
<path class="stars" fill="var(--mark)" d="${stars}"/>
<path fill="var(--sun)" transform="translate(300 118)" d="${disc(38)}"/>
<path fill="var(--haze)" d="M246 100h30v2h-30zM312 92h34v2h-34zM268 124h58v2h-58z"/>
${LAYERS.map(layer).join("\n")}
<circle class="light" cx="${FIREPLACE[0]}" cy="126" r="74"/>
${ledge}
<g transform="translate(${FIREPLACE[0] - 25} ${FIREPLACE[1] - 6}) scale(2)">${logs}</g>
<g transform="translate(${FIREPLACE[0] - 19} ${FIREPLACE[1] - 50}) scale(2)">${parentFlame}</g>
${embers}
${RECEIPTS.map(fire).join("\n")}
</svg>`;

// Spend over a day, running in from the page edge below the headline: height, then agent.
const HOURS = "3c 5c 4a 7x 6c 9x 12x 8c 5a 10x 14x 11c 7a 9c 16x 13x 10c 6a 12x 19x 15c 9a 14x 24x 18x";
const AGENTS = { c: "claude", x: "codex", a: "antigravity" };
const BAR = { width: 8, pitch: 12, scale: 2.2 };
const hours = HOURS.split(" ").map((hour, i) => {
  const height = Math.round(Number.parseInt(hour, 10) * BAR.scale);
  return `<rect x="${i * BAR.pitch}" y="${60 - height}" width="${BAR.width}" height="${height}" fill="var(--${AGENTS[hour.at(-1)]})"/>`;
});
const spend = `<svg class="spend" viewBox="0 0 300 60" aria-hidden="true">${hours.join("")}</svg>`;

export const banner = `<div class="spread">
<h2>See what every<br>session <em>burned.</em></h2>
<div class="panorama" aria-hidden="true">${scene}</div>
${spend}
</div>`;

export const bannerStyles = `
.spread {
  --cloud: light-dark(var(--surface), oklch(33% .045 var(--hue)));
  --sun: light-dark(oklch(99.5% .012 var(--hue)), oklch(95% .035 var(--hue)));
  --haze: light-dark(oklch(89% .07 var(--hue)), oklch(56% .1 var(--hue)));
  --far: light-dark(oklch(82% .075 var(--hue)), oklch(45% .085 var(--hue)));
  --ridge: light-dark(oklch(70% .1 var(--hue)), oklch(37% .07 var(--hue)));
  --woods: light-dark(oklch(49% .085 var(--hue)), oklch(29% .055 var(--hue)));
  --near: light-dark(oklch(25% .05 var(--hue)), oklch(21% .04 var(--hue)));
  --soil: light-dark(oklch(41% .075 var(--hue)), oklch(38% .07 var(--hue)));
  --glow: oklch(88% .1 70); --rim: light-dark(transparent, oklch(56% .1 var(--hue)));
  --codex-tag: rgb(129 199 242); --claude-tag: rgb(237 165 195); --antigravity-tag: rgb(230 178 124);
  --twilight: light-dark(var(--page), var(--tile)); --shade: light-dark(var(--code), var(--page));
  position: relative; isolation: isolate; min-height: clamp(200px, 26vw, 345px);
  display: flex; align-items: center; padding: 0 0 4.4% 5%;
}
.spread h2 { margin: 0; font: bold clamp(32px, 4.9vw, 65px)/1.02 var(--serif); letter-spacing: -.05em; }
.spread em { font-weight: 400; color: var(--link); }
.panorama {
  position: absolute; inset: 0 calc(50% - 50vw); overflow: hidden; z-index: -2; border-block: 1px solid var(--text);
  background: linear-gradient(var(--shade), var(--twilight) 35%, var(--haze) 92%);
}
.scene {
  position: absolute; width: min(100vw, 1328px); height: auto; left: 50%; transform: translateX(-50%);
  bottom: max(-4vw, -53px); overflow: visible;
}
.stars { opacity: 0; }
.light { fill: url(#glow); opacity: .8; }
.spark { fill: var(--ember); opacity: 0; }
.spend {
  position: absolute; z-index: -1; bottom: 1px; left: calc(50% - 50vw); height: clamp(30px, 4vw, 54px); width: auto; opacity: .85;
  mask-image: linear-gradient(to right, transparent 4%, #000 75%);
}
@media (prefers-color-scheme: dark) {
  .spread em { color: oklch(85% .08 var(--hue)); }
  .stars, .light { opacity: 1; }
  .spark { fill: var(--flame); }
}
@media screen {
  ${RECEIPTS.map(({ agent }) => `main:has(#receipt-${agent}:not(:checked)) .scene [data-session="${agent}"] { display: none; }`).join("\n  ")}
}
@media screen and (prefers-reduced-motion: no-preference) {
  .spark { animation: rise 5.5s steps(14) var(--wait) infinite; }
  @keyframes rise { 0% { opacity: 0; transform: translate(0, 10px); } 12% { opacity: 1; } 70% { opacity: .7; } 100% { opacity: 0; transform: translate(9px, -62px); } }
}
@media (max-width: 39rem) {
  .spread { min-height: clamp(256px, 68vw, 350px); padding: 0; align-items: start; justify-content: center; }
  .spread h2 { font-size: clamp(30px, 8.6vw, 46px); text-align: center; margin-top: 3.6vw; }
  .scene { width: min(140vw, 706px); bottom: -6vw; left: 24%; }
  .spend { display: none; }
}
`;
