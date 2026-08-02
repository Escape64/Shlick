import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import CreateCharacter from "./CreateCharacter";
import { Journal, PendingChoice } from "./Journey";
import Hero from "./Hero";
import Heroes, { lookOf, type CharacterView } from "./Heroes";
import Settings from "./Settings";
import Map from "./Map";
import UpdateBanner from "./Update";
import "./App.css";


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
  onHeroes,
  onSettings,
  onMap,
}: {
  snap: Snapshot;
  hero: CharacterView;
  journalKey: number;
  onHeroes: () => void;
  onSettings: () => void;
  onMap: () => void;
}) {
  return (
    <div className="panel">
      <div className="hero-head">
        <div className="hero-frame">
          <Hero look={lookOf(hero)} />
        </div>
        <h1>
          {hero.name} · {hero.class_name} · уровень {hero.level}
        </h1>
        <button className="secondary heroes-link" onClick={onMap}>
          Карта
        </button>
        <button className="secondary" onClick={onHeroes}>
          Герои
        </button>
        <button className="secondary" onClick={onSettings}>
          Настройки
        </button>
      </div>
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
  const [screen, setScreen] = useState<
    "game" | "heroes" | "create" | "settings" | "map"
  >("game");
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

    // Опрашиваем состояние только пока окно на виду. Игра идёт в фоне сама,
    // а обновлять картинку, которую никто не смотрит, — впустую жечь батарею.
    let id: number | undefined;
    const start = () => {
      if (id === undefined) id = window.setInterval(poll, 1000);
    };
    const stop = () => {
      if (id !== undefined) {
        clearInterval(id);
        id = undefined;
      }
    };
    const onVisibility = () => {
      if (document.hidden) {
        stop();
      } else {
        poll();
        start();
      }
    };

    onVisibility();
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      stop();
      document.removeEventListener("visibilitychange", onVisibility);
    };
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

  const refresh = async () => {
    setSnap(await invoke<Snapshot>("snapshot"));
    setChoice(await invoke<Choice | null>("pending_choice"));
    setJournalKey((k) => k + 1);
  };

  // Персонажа нет вовсе — только создание, отменять нечего.
  if (!snap.character || screen === "create") {
    return (
      <CreateCharacter
        onCreated={async () => {
          setScreen("game");
          await refresh();
        }}
        onCancel={snap.character ? () => setScreen("heroes") : undefined}
      />
    );
  }

  if (screen === "map") {
    return <Map onBack={() => setScreen("game")} />;
  }

  if (screen === "settings") {
    return (
      <Settings
        onBack={async () => {
          setScreen("game");
          await refresh();
        }}
      />
    );
  }

  if (screen === "heroes") {
    return (
      <Heroes
        activeId={snap.character.id}
        onSwitched={async () => {
          setScreen("game");
          await refresh();
        }}
        onCreateNew={() => setScreen("create")}
        onBack={() => setScreen("game")}
      />
    );
  }

  return (
    <>
      <UpdateBanner />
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
      <Live
        snap={snap}
        hero={snap.character}
        journalKey={journalKey}
        onHeroes={() => setScreen("heroes")}
        onSettings={() => setScreen("settings")}
        onMap={() => setScreen("map")}
      />
    </>
  );
}
