/**
 * The page in the newspaper layout shared with rolane.edudar.dev and covane.edudar.dev,
 * built from trusted source literals. Each of `rows` holds one or two sections of HTML,
 * and `index` links to IDs in them. `gutter` draws the artwork beside a row.
 */
export function edition({
  name,
  hue,
  icon,
  favicon,
  tagline,
  description,
  banner,
  links,
  index,
  version = "",
  styles = "",
  rows,
  gutter,
  footer,
}) {
  const contents = index
    .map(
      ([id, title], i) => `<a href="#${id}"><b>${String(i + 1).padStart(2, "0")}</b> ${title}</a>`,
    )
    .join("\n");
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${name}: ${tagline}</title>
<meta name="description" content="${description}">
<link rel="icon" href="${favicon}">
<style>
:root { --hue: ${hue}; }
${LAYOUT}
${styles}
</style>
</head>
<body>
<div class="frame">
<main>
<header>
${icon}
<h1>${name.toLowerCase()}</h1>${version}
<nav aria-label="Product">${links}</nav>
</header>
${banner}
<div class="index" role="navigation" aria-label="On this page">
${contents}
</div>
${rows
  .map(
    ({ id, content }, position) => `<div class="row"${id ? ` id="${id}"` : ""}>
${gutter(position, rows.length)}
${content}
</div>`,
  )
  .join("\n")}
</main>
<footer>
${footer}
</footer>
</div>
</body>
</html>
`;
}

const LAYOUT = `
:root {
  color-scheme: light dark;
  --tile: oklch(25% 0.045 var(--hue));
  --mark: oklch(94% 0.012 var(--hue));
  --brand: oklch(74% 0.095 var(--hue));
  --page: oklch(97.5% 0.010 var(--hue));
  --surface: oklch(100% 0 var(--hue));
  --code: oklch(94% 0.014 var(--hue));
  --border: oklch(87% 0.016 var(--hue));
  --text: oklch(22% 0.020 var(--hue));
  --muted: oklch(48% 0.020 var(--hue));
  --link: oklch(45% 0.115 var(--hue));
}
@media (prefers-color-scheme: dark) {
  :root {
    --page: oklch(15% 0.014 var(--hue));
    --surface: oklch(20% 0.016 var(--hue));
    --code: oklch(12% 0.012 var(--hue));
    --border: oklch(29% 0.020 var(--hue));
    --text: oklch(93% 0.010 var(--hue));
    --muted: oklch(68% 0.018 var(--hue));
    --link: oklch(76% 0.095 var(--hue));
    --tile-rim: oklch(100% 0 0 / 0.14);
  }
}
* { box-sizing: border-box; }
html { scroll-padding-top: 1rem; }
body {
  margin: 0; background: var(--page); color: var(--text);
  font: 1rem/1.55 -apple-system, BlinkMacSystemFont, "Segoe UI", Arial, sans-serif;
  --serif: Georgia, "Times New Roman", serif; --mono: ui-monospace, Menlo, Consolas, monospace;
  --gutter: clamp(1.3rem, 2.6vw, 2.5rem);
}
.frame { overflow: clip; }
main, footer { width: min(91%, 74rem); margin: auto; }
a { color: var(--link); text-underline-offset: .23rem; }
a:hover { color: var(--text); }
header, nav, .index, .index a, nav a { display: flex; align-items: center; }
header { flex-wrap: wrap; gap: .8rem; padding-block: 1rem; }
header .icon {
  flex: none; width: 2.35rem; height: auto; border-radius: 16%;
  box-shadow: 0 0 0 1px var(--tile-rim, transparent);
}
h1 { margin: 0; font: bold 2.65rem/1 var(--serif); letter-spacing: -.055em; }
.version { font: 600 .83rem var(--mono); text-decoration: none; }
.version:hover { text-decoration: underline; }
nav {
  flex-wrap: wrap; margin-left: auto; gap: clamp(1rem, 2.4vw, 2rem); font-weight: 570;
  font-size: .94rem;
}
nav .mobile-icon { display: none; }
nav a { gap: .42rem; text-decoration: none; color: var(--text); }
nav a:hover, .index a:hover { text-decoration: underline; }
.index {
  flex-wrap: wrap; gap: 1.8rem; padding: .9rem 0; border-bottom: 3px double var(--text);
  font: 600 .77rem/1.45 var(--mono); text-transform: uppercase; letter-spacing: .085em;
}
.index a { gap: .52rem; text-decoration: none; }
h2 {
  margin: 0 0 .9rem; font: normal clamp(1.75rem, 2.45vw, 2.15rem)/1.1 var(--serif);
  letter-spacing: -.035em;
}
h3 { font-size: .98rem; margin: 1em 0 .4em; }
p { margin: 0 0 .85rem; }
section > :last-child, details > :last-child { margin-bottom: 0; }
code, pre { font-family: var(--mono); overflow-wrap: anywhere; }
code { font-size: .91em; }
pre {
  margin: .55rem 0 1rem; font-size: .89rem; line-height: 1.6; padding: .74rem 1rem;
  background: var(--code); border-left: 3px solid var(--brand); white-space: pre-wrap;
}
pre code { font-size: inherit; user-select: all; }
.row {
  position: relative; display: grid; grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
  padding-block: 1.8rem; border-bottom: 1px solid var(--text);
}
.row > section { min-width: 0; padding-right: var(--gutter); }
.row > section + section { border-left: 1px solid var(--border); padding-right: 0; padding-left: var(--gutter); }
input[type=radio] { position: absolute; opacity: 0; pointer-events: none; }
label { cursor: pointer; }
input:focus-visible + label, a:focus-visible, summary:focus-visible {
  outline: 2px solid var(--link); outline-offset: 2px;
}
.methods { display: flex; flex-wrap: wrap; align-items: center; gap: .25rem; }
.methods label { font-size: .92rem; font-weight: 590; padding: .36rem .72rem; border-radius: .28rem; }
.methods label:hover { background: var(--code); }
.methods input:checked + label { color: var(--surface); background: var(--link); }
.choices { display: flex; flex-wrap: wrap; align-items: center; gap: .15rem 1.05rem; margin-bottom: .85rem; }
.choices label { font-size: .91rem; font-weight: 590; padding: .26rem .12rem; border-bottom: 2px solid transparent; }
.choices input:checked + label { color: var(--link); border-color: currentColor; }
.choices label:hover { color: var(--link); }
:is(.methods, .choices) > div { order: 1; width: 100%; }
.methods > div { margin-top: .5rem; }
.choices > div { margin-top: .7rem; }
.caption {
  display: block; color: var(--muted); font: 600 .73rem/1.4 var(--mono); letter-spacing: .09em;
  text-transform: uppercase;
}
.note { color: var(--muted); font-size: .88rem; }
details { margin: 1rem 0; }
summary { cursor: pointer; color: var(--link); font-size: .94rem; font-weight: 550; }
summary + p { margin-top: .8rem; }
@media screen {
  :is(.methods, .choices) input:not(:checked) + label + div { display: none; }
}
ul, ol { padding-left: 1.1rem; margin: 0; }
li { margin-bottom: .4rem; }
footer { padding: 1.5rem 0 2.5rem; font-size: .88rem; color: var(--muted); }
@media (max-width: 69rem) {
  .row { grid-template-columns: 1fr 1fr; }
}
@media (max-width: 57rem) {
  main, footer { width: min(90%, 42rem); }
  h1 { font-size: 2rem; }
  .row { display: block; padding: 0; }
  .row > section { padding: 1.55rem 0; }
  .row > section + section { border-left: none; border-top: 1px solid var(--border); padding: 1.55rem 0; }
  .index { gap: 1rem; font-size: .71rem; }
}
@media (max-width: 39rem) {
  header { gap: .45rem; padding-block: .6rem; }
  header .icon { width: 1.7rem; }
  h1 { font-size: 1.8rem; }
  .version { font-size: .7rem; }
  nav { margin-right: -12px; gap: 0; flex-wrap: nowrap; }
  nav a { justify-content: center; width: 44px; height: 44px; }
  nav a:hover { color: var(--link); }
  nav a span { display: none; }
  nav .mobile-icon, nav a svg { display: block; width: 20px; height: 20px; }
  .index { font-size: min(.67rem, 2.75vw); gap: .5rem; letter-spacing: 0; justify-content: space-between; }
  .index a { flex: none; }
  .index b { display: none; }
  .choices label { font-size: .86rem; }
  pre { font-size: .8rem; padding: .75rem .55rem; }
}
@media (max-width: 22rem) {
  header { gap: .32rem; }
  h1 { font-size: 1.55rem; }
  nav a { width: 42px; }
}
@media (forced-colors: active) {
  input:checked + label { text-decoration: underline; }
}
`;
