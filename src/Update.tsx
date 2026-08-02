import { useEffect, useState } from "react";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { platform } from "@tauri-apps/plugin-os";
import { openUrl } from "@tauri-apps/plugin-opener";

const RELEASES = "https://github.com/Escape64/Shlick/releases/latest";

type State =
  | { kind: "нет" }
  | { kind: "есть"; update: Update }
  | { kind: "ставится" }
  | { kind: "готово" }
  | { kind: "ошибка"; text: string };

/**
 * Предложение обновиться.
 *
 * Проверка идёт при открытии окна и только тогда: программа фоновая и молчит,
 * лезть в сеть, пока на неё никто не смотрит, ей незачем.
 *
 * На Linux обновиться на месте нельзя: Tauri умеет подменять только AppImage,
 * а мы раздаём deb и rpm — они кладут правило доступа к устройствам ввода,
 * чего AppImage не может. Поэтому там просто ссылка на страницу выпусков.
 */
export default function UpdateBanner() {
  const [state, setState] = useState<State>({ kind: "нет" });
  const [linuxVersion, setLinuxVersion] = useState<string | null>(null);
  const [dismissed, setDismissed] = useState(false);

  useEffect(() => {
    (async () => {
      try {
        const update = await check();
        if (!update) return;
        if (platform() === "linux") {
          setLinuxVersion(update.version);
        } else {
          setState({ kind: "есть", update });
        }
      } catch {
        // Нет сети или страница выпусков недоступна — молчим. Обновление это
        // приятная мелочь, а не повод пугать человека ошибкой.
      }
    })();
  }, []);

  if (dismissed) return null;

  if (linuxVersion) {
    return (
      <div className="panel update">
        <b>Вышла версия {linuxVersion}</b>
        <p className="muted">
          Обновиться на месте в этой сборке нельзя: пакеты <code>deb</code> и{" "}
          <code>rpm</code> кладут правило доступа к устройствам ввода, а
          самообновляющийся формат этого не умеет. Скачайте новый пакет.
        </p>
        <div className="row">
          <button onClick={() => openUrl(RELEASES)}>Открыть страницу выпусков</button>
          <button className="secondary" onClick={() => setDismissed(true)}>
            Потом
          </button>
        </div>
      </div>
    );
  }

  if (state.kind === "нет") return null;

  if (state.kind === "готово") {
    return (
      <div className="panel update">
        <b>Обновление установлено</b>
        <p className="muted">Программу нужно перезапустить, чтобы оно вступило в силу.</p>
        <div className="row">
          <button onClick={() => relaunch()}>Перезапустить</button>
          <button className="secondary" onClick={() => setDismissed(true)}>
            Позже
          </button>
        </div>
      </div>
    );
  }

  if (state.kind === "ставится") {
    return (
      <div className="panel update">
        <b>Скачиваю обновление…</b>
      </div>
    );
  }

  if (state.kind === "ошибка") {
    return (
      <div className="panel update">
        <b>Обновиться не вышло</b>
        <p className="muted">{state.text}</p>
        <div className="row">
          <button onClick={() => openUrl(RELEASES)}>Скачать вручную</button>
          <button className="secondary" onClick={() => setDismissed(true)}>
            Потом
          </button>
        </div>
      </div>
    );
  }

  const update = state.update;
  return (
    <div className="panel update">
      <b>Вышла версия {update.version}</b>
      {update.body && <p className="muted">{update.body.split("\n")[0]}</p>}
      <div className="row">
        <button
          onClick={async () => {
            setState({ kind: "ставится" });
            try {
              await update.downloadAndInstall();
              setState({ kind: "готово" });
            } catch (e) {
              setState({ kind: "ошибка", text: String(e) });
            }
          }}
        >
          Обновиться
        </button>
        <button className="secondary" onClick={() => setDismissed(true)}>
          Потом
        </button>
      </div>
    </div>
  );
}
