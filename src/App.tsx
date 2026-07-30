import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import CreateCharacter from "./CreateCharacter";
import { Journal, PendingChoice } from "./Journey";
import "./App.css";

type CharacterView = {
  id: number;
  name: string;
  class: string;
  class_name: string;
  level: number;
  total_xp: number;
  progress: number;
  steps: number;
  intellect: number;
  agility: number;
  strength: number;
  endurance: number;
  archived: boolean;
};

type Choice = { id: string; prompt: string; options: string[] };

type Snapshot = {
  has_choice: boolean;
  character: CharacterView | null;
  keys: number;
  clicks: number;
  drags: number;
  scrolls: number;
  rejected: number;
  ticks: number;
  recent: string[];
};

type PermissionState = "granted" | "denied" | "unavailable";

// Экран объяснения разрешения.
//
// Показывается до запроса, а не после: человек должен понимать, что программа
// собирает и — главное — чего она не собирает, прежде чем открывать ей доступ
// к клавиатуре.
function PermissionGate({
  state,
  onRequest,
  onRecheck,
}: {
  state: PermissionState;
  onRequest: () => void;
  onRecheck: () => void;
}) {
  return (
    <div className="panel">
      <h1>Shlick нужен доступ к вводу</h1>

      <p>
        Персонаж качается от вашей обычной работы за компьютером. Чтобы это
        считать, программе нужно разрешение «Универсальный доступ».
      </p>

      <div className="privacy">
        <div>
          <h2>Что собирается</h2>
          <ul>
            <li>
              Что нажата клавиша — <b>какая именно, неизвестно</b>
            </li>
            <li>Что был щелчок мышью</li>
            <li>Что было перетаскивание</li>
            <li>Время события</li>
          </ul>
        </div>
        <div>
          <h2>Что не собирается</h2>
          <ul>
            <li>Набранный текст, пароли, коды клавиш</li>
            <li>Названия программ и окон</li>
            <li>Положение курсора</li>
            <li>Ничего не уходит в сеть</li>
          </ul>
        </div>
      </div>

      <p className="muted">
        Считаются только суммы за десятисекундные отрезки. Последовательность
        нажатий не хранится нигде — ни в памяти, ни на диске.
      </p>

      {state === "unavailable" ? (
        <p className="error">
          На этой системе перехват ввода пока не реализован.
        </p>
      ) : (
        <div className="row">
          <button onClick={onRequest}>Открыть настройки доступа</button>
          <button className="secondary" onClick={onRecheck}>
            Я выдал разрешение
          </button>
        </div>
      )}
    </div>
  );
}

function Bar({ label, value }: { label: string; value: number }) {
  return (
    <div className="stat">
      <span className="stat-name">{label}</span>
      <span className="cells">
        {Array.from({ length: 10 }, (_, i) => (
          <i key={i} className={i < value ? "on" : "off"} />
        ))}
      </span>
      <span className="stat-value">{value}</span>
    </div>
  );
}

function Live({
  snap,
  hero,
  journalKey,
}: {
  snap: Snapshot;
  hero: CharacterView;
  journalKey: number;
}) {
  return (
    <div className="panel">
      <h1>
        {hero.name} · {hero.class_name} · уровень {hero.level}
      </h1>
      <div className="xpbar">
        <div style={{ width: `${Math.round(hero.progress * 100)}%` }} />
      </div>
      <p className="muted">
        {hero.total_xp} опыта · {hero.steps} шагов пройдено · {snap.ticks}{" "}
        отрезков за этот запуск
      </p>

      <Bar label="ИНТ" value={hero.intellect} />
      <Bar label="ЛОВ" value={hero.agility} />
      <Bar label="СИЛ" value={hero.strength} />
      <Bar label="ВЫН" value={hero.endurance} />

      <div className="counts">
        <span>клавиш: {snap.keys}</span>
        <span>кликов: {snap.clicks}</span>
        <span>драгов: {snap.drags}</span>
        <span>прокруток: {snap.scrolls}</span>
        {snap.rejected > 0 && (
          <span className="rejected">
            отброшено как машинный ритм: {snap.rejected}
          </span>
        )}
      </div>

      <h2>Дневник путешествия</h2>
      <Journal reloadKey={journalKey} />

      <h2>Броски</h2>
      {snap.recent.length === 0 ? (
        <p className="muted">
          Поработайте за компьютером — первый бросок будет через десять секунд.
        </p>
      ) : (
        <ul className="log">
          {snap.recent.map((line, i) => (
            <li key={i}>{line}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

export default function App() {
  const [permission, setPermission] = useState<PermissionState | null>(null);
  const [snap, setSnap] = useState<Snapshot | null>(null);
  const [choice, setChoice] = useState<Choice | null>(null);
  const [journalKey, setJournalKey] = useState(0);
  const [error, setError] = useState<string | null>(null);

  async function refreshPermission() {
    const p = await invoke<PermissionState>("input_permission");
    setPermission(p);
    if (p === "granted") {
      try {
        await invoke("start_input");
        setError(null);
      } catch (e) {
        setError(String(e));
      }
    }
  }

  useEffect(() => {
    refreshPermission();
  }, []);

  useEffect(() => {
    if (permission !== "granted") return;
    const poll = async () => setSnap(await invoke<Snapshot>("snapshot"));
    // Открытие окна — единственный момент, когда может появиться событие
    // с выбором. В фоне программа молчит.
    (async () => {
      await invoke("on_open");
      setChoice(await invoke<Choice | null>("pending_choice"));
      await poll();
    })();
    const id = setInterval(poll, 1000);
    return () => clearInterval(id);
  }, [permission]);

  if (permission === null) return <div className="panel">Проверяю доступ…</div>;

  if (permission !== "granted") {
    return (
      <PermissionGate
        state={permission}
        onRequest={() => invoke("request_input_permission")}
        onRecheck={refreshPermission}
      />
    );
  }

  if (!snap) return <div className="panel">Запускаюсь…</div>;

  if (!snap.character) {
    return (
      <CreateCharacter
        onCreated={async () => setSnap(await invoke<Snapshot>("snapshot"))}
      />
    );
  }

  return (
    <>
      {error && <p className="error">{error}</p>}
      {choice && (
        <PendingChoice
          choice={choice}
          onAnswered={async () => {
            setChoice(null);
            setJournalKey((k) => k + 1);
            setSnap(await invoke<Snapshot>("snapshot"));
          }}
        />
      )}
      <Live snap={snap} hero={snap.character} journalKey={journalKey} />
    </>
  );
}
