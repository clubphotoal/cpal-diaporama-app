// Photos fictives du mode démonstration (navigateur) : ciel dégradé + trois lignes de collines,
// générées en SVG puis encodées en data-URL. Mêmes palettes que le prototype.

export interface Palette {
  sky: [string, string];
  sun: string;
  far: string;
  mid: string;
  near: string;
}

export const PALETTES: Palette[] = [
  { sky: ["#f6c177", "#eb6f92"], sun: "#fff3c4", far: "#9d5c63", mid: "#6e3b4a", near: "#3a2230" },
  { sky: ["#9ccfd8", "#e8f1f5"], sun: "#ffffff", far: "#7aa2b8", mid: "#4f7a8f", near: "#2b4a5a" },
  { sky: ["#d9b45b", "#f6e3a1"], sun: "#fff7d6", far: "#b5651d", mid: "#8c3b13", near: "#4a1f0b" },
  { sky: ["#2c3e63", "#e29a6f"], sun: "#ffd8a8", far: "#51405f", mid: "#34294a", near: "#1a1530" },
  { sky: ["#a8d5a2", "#e9f5d8"], sun: "#fffbe0", far: "#5c9a5a", mid: "#357a43", near: "#1d4d2a" },
  { sky: ["#6b7a8f", "#c9ced6"], sun: "#f1f1f1", far: "#59606e", mid: "#3d4350", near: "#23262e" },
];

/** Générateur pseudo-aléatoire reproductible (mulberry32). */
export function rng(seed: number): () => number {
  let s = seed | 0;
  return () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function photoSvg(seed: number, palette: number, w: number, h: number): string {
  const r = rng(seed);
  const pal = PALETTES[palette % PALETTES.length];
  const ridge = (base: number, amp: number, n: number, fill: string): string => {
    let d = `M0 ${h} L0 ${(base * h).toFixed(1)}`;
    for (let i = 1; i <= n; i++) d += ` L${((w * i) / n).toFixed(1)} ${(h * (base - amp * r())).toFixed(1)}`;
    return `<path d="${d} L${w} ${h} Z" fill="${fill}"/>`;
  };
  const sun = `<circle cx="${(w * (0.2 + 0.6 * r())).toFixed(1)}" cy="${(h * 0.3).toFixed(1)}" r="${(h * 0.08).toFixed(1)}" fill="${pal.sun}"/>`;
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${pal.sky[0]}"/><stop offset="1" stop-color="${pal.sky[1]}"/></linearGradient></defs>` +
    `<rect width="${w}" height="${h}" fill="url(#g)"/>${sun}${ridge(0.7, 0.22, 7, pal.far)}${ridge(0.82, 0.18, 6, pal.mid)}${ridge(0.94, 0.1, 5, pal.near)}</svg>`
  );
}

export const svgDataUrl = (svg: string): string => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

const escapeXml = (s: string): string =>
  s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] as string);

/** Page titre fictive (fond blanc, texte foncé : D-33 ; fond noir, texte blanc : D-39), 16:9. */
export function titlePageSvg(title: string, author: string, subtitle: string, black = false): string {
  const [bg, ink, soft, faint] = black ? ["#000", "#fff", "#e6e6e6", "#d0d0d0"] : ["#fff", "#111", "#333", "#555"];
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1920 1080"><rect width="1920" height="1080" fill="${bg}"/>` +
    `<g font-family="sans-serif" text-anchor="middle" fill="${ink}">` +
    `<text x="960" y="500" font-size="120" font-weight="600">${escapeXml(title)}</text>` +
    `<rect x="860" y="540" width="200" height="8" fill="${ink}"/>` +
    `<text x="960" y="640" font-size="64" fill="${soft}">${escapeXml(author)}</text>` +
    (subtitle ? `<text x="960" y="720" font-size="50" fill="${faint}">${escapeXml(subtitle)}</text>` : "") +
    `</g></svg>`
  );
}

/** Page de fin fictive : texte centré (3 lignes au plus), puis, après un filet, « Musique : … ». */
export function endPageSvg(text: string, credit: string, black = false): string {
  const [bg, ink, soft, rule] = black ? ["#000", "#fff", "#d0d0d0", "#e6e6e6"] : ["#fff", "#111", "#555", "#111"];
  const lines = text
    .split("\n")
    .map((l) => l.trim())
    .filter(Boolean)
    .slice(0, 3);
  const size = 88;
  const block = lines.length * size * 1.25 + (credit ? (lines.length ? 120 : 40) : 0);
  let y = 540 - block / 2 + size;
  let body = "";
  for (const l of lines) {
    body += `<text x="960" y="${y.toFixed(0)}" font-size="${size}" font-weight="600" fill="${ink}">${escapeXml(l)}</text>`;
    y += size * 1.25;
  }
  if (credit) {
    if (lines.length) {
      body += `<rect x="860" y="${(y - size * 0.4).toFixed(0)}" width="200" height="8" fill="${rule}"/>`;
      y += 70;
    }
    body += `<text x="960" y="${y.toFixed(0)}" font-size="46" fill="${soft}">Musique : ${escapeXml(credit)}</text>`;
  }
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1920 1080"><rect width="1920" height="1080" fill="${bg}"/>` +
    `<g font-family="sans-serif" text-anchor="middle">${body}</g></svg>`
  );
}
