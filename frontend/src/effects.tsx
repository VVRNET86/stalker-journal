import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { native } from "./model";
export type Translate = (ru: string, en: string) => string;
const layers = [
  ["fog", "Дрейф тумана", "Drifting fog"],
  ["particles", "Пыль и частицы", "Dust and particles"],
  ["grain", "Зерно", "Film grain"],
  ["scanlines", "Развёртка", "Scanlines"],
  ["flicker", "Колебание подсветки", "Lamp fluctuation"],
  ["parallax", "Параллакс", "Parallax"],
  ["sound", "Звук находки", "Find sound"],
] as const;
type Layer = (typeof layers)[number][0];
type Level = "off" | "low" | "medium" | "high";
export type Effects = { level: Level; layers: Record<Layer, boolean> };
export function useEffects() {
  const [settings, write] = useState<Effects>(() => {
    const defaults: Effects = {
      level: "medium",
      layers: {
        fog: true,
        particles: true,
        grain: true,
        scanlines: true,
        flicker: false,
        parallax: false,
        sound: false,
      },
    };
    try {
      const raw = JSON.parse(localStorage.getItem("effects") ?? "null");
      if (raw && ["off", "low", "medium", "high"].includes(raw.level))
        return {
          level: raw.level,
          layers: { ...defaults.layers, ...raw.layers },
        };
    } catch {}
    return defaults;
  });
  const [reduced, setReduced] = useState(
    matchMedia("(prefers-reduced-motion: reduce)").matches,
  );
  const [focused, setFocused] = useState(
    !document.hidden && document.hasFocus(),
  );
  useEffect(() => {
    const mq = matchMedia("(prefers-reduced-motion: reduce)");
    const motion = () => setReduced(mq.matches);
    let disposed = false;
    let stop: (() => void) | undefined;
    const update = () => setFocused(!document.hidden && document.hasFocus());
    const events = [
      ["focus", window],
      ["blur", window],
      ["visibilitychange", document],
    ] as const;
    for (const [name, target] of events) target.addEventListener(name, update);
    if (native)
      void getCurrentWindow()
        .onFocusChanged(({ payload }) =>
          setFocused(payload && !document.hidden),
        )
        .then((off) => (disposed ? off() : (stop = off)))
        .catch(() => {});
    mq.addEventListener("change", motion);
    return () => {
      disposed = true;
      stop?.();
      mq.removeEventListener("change", motion);
      for (const [name, target] of events)
        target.removeEventListener(name, update);
    };
  }, []);
  const set = (s: Effects) => {
    write(s);
    localStorage.setItem("effects", JSON.stringify(s));
  };
  const effective =
    reduced && settings.level !== "off" ? "low" : settings.level;
  return { settings, set, effective, focused, reduced };
}
export function EffectOptions({
  value,
  set,
  t,
  reduced,
}: {
  value: Effects;
  set: (v: Effects) => void;
  t: Translate;
  reduced: boolean;
}) {
  return (
    <fieldset className="effects-options">
      <legend>{t("Эффекты терминала", "Terminal effects")}</legend>
      <label>
        {t("Качество", "Quality")}{" "}
        <select
          aria-label={t("Качество эффектов", "Effects quality")}
          value={value.level}
          onChange={(e) => set({ ...value, level: e.target.value as Level })}
        >
          <option value="off">{t("Выкл.", "Off")}</option>
          <option value="low">{t("Низкое", "Low")}</option>
          <option value="medium">{t("Среднее", "Medium")}</option>
          <option value="high">{t("Высокое", "High")}</option>
        </select>
      </label>
      {reduced && (
        <p>
          {t(
            "Системная настройка ограничивает движение.",
            "System preferences limit motion.",
          )}
        </p>
      )}
      <div className="switch-grid">
        {layers.map(([k, ru, en]) => (
          <label key={k}>
            <input
              type="checkbox"
              checked={value.layers[k]}
              disabled={k !== "sound" && value.level === "off"}
              onChange={(e) =>
                set({
                  ...value,
                  layers: { ...value.layers, [k]: e.target.checked },
                })
              }
            />
            {t(ru, en)}
          </label>
        ))}
      </div>
    </fieldset>
  );
}
export function Atmosphere({
  quality,
  layers,
  focused,
  reduced,
  radar,
}: {
  quality: Level;
  layers: Effects["layers"];
  focused: boolean;
  reduced: boolean;
  radar: boolean;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const el = ref.current,
      ctx = el?.getContext("2d");
    if (!el || !ctx || !layers.particles || quality === "off") return;
    const fps = { low: 6, medium: 10, high: 20 }[quality];
    const maxWidth = { low: 360, medium: 512, high: 800 }[quality];
    const count = { low: 12, medium: 26, high: 60 }[quality];
    const points = Array.from({ length: count }, (_, i) => ({
      x: (i * 0.618) % 1,
      y: (i * 0.397 + 0.18) % 1,
      r: 0.35 + (i % 4) * 0.22,
    }));
    const started = performance.now();
    let mouse = 0;
    const move = (e: PointerEvent) => {
      mouse = (e.clientX / innerWidth - 0.5) * 8;
    };
    const draw = () => {
      const clock = focused && !reduced ? performance.now() - started : 0;
      ctx.clearRect(0, 0, el.width, el.height);
      ctx.fillStyle = "rgba(197,225,157,.6)";
      for (const p of points) {
        const x = ((p.x + clock * 0.000006 * (1 + p.r)) % 1) * el.width + mouse;
        const y = ((p.y + clock * 0.000003) % 1) * el.height;
        ctx.fillRect(x, y, p.r, p.r);
      }
    };
    const resize = () => {
      const width = Math.min(maxWidth, el.clientWidth);
      const height = Math.max(
        1,
        Math.round((width * el.clientHeight) / Math.max(1, el.clientWidth)),
      );
      if (el.width !== width || el.height !== Math.min(height, 450)) {
        el.width = width;
        el.height = Math.min(height, 450);
      }
      draw();
    };
    const observer = new ResizeObserver(resize);
    observer.observe(el);
    resize();
    const moving = focused && !reduced;
    if (layers.parallax && moving)
      window.addEventListener("pointermove", move, { passive: true });
    const timer = moving ? setInterval(draw, 1000 / fps) : undefined;
    return () => {
      clearInterval(timer);
      observer.disconnect();
      window.removeEventListener("pointermove", move);
    };
  }, [quality, layers.particles, layers.parallax, focused, reduced]);
  if (quality === "off") return null;
  return (
    <div className="atmosphere" aria-hidden="true">
      {layers.fog && <div className="fog" />}
      {radar && <div className="radar" />}
      {layers.particles && <canvas ref={ref} />}
      {layers.grain && <div className="grain" />}
      {layers.flicker && <div className="lamp" />}
    </div>
  );
}
export async function beep() {
  const audio = new AudioContext();
  try {
    await audio.resume();
    const oscillator = audio.createOscillator(),
      gain = audio.createGain(),
      at = audio.currentTime;
    oscillator.type = "sine";
    oscillator.frequency.setValueAtTime(680, at);
    oscillator.frequency.linearRampToValueAtTime(930, at + 0.09);
    gain.gain.setValueAtTime(0.035, at);
    gain.gain.exponentialRampToValueAtTime(0.001, at + 0.14);
    oscillator.connect(gain).connect(audio.destination);
    oscillator.start(at);
    oscillator.stop(at + 0.15);
    oscillator.onended = () => void audio.close();
  } catch {
    void audio.close();
  }
}
