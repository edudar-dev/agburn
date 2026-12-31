// The logo brought to life: a session is a flame, and its subagents are the small ones beside it.
import { sprite } from "./pixels.js";

const PARENT = [
  "........o..........", "........oo.........", ".......oro.........", ".......orro........",
  "......orrro...o....", "......orrrro.oro...", ".o....orbrro.oro...", ".oo..orbbrrooro....",
  ".oro.orbbbrrrro....", ".orroobbbbbrrro....", "..orrrbbbbbbrrro...", "..orrbbbbbbbbrrro..",
  ".orrbbbbbbbbbbrro..", ".orrbbbmmmmbbbbrro.", ".orbbbmmmmmmmbbrro.", "orrbbmeemmmeembbrro",
  "orrbbmeemmmeembbrro", "orrbbmmmmmmmmmbbrro", "orrbbmmemmmemmbbrro", "orrbbmmmeeemmmbbrro",
  ".orrbbmmmmmmmbbrro.", ".oorrbbbmmmbbbrroo.", "...oorrrbbbrrroo...", ".....ooooooooo.....",
];
const PARENT_LICK = [
  "...................", ".........o.........", "........oo.........", ".......orro........",
  "......orrro........", ".....orrrro...o....", ".....orbrroo.oo....", "..o..orbbrrooro....",
  ".oo..orbbbrrrro....", ".oro.obbbbbrrro....", "..orrrbbbbbbrrro...", "..orrbbbbbbbbrrro..",
  ...PARENT.slice(12),
];
const SUBAGENT = [
  "....o......", "....oo.....", "...oro..o..", "...orro.oo.", "..orrbroro.", "..orbbrrro.", ".orbbbbbro.",
  ".orbmmmbro.", "orbmemembro", "orbmemembro", "orbmmmmmbro", ".orbbmbbro.", "..ooooooo..",
];
const SUBAGENT_LICK = [
  "...........", ".....o.....", "....oo.....", "...oroo.o..", "..orrbrooo.", "..orbbrrro.", ...SUBAGENT.slice(6),
];
const LOGS = [
  "...ooooooooooooooooooo...", "..olllllllllllllllllldo..", ".olllddllllllldddlllldko.", ".oddddddddddddddddddddko.",
  "..ooooooooooooooooooooo..",
];
const TWIGS = ["..ooooooooo..", ".olllldllldo.", "..ooooooooo.."];

const FIRE = {
  o: 'fill="var(--char)"', r: 'fill="var(--ember)"', b: 'fill="var(--flame)"', m: 'fill="var(--core)"', e: 'fill="var(--char)"',
};
const WOOD = { o: 'fill="var(--char)"', l: 'fill="var(--log)"', d: 'fill="var(--bark)"', k: 'fill="var(--core)"' };

// Two frames; only the first shows when motion is reduced.
const burning = (rest, lick) =>
  `<g class="rest">${sprite(rest, FIRE)}</g><g class="lick">${sprite(lick, FIRE)}</g>`;

export const PARENT_SIZE = [19, 24];
export const parentFlame = burning(PARENT, PARENT_LICK);
export const subagentFlame = burning(SUBAGENT, SUBAGENT_LICK);
export const logs = sprite(LOGS, WOOD);
export const twigs = sprite(TWIGS, WOOD);

export const flameStyles = `
.frame {
  --char: oklch(24% .05 var(--hue)); --ember: oklch(59% .165 33); --flame: oklch(75% .14 48);
  --core: oklch(90% .125 88); --log: oklch(48% .075 var(--hue)); --bark: oklch(36% .06 var(--hue));
}
.lick { visibility: hidden; }
@media screen and (prefers-reduced-motion: no-preference) {
  .rest, .lick { animation: lick .9s steps(1) infinite; }
  .lick { animation-delay: -.45s; }
  .small .rest { animation-duration: .74s; }
  .small .lick { animation-duration: .74s; animation-delay: -.37s; }
  @keyframes lick { 0% { visibility: visible; } 50%, 100% { visibility: hidden; } }
}
`;
