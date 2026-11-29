import { useEffect, useRef, useState, type ReactNode } from "react";
import { Mineral } from "./art";
const shapes = [
  "M12 2 21 10 17 21H7L3 10Z M3 10h18 M7 21l5-19 5 19",
  "M12 2l2 6 6 .5-4.5 4 1.5 6-5-3-5 3 1.5-6L4 8.5 6-.5h4z",
  "M5 3h12l2 3v15H5z M8 8h8 M8 12h8 M8 16h6",
  "M3 20h18 M6 17v-5 M12 17V4 M18 17V8",
  "M3 6h18 M3 12h18 M3 18h18 M8 3v6 M16 9v6 M10 15v6",
];
export function Symbol({ index }: { index: number }) {
  return (
    <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
      <path
        d={shapes[index]}
        stroke="currentColor"
        strokeWidth="1.4"
        fill="none"
        strokeLinejoin="round"
      />
    </svg>
  );
}
export function Counter({
  value,
  pad,
  animate,
}: {
  value: number;
  pad: boolean;
  animate: boolean;
}) {
  const [display, setDisplay] = useState(value);
  const current = useRef(value);
  useEffect(() => {
    if (!animate) {
      current.current = value;
      setDisplay(value);
      return;
    }
    const previous = current.current;
    if (previous === value) return;
    let request = 0;
    const start = performance.now();
    const draw = (now: number) => {
      const p = Math.min(1, (now - start) / 330);
      current.current = Math.round(
        previous + (value - previous) * (1 - (1 - p) ** 3),
      );
      setDisplay(current.current);
      if (p < 1) request = requestAnimationFrame(draw);
    };
    request = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(request);
  }, [value, animate]);
  return (
    <span aria-label={String(value)}>
      {String(display).padStart(pad ? 2 : 1, "0")}
    </span>
  );
}
export function Gauge({ percent }: { percent: number | null }) {
  const angle = percent === null ? -100 : -90 + percent * 1.8;
  return (
    <svg className="needle-gauge" viewBox="0 0 200 112" aria-hidden="true">
      <path d="M18 94a82 82 0 0 1 164 0" className="arc" />
      {Array.from({ length: 17 }, (_, i) => (
        <line
          key={i}
          x1="100"
          y1={i % 4 === 0 ? 22 : 25}
          x2="100"
          y2="15"
          transform={`rotate(${i * 11.25 - 90} 100 94)`}
        />
      ))}
      <g transform={`rotate(${angle} 100 94)`} className="needle">
        <path d="M98 95l2-63 2 63z" />
        <circle cx="100" cy="94" r="5" />
      </g>
      <text x="100" y="111" textAnchor="middle">
        0 ━━━━━ 100
      </text>
    </svg>
  );
}
type CardSpec = {
  title: string;
  descriptor: string;
  status: string;
  index: number;
  hidden: boolean;
  url?: string;
};
export function Picture({ item }: { item: CardSpec }) {
  const [failed, setFailed] = useState<string>();
  const url = item.hidden ? undefined : item.url;
  return url && url !== failed ? (
    <img
      alt=""
      src={url}
      onError={() => setFailed(url)}
      decoding="async"
      loading="lazy"
    />
  ) : (
    <Mineral index={item.index} hidden={item.hidden} />
  );
}
export function RecordCard({
  item,
  onOpen,
}: {
  item: CardSpec;
  onOpen: () => void;
}) {
  return (
    <article className={`card ${item.hidden ? "unknown" : ""}`}>
      <button className="card-open" onClick={onOpen} title={item.title}>
        <div className="specimen">
          <div className="artno">{item.hidden ? "···" : item.descriptor}</div>
          <Picture item={item} />
        </div>
        <div className="caption">
          <h2>{item.title}</h2>
          <span className="status">{item.status}</span>
        </div>
      </button>
    </article>
  );
}
export function RecordDialog({
  item,
  close,
  label,
  children,
}: {
  item: CardSpec;
  close: () => void;
  label: string;
  children?: ReactNode;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = dialog.current;
    d?.showModal();
    return () => d?.close();
  }, []);
  return (
    <dialog
      ref={dialog}
      onClose={close}
      aria-labelledby="record-title"
      onClick={(e) => {
        if (e.target === e.currentTarget) close();
      }}
    >
      <section className="panel record-modal">
        <div className="row">
          <h2 id="record-title">{item.title}</h2>
          <button onClick={close}>{label}</button>
        </div>
        <div className="specimen scan-reveal">
          <Picture item={item} />
        </div>
        <p>{item.status}</p>
        {children}
      </section>
    </dialog>
  );
}
export type { CardSpec };
