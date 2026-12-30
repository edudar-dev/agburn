// Pixel art kept as rows of letters, so that a sprite can be read and edited in the source.

/** One path per letter of `rows`, filled from `palette`. Dots and unlisted letters are clear. */
export function sprite(rows, palette) {
  return Object.entries(palette)
    .map(([letter, attributes]) => `<path ${attributes} d="${runs(rows, letter)}"/>`)
    .join("\n");
}

function runs(rows, letter) {
  const run = new RegExp(`${letter}+`, "g");
  return rows
    .flatMap((row, y) =>
      Array.from(
        row.matchAll(run),
        ({ 0: { length }, index }) => `M${index} ${y}h${length}v1h-${length}z`,
      ),
    )
    .join("");
}

/** A filled pixel circle around 0,0. */
export function disc(radius) {
  let path = "";
  for (let y = -radius; y < radius; y++) {
    const half = Math.round(Math.sqrt(radius ** 2 - (y + 0.5) ** 2));
    path += `M${-half} ${y}h${half * 2}v1h-${half * 2}z`;
  }
  return path;
}

/** The stepped skyline through `points`, as [x, y] corners from left to right. */
export function skyline(points, step) {
  const corners = [];
  for (let i = 1; i < points.length; i++) {
    const [x0, y0] = points[i - 1];
    const [x1, y1] = points[i];
    const rises = Math.max(1, Math.round(Math.abs(y1 - y0) / step));
    for (let rise = 0; rise < rises; rise++) {
      corners.push([
        Math.round(x0 + ((x1 - x0) * rise) / rises),
        Math.round(y0 + ((y1 - y0) * rise) / rises),
      ]);
    }
  }
  corners.push(points.at(-1));
  return corners;
}

/** Ground from a skyline down to `floor`. */
export function ground(corners, floor) {
  const [[startX, startY]] = corners;
  const top = corners
    .slice(1)
    .map(([x, y]) => `H${x}V${y}`)
    .join("");
  return `M${startX} ${startY}${top}V${floor}H${startX}z`;
}

/** A strip `depth` pixels deep that follows the skyline. */
export function turf(corners, depth) {
  return corners
    .slice(1)
    .map(([x], i) => `M${corners[i][0]} ${corners[i][1]}H${x}v${depth}H${corners[i][0]}z`)
    .join("");
}
