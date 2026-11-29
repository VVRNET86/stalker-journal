import { invoke, isTauri } from "@tauri-apps/api/core";
import snapshots from "../../data/simulation/1.json";
import second from "../../data/simulation/2.json";
import third from "../../data/simulation/3.json";
import fourth from "../../data/simulation/4.json";
import fifth from "../../data/simulation/5.json";

export const native = isTauri();
export type Report = {
  kind: string;
  error?: string;
  details?: {
    decoded_size: number;
    marker: number;
    sections: string[];
    identifiers: string[];
  };
  header?: { version: number; engine: number[] | null; class: string | null };
};
export type Find = {
  id: string;
  first: number;
  file: string;
  context: string;
  current: string | null;
};
export type Screen = {
  source: {
    demo: boolean;
    folder: string;
    status: string;
    reports: Record<string, Report>;
  };
  journal: { run: string; runs: string[]; saves: number; finds: Find[] };
};
export async function load(run: string): Promise<Screen> {
  if (native) return invoke("screen", { run });
  const files = [snapshots, second, third, fourth];
  if (localStorage.getItem("demo-next")) files.push(fifth);
  const runs = [...new Set(files.map((f) => f.playthrough))];
  if (!runs.includes(run)) run = runs[0];
  const finds = new Map<string, Find>();
  let saves = 0;
  files.forEach((f, i) => {
    if (f.playthrough !== run) return;
    saves++;
    for (const v of finds.values()) v.current = null;
    f.items.forEach((item) => {
      const known = finds.get(item.id);
      if (known) known.current = item.context;
      else
        finds.set(item.id, {
          id: item.id,
          first: (1780000000 + i * 1800) * 1000,
          file: "demo-" + (i + 1) + ".sav",
          context: item.context,
          current: item.context,
        });
    });
  });
  return {
    source: { demo: true, folder: "simulation", status: "ready", reports: {} },
    journal: { run, runs, saves, finds: [...finds.values()].reverse() },
  };
}
export async function advance() {
  if (native) await invoke("simulate");
  else localStorage.setItem("demo-next", "1");
}
