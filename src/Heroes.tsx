import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import Hero from "./Hero";
import { defaultLook, type Appearance } from "./sprites";
import { UI_PIXEL } from "./scale";

export type CharacterView = {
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
  appearance: string;
  archived: boolean;
};

// Внешность хранится списком деталей. Если запись повреждена или герой
// заведён до появления настройки — показываем вид класса по умолчанию.
export function lookOf(hero: CharacterView): Appearance {
  try {
    const parsed = JSON.parse(hero.appearance);
    return parsed?.base ? parsed : defaultLook(hero.class);
  } catch {
    return defaultLook(hero.class);
  }
}

export default function Heroes({
  activeId,
  onSwitched,
  onCreateNew,
  onBack,
}: {
  activeId: number;
  onSwitched: () => void;
  onCreateNew: () => void;
  onBack: () => void;
}) {
  const [list, setList] = useState<CharacterView[] | null>(null);
  const [busy, setBusy] = useState(false);

  async function reload() {
    setList(await invoke<CharacterView[]>("characters"));
  }

  useEffect(() => {
    reload();
  }, []);

  async function switchTo(id: number) {
    setBusy(true);
    try {
      await invoke("switch_character", { id });
      await reload();
      onSwitched();
    } finally {
      setBusy(false);
    }
  }

  async function archive(id: number) {
    setBusy(true);
    try {
      await invoke("archive_character", { id });
      await reload();
    } finally {
      setBusy(false);
    }
  }

  if (!list) return <div className="panel">Читаю…</div>;

  const active = list.filter((h) => !h.archived);
  const archived = list.filter((h) => h.archived);

  function card(h: CharacterView) {
    const current = h.id === activeId;
    return (
      <div className={`hero-card${current ? " current" : ""}`} key={h.id}>
        <div className="hero-frame">
          <Hero look={lookOf(h)} scale={UI_PIXEL * 2} />
        </div>
        <div className="hero-info">
          <b>{h.name}</b>
          <span className="muted">
            {h.class_name} · уровень {h.level}
          </span>
          <span className="muted">
            {h.total_xp} опыта · {h.steps} шагов
          </span>
        </div>
        <div className="hero-actions">
          {current ? (
            <span className="badge">сейчас играете</span>
          ) : (
            <button disabled={busy} onClick={() => switchTo(h.id)}>
              Играть им
            </button>
          )}
          {!current && !h.archived && (
            <button className="secondary" disabled={busy} onClick={() => archive(h.id)}>
              В архив
            </button>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className="panel">
      <h1>Герои</h1>

      <div className="heroes">{active.map(card)}</div>

      <div className="row">
        <button onClick={onCreateNew}>Создать нового героя</button>
        <button className="secondary" onClick={onBack}>
          Назад
        </button>
      </div>

      <p className="muted">
        Прокачка и путешествие идут только у того героя, которым вы играете
        сейчас. Остальные замирают и ждут — прогресс никуда не денется.
      </p>

      {archived.length > 0 && (
        <>
          <h2>Архив</h2>
          <p className="muted">
            Отложенные герои. Ничего не потеряно: вернётесь — продолжите с того
            же места.
          </p>
          <div className="heroes">{archived.map(card)}</div>
        </>
      )}
    </div>
  );
}
