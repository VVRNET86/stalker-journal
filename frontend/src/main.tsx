import React, { useEffect, useState, useCallback, useRef } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import catalog from "../../data/simulation/catalog.json";
import realCatalog from "../../data/artifacts.json";
import { load, advance, native, type Screen } from "./model";
import { Atmosphere, EffectOptions, useEffects, beep } from "./effects";
import {
  Symbol,
  RecordCard,
  RecordDialog,
  Gauge,
  Counter,
  type CardSpec,
} from "./ui";
import { useAssets, AssetPanel, UpdatePanel } from "./assets";
import "./style.css";
import "./pda.css";

const tabs = [
  ["Артефакты", "Artifacts"],
  ["Достижения", "Achievements"],
  ["Журнал", "Journal"],
  ["Статистика", "Statistics"],
  ["Настройки", "Settings"],
];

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
  const fx = useEffects();
  const [selected, select] = useState<CardSpec>();
  const [limit, setLimit] = useState(12);
  const [toast, showToast] = useState("");
  const previous = useRef<{ run: string; ids: Set<string> } | undefined>(
    undefined,
  );
  const liveStatus = state?.source.status ?? "scanning";
  const observed = [...ids].sort();
  const gameEntries = observed.filter((id) =>
    spoiler
      ? !search || "???".includes(search)
      : id.toLowerCase().includes(search.toLowerCase()),
  );
  const visible = gameEntries.slice(0, limit);
  const assets = useAssets(
    spoiler ? [] : visible,
    !demo && tab === 0 && !spoiler,
  );
  useEffect(() => {
    if (!state || !state.source.demo || !state.journal.run) {
      previous.current = undefined;
      return;
    }
    const j = state.journal;
    const old = previous.current;
    previous.current = { run: j.run, ids: new Set(j.finds.map((f) => f.id)) };
    if (!old || old.run !== j.run || old.ids.size === 0) return;
    const fresh = j.finds.find((f) => !old.ids.has(f.id));
    if (!fresh) return;
    const entry = catalog.find((a) => a.id === fresh.id);
    showToast(
      (lang ? "Artifact found · " : "Новый артефакт · ") +
        (entry ? (lang ? entry.en : entry.ru) : fresh.id),
    );
    if (fx.focused && fx.settings.layers.sound) void beep().catch(() => {});
  }, [state, lang, fx.focused, fx.settings.layers.sound]);
  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(() => showToast(""), 6000);
    return () => clearTimeout(timer);
  }, [toast]);
  return (
    <div
      className={`app quality-${fx.effective} ${fx.focused ? "" : "paused"} ${fx.reduced ? "reduced" : ""} ${fx.settings.layers.scanlines && fx.effective !== "off" ? "scan-lines" : ""}`}
    >
      <Atmosphere
        quality={fx.effective}
        layers={fx.settings.layers}
        focused={fx.focused}
        reduced={fx.reduced}
        radar={tab === 2}
      />
      {toast && (
        <div className="find-toast" role="status">
          <Symbol index={0} />
          {toast}
          <button
            aria-label={t("Закрыть уведомление", "Dismiss notification")}
            onClick={() => showToast("")}
          >
            ×
          </button>
        </div>
      )}
      {selected && (
        <RecordDialog
          item={selected}
          label={t("Закрыть", "Close")}
          close={() => select(undefined)}
        >
          {selected.hidden && (
            <p>
              {t(
                "Отключите защиту от спойлеров, чтобы увидеть сведения.",
                "Turn off spoiler protection to see the details.",
              )}
            </p>
          )}
        </RecordDialog>
      )}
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
                window.scrollTo(0, 0);
                M("");
              }}
            >
              <Symbol index={i} />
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
        <div className="page" key={tab}>
          <div className="eyebrow">
            <span className={"light " + (pulse ? "signal-breath" : "")} />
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
          {!state && (
            <div className="panel skeleton" role="status">
              {t("Чтение журнала…", "Reading journal…")}
            </div>
          )}
          {state && tab === 0 && (
            <>
              <section className="meter">
                <div>
                  <p>
                    {demo
                      ? t("ОБНАРУЖЕНО АРТЕФАКТОВ", "ARTIFACTS DISCOVERED")
                      : t("ИДЕНТИФИКАТОРЫ В ФАЙЛАХ", "IDENTIFIERS IN SAVES")}
                  </p>
                  <div className="num">
                    <Counter
                      value={demo ? finds.length : ids.size}
                      pad={demo}
                      animate={
                        fx.focused && !fx.reduced && fx.effective !== "off"
                      }
                    />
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
                  <Gauge percent={demo ? percent : null} />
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
                      const item = {
                        title: hidden ? "???" : name(a.id),
                        descriptor: hidden
                          ? ""
                          : cats[a.category] +
                            " · " +
                            t("Ранг", "Rank") +
                            " " +
                            a.rank,
                        status: f
                          ? context(f.current)
                          : t("Не найден", "Undiscovered"),
                        index: i,
                        hidden,
                      };
                      return (
                        <RecordCard
                          key={a.id}
                          item={item}
                          onOpen={() => select(item)}
                        />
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
                  <div className="tools">
                    <label className="search">
                      <input
                        aria-label={t("Поиск по ID", "Search IDs")}
                        placeholder={
                          spoiler
                            ? t(
                                "Поиск скрытых записей",
                                "Search hidden records",
                              )
                            : t("Поиск по ID", "Search IDs")
                        }
                        value={search}
                        onChange={(e) => {
                          Q(e.target.value);
                          setLimit(12);
                        }}
                      />
                    </label>
                    <label className="toggle">
                      <input
                        type="checkbox"
                        checked={spoiler}
                        onChange={(e) => {
                          H(e.target.checked);
                          Q("");
                          select(undefined);
                          localStorage.setItem(
                            "hide",
                            String(e.target.checked),
                          );
                        }}
                      />
                      {t("Без спойлеров", "No spoilers")}
                    </label>
                  </div>
                  {assets.running && !spoiler && (
                    <div className="scan-status" role="status">
                      <span>
                        {t("Сканирование Зоны…", "Scanning the Zone…")}
                      </span>
                      <progress
                        aria-label={t("Иконки", "Icons")}
                        max={assets.progress?.[1] || 1}
                        value={assets.progress?.[0]}
                      />
                    </div>
                  )}
                  <div className="cards">
                    {visible.map((id) => {
                      const item = {
                        index: observed.indexOf(id),
                        title: spoiler ? "???" : id,
                        descriptor: t(
                          "Сигнал из сохранения",
                          "Signal from save",
                        ),
                        status: t("Владение неизвестно", "Ownership unknown"),
                        hidden: spoiler,
                        url: spoiler ? undefined : assets.url(id),
                      };
                      return (
                        <RecordCard
                          key={id}
                          item={item}
                          onOpen={() => select(item)}
                        />
                      );
                    })}
                  </div>
                  {gameEntries.length === 0 && (
                    <div className="panel empty">
                      {t("Записей не найдено", "No records found")}
                    </div>
                  )}
                  {visible.length < gameEntries.length && (
                    <div className="more">
                      <button onClick={() => setLimit(limit + 12)}>
                        {t("Показать ещё", "Show more")} · {visible.length}/
                        {gameEntries.length}
                      </button>
                    </div>
                  )}
                </>
              )}
            </>
          )}
          {tab === 1 && (
            <section className="panel">
              {demo && (
                <>
                  <div className="achievement-list">
                    {[
                      [
                        t("Первая находка", "First find"),
                        Math.min(1, finds.length),
                        1,
                      ],
                      [
                        t("Коллекционер", "Collector"),
                        finds.length,
                        catalog.length,
                      ],
                    ].map(([label, value, max]) => (
                      <div className="achievement-track" key={label}>
                        <div>
                          <h2>{label}</h2>
                          <p>
                            {t("Цель деможурнала", "Demo journal goal")} ·{" "}
                            {value} / {max}
                          </p>
                        </div>
                        <progress
                          aria-label={String(label)}
                          value={Number(value)}
                          max={Number(max)}
                        />
                      </div>
                    ))}
                  </div>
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
                      <details className="raw-report">
                        <summary>
                          {t("Структурный отчёт", "Structured report")}
                        </summary>
                        <pre>{JSON.stringify(r, null, 2)}</pre>
                      </details>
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
            <div className="settings-grid">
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
                      <button
                        disabled={busy}
                        onClick={() => void choose("demo")}
                      >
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
                <EffectOptions
                  value={fx.settings}
                  set={fx.set}
                  t={t}
                  reduced={fx.reduced}
                />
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
                <UpdatePanel t={t} />
                <h2>{t("О проекте", "About")}</h2>
                <p>
                  Stalker Journal 0.2 · unofficial fan project, not affiliated
                  with GSC Game World
                </p>
                <p>
                  {t(
                    "Иконки читаются локально из вашей установки игры. Они не входят в поставку.",
                    "Icons are read locally from your own game install. They are not distributed with this app.",
                  )}
                </p>
                <small>DejaVu Sans Mono · Bitstream Vera / DejaVu</small>
              </section>
              <AssetPanel assets={assets} t={t} message={M} />
            </div>
          )}
        </div>
      </main>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
