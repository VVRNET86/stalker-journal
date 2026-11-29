import React, { useEffect, useState, useCallback } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import catalog from "../../data/simulation/catalog.json";
import realCatalog from "../../data/artifacts.json";
import { load, advance, native, type Screen } from "./model";
import { Mineral } from "./art";
import "./style.css";

const tabs = [
  ["Артефакты", "Artifacts"],
  ["Достижения", "Achievements"],
  ["Журнал", "Journal"],
  ["Статистика", "Statistics"],
  ["Настройки", "Settings"],
];
const icons = ["◇", "✧", "≡", "▥", "⚙"];
function App() {
  const [lang, L] = useState(localStorage.getItem("lang") === "en" ? 1 : 0),
    t = (ru: string, en: string) => (lang ? en : ru);
  const [tab, T] = useState(0),
    [state, S] = useState<Screen | null>(null),
    [run, R] = useState("Alpha"),
    [search, Q] = useState(""),
    [filter, F] = useState("all"),
    [msg, M] = useState(""),
    [pulse, P] = useState(false);
  const [spoiler, H] = useState(localStorage.getItem("hide") !== "false"),
    [fx, X] = useState(localStorage.getItem("fx") !== "false"),
    [paths, A] = useState<string[]>([]),
    [busy, B] = useState(false);
  const refresh = useCallback(async () => {
    S(await load(run));
  }, [run]);
  useEffect(() => {
    let live = true;
    let off: (() => void) | undefined;
    let timer: ReturnType<typeof setTimeout>;
    const sync = async () => {
      try {
        const s = await load(run);
        if (live) S(s);
      } catch (e) {
        if (live) M(String(e));
      }
    };
    if (native)
      listen("journal-updated", () => {
        void sync();
        P(true);
        clearTimeout(timer);
        timer = setTimeout(() => P(false), 1800);
      })
        .then((stop) => {
          if (live) {
            off = stop;
            void sync();
          } else stop();
        })
        .catch((e) => M(String(e)));
    void sync();
    return () => {
      live = false;
      off?.();
      clearTimeout(timer);
    };
  }, [run]);
  useEffect(() => {
    document.documentElement.lang = lang ? "en" : "ru";
    localStorage.setItem("lang", lang ? "en" : "ru");
  }, [lang]);
  useEffect(() => {
    if (tab === 4 && native)
      invoke<string[]>("candidates")
        .then(A)
        .catch((e) => M(String(e)));
  }, [tab]);
  const act = async (fn: () => Promise<unknown>) => {
    B(true);
    M("");
    try {
      await fn();
      await refresh();
    } catch (e) {
      M(String(e));
    } finally {
      B(false);
    }
  };
  const demo = state?.source.demo ?? true,
    j = state?.journal,
    finds = demo ? (j?.finds ?? []) : [],
    reports = Object.entries(state?.source.reports ?? {});
  const ids = new Set(reports.flatMap(([, r]) => r.details?.identifiers ?? []));
  const percent = Math.round((100 * finds.length) / catalog.length),
    carried = finds.filter((f) =>
      ["inventory", "equipped"].includes(f.current ?? ""),
    ).length;
  const cats: Record<string, string> = {
    thermal: t("Термический", "Thermal"),
    gravity: t("Гравитационный", "Gravitational"),
    electric: t("Электрический", "Electrical"),
    chemical: t("Химический", "Chemical"),
  };
  const context = (s: string | null) =>
    ({
      inventory: t("В инвентаре", "In inventory"),
      equipped: t("Экипирован", "Equipped"),
      stash: t("В тайнике", "In stash"),
    })[s ?? ""] ?? t("Найден ранее", "Found earlier");
  const name = (id: string) => {
    const a = catalog.find((x) => x.id === id);
    return a ? (lang ? a.en : a.ru) : id;
  };
  const time = (ms: number) =>
    new Intl.DateTimeFormat(lang ? "en-GB" : "ru-RU", {
      dateStyle: "short",
      timeStyle: "short",
    }).format(ms);
  const next = (
    <button
      disabled={
        busy ||
        finds.some((x) => x.id === "sim-05") ||
        !!state?.source.reports["demo-5.sav"]
      }
      onClick={() =>
        void act(async () => {
          await advance();
          M(t("Демоснимок добавлен", "Demo save added"));
        })
      }
    >
      {t("Добавить демоснимок", "Add demo save")}
    </button>
  );
  const choose = (mode: string, index?: number) =>
    act(async () => {
      await invoke("select_source", { mode, index });
      F("all");
      Q("");
    });
  const out = (format: string) =>
    act(async () => {
      if (native) {
        const path = await invoke<string>("export_journal", { run, format });
        M(t("Файл сохранён", "File saved") + " · " + path);
        return;
      }
      const content =
        format === "json"
          ? JSON.stringify({ mode: "simulation", journal: j }, null, 2)
          : "id,first_seen_ms,save,context,current\r\n" +
            finds
              .map((f) =>
                [f.id, f.first, f.file, f.context, f.current].join(","),
              )
              .join("\r\n");
      const a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([content]));
      a.download = "journal." + format;
      a.click();
      setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    });
  const filtered = catalog.filter((a) => {
    const f = finds.find((x) => x.id === a.id);
    const text = !f && spoiler ? "???" : name(a.id);
    return (
      text.toLowerCase().includes(search.toLowerCase()) &&
      (filter === "all" ||
        (filter === "found" && !!f) ||
        (filter === "missing" && !f) ||
        (filter === "bag" &&
          !!f &&
          ["inventory", "equipped"].includes(f.current ?? "")))
    );
  });
  const liveStatus = state?.source.status ?? "scanning";
  return (
    <div className={"app " + (fx ? "fx" : "")}>
      <aside>
        <div className="brand">
          <i>⌖</i>
          <div>
            STALKER<strong>JOURNAL</strong>
          </div>
        </div>
        <div className="railtext">
          {t("ПОЛЕВОЙ ТЕРМИНАЛ", "FIELD TERMINAL")}
        </div>
        <nav aria-label={t("Разделы", "Sections")}>
          {tabs.map((x, i) => (
            <button
              key={i}
              aria-current={tab === i ? "page" : undefined}
              onClick={() => {
                T(i);
                M("");
              }}
            >
              <b>{icons[i]}</b>
              {x[lang]}
            </button>
          ))}
        </nav>
        <div className="railfoot">
          <div className="signal">▂ ▃ ▅ ▆</div>PDA · SJ–02
        </div>
      </aside>
      <main>
        <header>
          <span>
            {t("ПДА", "PDA")} <em>/</em> {tabs[tab][lang]}
          </span>
          <label className="language">
            <select
              aria-label="Language / Язык"
              value={lang}
              onChange={(e) => L(+e.target.value)}
            >
              <option value={0}>RU</option>
              <option value={1}>EN</option>
            </select>
          </label>
        </header>
        <div className="page">
          <div className="eyebrow">
            <span className={"light " + (pulse ? "pulse" : "")} />
            {demo
              ? t("ДЕМОСИГНАЛ", "DEMO SIGNAL")
              : t("ИГРОВЫЕ ФАЙЛЫ", "GAME SAVES")}{" "}
            <span> / </span>{" "}
            {liveStatus === "ready"
              ? t("НА СВЯЗИ", "ONLINE")
              : liveStatus === "scanning"
                ? t("СКАНИРОВАНИЕ", "SCANNING")
                : liveStatus === "polling"
                  ? t("ПЕРИОДИЧЕСКАЯ ПРОВЕРКА", "POLLING")
                  : t("ОШИБКА ЧТЕНИЯ", "READ ERROR")}
          </div>
          <div className="heading">
            <h1>{tabs[tab][lang]}</h1>
            {demo && j && j.runs.length > 0 && (
              <select
                aria-label={t("Прохождение", "Playthrough")}
                value={j.run}
                onChange={(e) => R(e.target.value)}
              >
                {j.runs.map((r) => (
                  <option key={r} value={r}>
                    {t("Прохождение", "Playthrough")} · {r}
                  </option>
                ))}
              </select>
            )}
          </div>
          {msg && (
            <p className="notice" role="status">
              {msg}
            </p>
          )}
          {liveStatus &&
            !["ready", "scanning", "polling"].includes(liveStatus) && (
              <p role="alert">{liveStatus}</p>
            )}
          {tab === 0 && (
            <>
              <section className="meter">
                <div>
                  <p>
                    {demo
                      ? t("ОБНАРУЖЕНО АРТЕФАКТОВ", "ARTIFACTS DISCOVERED")
                      : t("ИДЕНТИФИКАТОРЫ В ФАЙЛАХ", "IDENTIFIERS IN SAVES")}
                  </p>
                  <div className="num">
                    {demo ? String(finds.length).padStart(2, "0") : ids.size}
                    {demo && (
                      <small>
                        {" "}
                        / {String(catalog.length).padStart(2, "0")}
                      </small>
                    )}
                  </div>
                </div>
                <div className="gauge">
                  <div>
                    {demo
                      ? t("Прогресс коллекции", "Collection progress")
                      : t("Владение предметами", "Item ownership")}{" "}
                    <strong>
                      {demo ? percent + "%" : t("Нет данных", "Unknown")}
                    </strong>
                  </div>
                  <div className="ticks" aria-hidden="true">
                    {Array.from({ length: 30 }, (_, i) => (
                      <i
                        key={i}
                        className={demo && i < percent * 0.3 ? "on" : ""}
                      />
                    ))}
                  </div>
                </div>
              </section>
              {demo ? (
                <>
                  <div className="tools">
                    <label className="search">
                      ⌕{" "}
                      <input
                        aria-label={t("Поиск", "Search")}
                        placeholder={t("Поиск артефакта…", "Search artifacts…")}
                        value={search}
                        onChange={(e) => Q(e.target.value)}
                      />
                    </label>
                    <select
                      aria-label={t("Статус", "Status")}
                      value={filter}
                      onChange={(e) => F(e.target.value)}
                    >
                      {[
                        ["all", "Все статусы", "All statuses"],
                        ["found", "Найден", "Found"],
                        ["missing", "Не найден", "Missing"],
                        ["bag", "При себе", "Carried"],
                      ].map((x) => (
                        <option key={x[0]} value={x[0]}>
                          {x[lang + 1]}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div className="cards">
                    {filtered.map((a) => {
                      const f = finds.find((x) => x.id === a.id),
                        hidden = !f && spoiler,
                        i = catalog.indexOf(a);
                      return (
                        <article
                          className={"card " + (!f ? "unknown" : "")}
                          key={a.id}
                        >
                          <div className="specimen">
                            <div className="artno">
                              {hidden ? "— —" : a.id.toUpperCase()}
                            </div>
                            <Mineral index={i} hidden={hidden} />
                          </div>
                          <div className="caption">
                            <small>
                              {hidden
                                ? "—"
                                : cats[a.category] +
                                  " · " +
                                  t("Ранг", "Rank") +
                                  " " +
                                  a.rank}
                            </small>
                            <h2>{hidden ? "???" : name(a.id)}</h2>
                            <span className="status">
                              {f ? "●" : "○"}{" "}
                              {f
                                ? context(f.current)
                                : t("Не найден", "Undiscovered")}
                            </span>
                          </div>
                        </article>
                      );
                    })}
                  </div>
                  {!filtered.length && (
                    <p>{t("Совпадений нет", "No matches")}</p>
                  )}
                </>
              ) : (
                <>
                  <p>
                    {t(
                      "Имена встречаются в файлах. Владение, ранг и место находки пока неизвестны.",
                      "These names occur in save data. Ownership, rank and discovery location are unknown.",
                    )}
                  </p>
                  <input
                    aria-label={t("Поиск по ID", "Search IDs")}
                    placeholder={t("Поиск по ID", "Search IDs")}
                    value={search}
                    onChange={(e) => Q(e.target.value)}
                  />
                  <div className="ids">
                    {[...ids]
                      .sort()
                      .filter((id) =>
                        id.toLowerCase().includes(search.toLowerCase()),
                      )
                      .map((id) => (
                        <div key={id}>{id}</div>
                      ))}
                  </div>
                  {!ids.size && (
                    <p>{t("Нет подтверждённых данных", "No verified data")}</p>
                  )}
                </>
              )}
            </>
          )}
          {tab === 1 && (
            <section className="panel">
              {demo && (
                <>
                  <h2>{t("Первая находка", "First find")}</h2>
                  <p>
                    {t("Цель деможурнала", "Demo journal goal")} ·{" "}
                    {Math.min(1, finds.length)} / 1
                  </p>
                  <h2>{t("Коллекционер", "Collector")}</h2>
                  <p>
                    {t("Цель деможурнала", "Demo journal goal")} ·{" "}
                    {finds.length} / {catalog.length}
                  </p>
                </>
              )}
              <h2>{t("Достижения игры", "Game achievements")}</h2>
              <p>
                {t(
                  "По этому сохранению определить нельзя. Проверьте список достижений на игровой платформе.",
                  "Cannot determine from this save. Check the achievements list on your game platform.",
                )}
              </p>
            </section>
          )}
          {tab === 2 && (
            <section className="panel">
              {demo ? (
                <>
                  <div className="row">
                    <h2>{t("Первые находки", "First sightings")}</h2>
                    {next}
                  </div>
                  {finds.map((f) => (
                    <div className="log" key={f.id}>
                      <time>{time(f.first)}</time>
                      <b>{name(f.id)}</b>
                      <small>
                        {f.file} · {context(f.context)}
                      </small>
                    </div>
                  ))}
                </>
              ) : (
                <>
                  <h2>{t("Проверка файлов", "File inspection")}</h2>
                  {reports.length === 0 && (
                    <p>
                      {t(
                        "В этой папке пока нет прочитанных файлов.",
                        "No files read in this folder yet.",
                      )}
                    </p>
                  )}
                  {reports.map(([f, r]) => (
                    <details key={f}>
                      <summary>
                        {f} ·{" "}
                        {r.kind === "kraken"
                          ? "Kraken"
                          : r.kind === "gvas"
                            ? "GVAS"
                            : t("Частичный разбор", "Partial inspection")}
                      </summary>
                      {r.details && (
                        <p>
                          {t("Распаковано байт", "Decoded bytes")} ·{" "}
                          {r.details.decoded_size.toLocaleString()}
                          <br />
                          {t("Модели", "Models")} · {r.details.sections.length}
                          <br />
                          {t(
                            "Идентификаторы предметов",
                            "Item identifiers",
                          )} · {r.details.identifiers.length}
                        </p>
                      )}
                      <pre>{JSON.stringify(r, null, 2)}</pre>
                    </details>
                  ))}
                </>
              )}
            </section>
          )}
          {tab === 3 && (
            <section className="panel">
              <dl>
                {(demo
                  ? [
                      [t("Снимки прохождения", "Run snapshots"), j?.saves],
                      [t("Уникальные находки", "Distinct finds"), finds.length],
                      [t("При себе", "Carried"), carried],
                      [
                        t("В тайнике", "In stash"),
                        finds.filter((f) => f.current === "stash").length,
                      ],
                    ]
                  : [
                      [t("Файлы в папке", "Files in folder"), reports.length],
                      [t("Наблюдаемые ID", "Observed IDs"), ids.size],
                      [
                        t(
                          "ID в справочнике образца",
                          "IDs in reference sample",
                        ),
                        realCatalog.length,
                      ],
                    ]
                ).map(([k, v]) => (
                  <div key={k}>
                    <dt>{k}</dt>
                    <dd>{v}</dd>
                  </div>
                ))}
              </dl>
            </section>
          )}
          {tab === 4 && (
            <section className="panel">
              <h2>{t("Источник сохранений", "Save source")}</h2>
              <p className="path">{state?.source.folder}</p>
              <div className="actions">
                {native ? (
                  <>
                    <button
                      disabled={busy}
                      onClick={() => void choose("manual")}
                    >
                      {t("Выбрать папку", "Choose folder")}
                    </button>
                    <button disabled={busy} onClick={() => void choose("demo")}>
                      {t("Деморежим", "Simulation")}
                    </button>
                    {paths.map((p, i) => (
                      <button
                        key={p}
                        disabled={busy}
                        onClick={() => void choose("auto", i)}
                      >
                        {p}
                      </button>
                    ))}
                  </>
                ) : (
                  <p>
                    {t(
                      "В браузере доступна демонстрация. Для подключения папки используйте приложение Windows.",
                      "Browser demo. Open the Windows app to connect a save folder.",
                    )}
                  </p>
                )}
                {demo && next}
              </div>
              <h2>{t("Экран", "Display")}</h2>
              <label>
                <input
                  type="checkbox"
                  checked={spoiler}
                  onChange={(e) => {
                    H(e.target.checked);
                    localStorage.setItem("hide", String(e.target.checked));
                  }}
                />
                {t(
                  "Скрывать неизвестные артефакты",
                  "Hide undiscovered artifacts",
                )}
              </label>
              <label>
                <input
                  type="checkbox"
                  checked={fx}
                  onChange={(e) => {
                    X(e.target.checked);
                    localStorage.setItem("fx", String(e.target.checked));
                  }}
                />
                {t("Зерно и строки развёртки", "Grain and scanlines")}
              </label>
              <h2>{t("Экспорт журнала", "Export journal")}</h2>
              <div className="actions">
                {["json", "csv", ...(native ? ["backup"] : [])].map((f) => (
                  <button disabled={busy} key={f} onClick={() => void out(f)}>
                    {f === "backup"
                      ? t("Резервная копия SQLite", "SQLite backup")
                      : f.toUpperCase()}
                  </button>
                ))}
              </div>
              <h2>{t("О проекте", "About")}</h2>
              <p>
                Stalker Journal 0.1 · unofficial fan project, not affiliated
                with GSC Game World
              </p>
              <small>DejaVu Sans Mono · Bitstream Vera / DejaVu</small>
            </section>
          )}
        </div>
      </main>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
