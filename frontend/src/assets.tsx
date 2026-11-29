import { useState, useEffect, useCallback } from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { native } from "./model";
import type { Translate } from "./effects";
type Install = { root: string; store: string };
type Diagnostics = {
  icons: Record<string, string>;
  missing: string[];
  containers: {
    name: string;
    kind: string;
    encrypted: boolean | null;
    version: number | null;
    compression: string[];
  }[];
  error_container?: string;
  first_error: { code: string; offset: number } | null;
};
type Status = {
  active: Install | null;
  options: Install[];
  report: Diagnostics | null;
  cache: string;
};
export function useAssets(ids: string[], enabled: boolean) {
  const key = JSON.stringify(ids);
  const [status, set] = useState<Status>();
  const [error, E] = useState("");
  const [running, B] = useState(false);
  const [progress, P] = useState<[number, number]>();
  const update = async () => set(await invoke<Status>("asset_status"));
  const job = useCallback(async (fn: () => Promise<void>) => {
    B(true);
    E("");
    P(undefined);
    try {
      await fn();
    } catch (e) {
      E(String(e));
    } finally {
      B(false);
    }
  }, []);
  const scan = useCallback(
    (ids: string[]) =>
      job(async () => set(await invoke<Status>("scan_icons", { ids }))),
    [job],
  );
  useEffect(() => {
    if (!native) return;
    let live = true;
    let stop: (() => void) | undefined;
    void listen<[number, number]>("asset-progress", (e) => {
      if (live) P(e.payload);
    }).then((fn) => (live ? (stop = fn) : fn()));
    void job(async () => {
      await invoke("discover_assets");
      if (live) await update();
    });
    return () => {
      live = false;
      stop?.();
    };
  }, [job]);
  const root = status?.active?.root;
  useEffect(() => {
    if (!native || !enabled || !root) return;
    const run = () => {
      if (!document.hidden && document.hasFocus()) void scan(JSON.parse(key));
    };
    const start = setTimeout(run, 350);
    const timer = setInterval(run, 30000);
    return () => {
      clearTimeout(start);
      clearInterval(timer);
    };
  }, [key, enabled, root, scan]);
  return {
    running,
    progress,
    status,
    error,
    scan,
    select: (index?: number) =>
      job(async () => {
        await invoke("select_install", { index });
        await update();
      }),
    discover: () =>
      job(async () => {
        await invoke("discover_assets");
        await update();
      }),
    save: () => invoke<string>("save_asset_report"),
    url: (id: string) => {
      const filename = status?.report?.icons[id];
      return filename && /^[a-f0-9]{64}\.png$/.test(filename)
        ? convertFileSrc(status!.cache + "/" + filename)
        : undefined;
    },
  };
}
export function AssetPanel({
  assets,
  t,
  message,
}: {
  assets: ReturnType<typeof useAssets>;
  t: Translate;
  message: (m: string) => void;
}) {
  const { status, progress, running, error } = assets;
  const report = status?.report;
  return (
    <section className="panel settings-section" aria-labelledby="asset-title">
      <h2 id="asset-title">{t("Изображения артефактов", "Artifact images")}</h2>
      <p className="path">
        {status?.active
          ? status.active.store + " · " + status.active.root
          : t("Установка игры не выбрана", "No game installation selected")}
      </p>
      {native && (
        <div className="actions">
          <button disabled={running} onClick={() => void assets.select()}>
            {t("Выбрать папку игры", "Choose game folder")}
          </button>
          <button disabled={running} onClick={() => void assets.discover()}>
            {t("Найти установки", "Find installations")}
          </button>
          {status?.options.map((p, i) => (
            <button
              disabled={running}
              key={p.root}
              title={p.root}
              onClick={() => void assets.select(i)}
            >
              {p.store} · {p.root.split(/[\\/]/).pop()}
            </button>
          ))}
          <button
            disabled={running || !status?.active}
            onClick={() => void assets.scan([])}
          >
            {t("Проверить контейнеры", "Inspect containers")}
          </button>
          <button
            disabled={running || !report}
            onClick={() =>
              void assets
                .save()
                .then((p) =>
                  message(t("Отчёт сохранён", "Report saved") + " · " + p),
                )
                .catch((e) => message(String(e)))
            }
          >
            {t("Сохранить отчёт", "Save diagnostics report")}
          </button>
        </div>
      )}
      {running && (
        <div className="asset-progress" role="status">
          {t("Сканирование Зоны…", "Scanning the Zone…")}
          <progress
            aria-label={t("Чтение контейнеров", "Reading containers")}
            max={progress?.[1] || 1}
            value={progress?.[0]}
          />
        </div>
      )}
      {error && error !== "scan_in_progress" && <p role="alert">{error}</p>}
      {report && (
        <details open>
          <summary>
            {t("Отчёт по ресурсам", "Assets report")} ·{" "}
            {Object.keys(report.icons).length} /{" "}
            {Object.keys(report.icons).length + report.missing.length}
          </summary>
          <ul>
            {report.containers.map((c) => (
              <li key={c.name}>
                {c.name} · {c.kind}
                {c.version === null ? "" : " " + c.version} ·{" "}
                {c.encrypted === null
                  ? t("Шифрование неизвестно", "Encryption unknown")
                  : c.encrypted
                    ? t("Зашифрован", "Encrypted")
                    : t("Без шифрования", "Unencrypted")}
                {c.compression?.length ? " · " + c.compression.join(", ") : ""}
              </li>
            ))}
          </ul>
          {report.first_error && (
            <p>
              {t("Первая ошибка", "First error")} · {report.error_container} ·{" "}
              {report.first_error.code} · {t("байт", "byte")}{" "}
              {report.first_error.offset}
            </p>
          )}
          {report.missing.length > 0 && (
            <details>
              <summary>
                {t("Иконки не найдены", "Missing icons")} ·{" "}
                {report.missing.length}
              </summary>
              <p>{report.missing.join(", ")}</p>
            </details>
          )}
        </details>
      )}
    </section>
  );
}

export function UpdatePanel({ t }: { t: Translate }) {
  const [message, M] = useState("");
  const [version, V] = useState<string>();
  const [busy, B] = useState(false);
  if (!native) return null;
  const run = async (install: boolean) => {
    B(true);
    M("");
    try {
      if (install) {
        await invoke("install_update", { version });
        M(t("Обновление установлено", "Update installed"));
      } else {
        const result = await invoke<string | null>("check_update");
        V(result ?? undefined);
        if (!result)
          M(
            t(
              "Доступных обновлений для этой сборки нет.",
              "No updates are available for this build.",
            ),
          );
      }
    } catch (e) {
      M(String(e));
    } finally {
      B(false);
    }
  };
  return (
    <>
      <h2>{t("Обновления", "Updates")}</h2>
      <div className="actions">
        <button disabled={busy} onClick={() => void run(false)}>
          {t("Проверить обновления", "Check for updates")}
        </button>
        {version && (
          <button disabled={busy} onClick={() => void run(true)}>
            {t("Установить версию", "Install version")} {version}
          </button>
        )}
      </div>
      {message && <p role="status">{message}</p>}
    </>
  );
}
