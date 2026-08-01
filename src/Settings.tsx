import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";

type PermissionState = "granted" | "denied" | "unavailable";

const PERMISSION_TEXT: Record<PermissionState, string> = {
  granted: "выдан",
  denied: "не выдан — персонаж не качается",
  unavailable: "на этой системе перехват пока не реализован",
};

export default function Settings({ onBack }: { onBack: () => void }) {
  const [permission, setPermission] = useState<PermissionState | null>(null);
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [exported, setExported] = useState<string | null>(null);
  const [wiping, setWiping] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    invoke<PermissionState>("input_permission").then(setPermission);
    invoke<boolean>("autostart_enabled").then(setAutostart).catch(() => setAutostart(false));
  }, []);

  async function toggleAutostart() {
    const next = !autostart;
    try {
      await invoke("set_autostart", { on: next });
      setAutostart(next);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }

  async function exportData() {
    try {
      // Имя с датой: повторная выгрузка не должна молча затирать прежнюю.
      const stamp = new Date().toISOString().slice(0, 10);
      const path = await save({
        defaultPath: `shlick-${stamp}.json`,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!path) return; // передумал
      setExported(await invoke<string>("export_data", { path }));
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }

  async function wipe() {
    try {
      await invoke("wipe_data");
      // Персонажа больше нет — приложение само вернётся к созданию героя.
      onBack();
    } catch (e) {
      setError(String(e));
      setWiping(false);
    }
  }

  return (
    <div className="panel">
      <h1>Настройки</h1>

      <h2>Доступ к вводу</h2>
      <p>
        Состояние: <b>{permission ? PERMISSION_TEXT[permission] : "проверяю…"}</b>
      </p>
      {permission !== "granted" && (
        <div className="row">
          <button onClick={() => invoke("request_input_permission")}>
            Открыть настройки доступа
          </button>
          <button
            className="secondary"
            onClick={async () => setPermission(await invoke<PermissionState>("input_permission"))}
          >
            Проверить снова
          </button>
        </div>
      )}

      <h2>Запуск вместе с системой</h2>
      <p className="muted">
        По умолчанию выключен и включается только руками: программа читает ввод,
        и прописываться в автозапуск без спроса ей не пристало.
      </p>
      <div className="row">
        <button className={autostart ? "" : "secondary"} onClick={toggleAutostart}>
          {autostart ? "Включён — выключить" : "Выключен — включить"}
        </button>
      </div>

      <h2>Ваши данные</h2>
      <p className="muted">
        В базе лежат только счётчики действий за десятисекундные отрезки,
        характеристики и тексты дневника. Ни набранного текста, ни кодов клавиш,
        ни названий программ там нет — и быть не может.
      </p>
      <div className="row">
        <button onClick={exportData}>Выгрузить всё в файл…</button>
        {exported && (
          <button className="secondary" onClick={() => invoke("reveal", { path: exported })}>
            Показать файл
          </button>
        )}
      </div>
      {exported && <p className="muted">Сохранено: {exported}</p>}

      <div className="warning">
        <b>Удаление стирает всё без возврата:</b> героев, дневник, накопленную
        активность и сам идентификатор игрока. Выгрузите данные заранее, если
        хотите их сохранить.
      </div>
      {!wiping ? (
        <button className="secondary" onClick={() => setWiping(true)}>
          Удалить все данные
        </button>
      ) : (
        <div className="row">
          <span className="confirm-text">
            Стереть всё и начать с чистого листа? Отменить будет нельзя.
          </span>
          <button onClick={wipe}>Да, стереть</button>
          <button className="secondary" onClick={() => setWiping(false)}>
            Не надо
          </button>
        </div>
      )}

      {error && <p className="error">{error}</p>}

      <h2>Звук</h2>
      <p className="muted">
        Звуков пока нет вовсе. Когда появятся — будут выключены по умолчанию:
        приложение фоновое, и внезапные звуки во время работы противоречат
        замыслу.
      </p>

      <div className="row">
        <button className="secondary" onClick={onBack}>
          Назад
        </button>
      </div>
    </div>
  );
}
