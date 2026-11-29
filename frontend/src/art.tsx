import { useEffect, useRef } from "react";
// Original procedural mineral studies. Deterministic geometry is bundled locally.
export function Mineral({
  index,
  hidden = false,
}: {
  index: number;
  hidden?: boolean;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const c = ref.current;
    if (!c) return;
    const g = c.getContext("2d");
    if (!g) return;
    const w = 440,
      h = 190;
    c.width = w;
    c.height = h;
    g.clearRect(0, 0, w, h);
    let seed = 1831 + index * 691;
    const rand = () => {
      seed = (seed * 1664525 + 1013904223) >>> 0;
      return seed / 4294967296;
    };
    const hue = [33, 157, 201, 270, 52, 27][index % 6];
    const center = 218;
    const halo = g.createRadialGradient(center, 95, 3, center, 95, 110);
    halo.addColorStop(0, hidden ? "#45534b33" : `hsla(${hue},55%,44%,.23)`);
    halo.addColorStop(1, "#0000");
    g.fillStyle = halo;
    g.fillRect(0, 0, w, h);
    const poly = (pts: number[][], color: string) => {
      g.fillStyle = color;
      g.beginPath();
      pts.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
      g.closePath();
      g.fill();
      g.strokeStyle = hidden ? "#637268" : `hsla(${hue},60%,85%,.28)`;
      g.lineWidth = 0.8;
      g.stroke();
    };
    const col = (v: number) =>
      hidden ? "#35413b" : `hsl(${hue + v / 9},${42 + v / 4}%,${v}%)`;
    if (index % 3 === 0) {
      for (let i = 0; i < 12; i++) {
        const x = center + (rand() - 0.5) * 92,
          y = 127 + rand() * 13,
          dx = (x - center) * 0.5 + (rand() - 0.5) * 26,
          dy = 32 + rand() * 66,
          s = 7 + rand() * 11;
        const tip = [x + dx, y - dy],
          l = [x - s + dx * 0.8, y - dy + 12],
          r = [x + s + dx * 0.8, y - dy + 15],
          m = [x + dx * 0.8, y - dy + 23];
        poly([tip, l, m], col(70));
        poly([tip, m, r], col(80));
        poly([l, m, [x, y], [x - s, y - 4]], col(44));
        poly([m, r, [x + s, y - 7], [x, y]], col(27));
      }
    } else if (index % 3 === 1) {
      for (let layer = 0; layer < 9; layer++) {
        const cy = 53 + layer * 7,
          rx = 25 + Math.sin(layer * 0.4) * 27;
        let prev: number[][] = [];
        for (let j = 0; j <= 12; j++) {
          const a = (j * Math.PI) / 6;
          const top = [
              center + Math.cos(a) * rx + layer - 4,
              cy + Math.sin(a) * 16,
            ],
            bot = [top[0] - 5, top[1] + 9];
          if (prev.length)
            poly(
              [prev[0], top, bot, prev[1]],
              col(24 + ((j + layer * 3) % 8) * 5),
            );
          prev = [top, bot];
        }
      }
    } else {
      for (let strand = 0; strand < 6; strand++) {
        let last: number[] = [];
        for (let i = 0; i < 34; i++) {
          const a = i * 0.21 + strand * 0.72;
          const pt = [
            center + Math.sin(a) * 40 + i * 0.8 - 14,
            45 + i * 2.9 + Math.cos(a) * 10,
          ];
          if (last.length)
            poly(
              [[last[0] - 3, last[1]], last, [pt[0] + 5, pt[1]], pt],
              col(35 + Math.cos(a) * 17 + strand * 4),
            );
          last = pt;
        }
      }
    }
  }, [index, hidden]);
  return <canvas ref={ref} aria-hidden="true" />;
}
