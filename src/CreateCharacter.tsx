import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import Hero from "./Hero";
import { BASES, WARDROBE, defaultLook, type Appearance, type Part } from "./sprites";
import { UI_PIXEL } from "./scale";

type ClassCard = {
  id: string;
  name: string;
  hint: string;
  intellect: number;
  agility: number;
  strength: number;
  endurance: number;
  primary: string[];
};

type Preview = {
  intellect: number;
  agility: number;
  strength: number;
  endurance: number;
  spent: number;
  error: string | null;
};

const STAT_KEYS = ["intellect", "agility", "strength", "endurance"] as const;
type StatKey = (typeof STAT_KEYS)[number];

const STAT_LABEL: Record<StatKey, string> = {
  intellect: "ИНТ",
  agility: "ЛОВ",
  strength: "СИЛ",
  endurance: "ВЫН",
};

// Подсказка про стиль работы. Класс необратим, поэтому человек должен
// понимать, что его собственная работа будет качать выбранного героя, —
// а не выбирать того, кто красивее.
const WORK_HINT: Record<string, string> = {
  wizard: "много печатаете",
  rogue: "много кликаете",
  warrior: "много таскаете мышью",
  paladin: "печатаете и таскаете мышью поровну",
  bard: "печатаете и кликаете вперемешку",
  monk: "подолгу читаете и листаете",
  berserker: "кликаете и таскаете мышью",
  ranger: "кликаете и подолгу листаете",
};

export default function CreateCharacter({
  onCreated,
  onCancel,
}: {
  onCreated: () => void;
  /** Пусто, если героя ещё нет: тогда отменять нечего. */
  onCancel?: () => void;
}) {
  const [classes, setClasses] = useState<ClassCard[]>([]);
  const [points, setPoints] = useState(3);
  const [name, setName] = useState("");
  const [classId, setClassId] = useState("wizard");
  const [spent, setSpent] = useState<Record<StatKey, number>>({
    intellect: 0,
    agility: 0,
    strength: 0,
    endurance: 0,
  });
  const [look, setLook] = useState<Appearance>(() => defaultLook("wizard"));
  const [preview, setPreview] = useState<Preview | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  useEffect(() => {
    invoke<ClassCard[]>("classes").then(setClasses);
    invoke<number>("creation_points").then(setPoints);
  }, []);

  useEffect(() => {
    invoke<Preview>("preview_draft", {
      name,
      classId,
      intellect: spent.intellect,
      agility: spent.agility,
      strength: spent.strength,
      endurance: spent.endurance,
    }).then(setPreview);
  }, [name, classId, spent]);

  // Смена класса меняет и гардероб: воину нечего делать в колпаке мага.
  useEffect(() => {
    setLook(defaultLook(classId));
  }, [classId]);

  const wardrobe = WARDROBE[classId] ?? WARDROBE.warrior;

  // Перебор вариантов по кругу. Свободного смешивания нет: списки выверены
  // глазами, потому что произвольные сочетания конфликтуют.
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

  function indexOf<T>(list: T[], current: T): number {
    const i = list.findIndex((v) => same(v, current));
    return i < 0 ? 0 : i;
  }

  function cycle<T>(list: T[], current: T, step: number): T {
    const i = indexOf(list, current);
    return list[(i + step + list.length) % list.length];
  }

  const left = points - STAT_KEYS.reduce((sum, k) => sum + spent[k], 0);
  const chosen = classes.find((c) => c.id === classId);
  const ready = preview?.error == null;

  function bump(stat: StatKey, delta: number) {
    setSpent((prev) => {
      const next = prev[stat] + delta;
      if (next < 0) return prev;
      if (delta > 0 && left <= 0) return prev;
      return { ...prev, [stat]: next };
    });
  }

  async function create() {
    try {
      await invoke("create_character", {
        hero: {
          name,
          classId,
          intellect: spent.intellect,
          agility: spent.agility,
          strength: spent.strength,
          endurance: spent.endurance,
          appearance: JSON.stringify(look),
        },
      });
      onCreated();
    } catch (e) {
      setFailure(String(e));
      setConfirming(false);
    }
  }

  return (
    <div className="panel">
      <h1>Создание героя</h1>

      <label className="field">
        <span>Имя</span>
        <input
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="Как его зовут?"
          autoFocus
        />
      </label>

      <h2>Класс</h2>
      <div className="classes">
        {classes.map((c) => (
          <button
            key={c.id}
            className={`class-card${c.id === classId ? " chosen" : ""}`}
            onClick={() => setClassId(c.id)}
          >
            <b>{c.name}</b>
            <span className="base">
              ИНТ {c.intellect} · ЛОВ {c.agility} · СИЛ {c.strength} · ВЫН{" "}
              {c.endurance}
            </span>
            <span className="muted">{c.hint}</span>
          </button>
        ))}
      </div>

      {chosen && (
        <p className="muted">
          Подойдёт, если вы <b>{WORK_HINT[chosen.id]}</b>.
        </p>
      )}

      <h2>Внешность</h2>
      <div className="looks">
        <div className="hero-frame">
          <Hero look={look} scale={UI_PIXEL * 2} />
        </div>
        <div className="look-controls">
          {(
            [
              ["Лицо", BASES, "base"],
              ["Одежда", wardrobe.clothing, "clothing"],
              ["Голова", wardrobe.head, "head"],
              ["Оружие", wardrobe.weapon, "weapon"],
            ] as const
          ).map(([label, list, key]) => (
            <div className="look-row" key={key}>
              <span className="look-name">{label}</span>
              <button
                className="tiny"
                onClick={() =>
                  setLook((l) => ({
                    ...l,
                    [key]: cycle(list as (Part | null)[], l[key], -1),
                  }))
                }
              >
                ‹
              </button>
              <span className="look-count">
                {indexOf(list as (Part | null)[], look[key]) + 1}/{list.length}
              </span>
              <button
                className="tiny"
                onClick={() =>
                  setLook((l) => ({
                    ...l,
                    [key]: cycle(list as (Part | null)[], l[key], 1),
                  }))
                }
              >
                ›
              </button>
            </div>
          ))}
        </div>
      </div>

      <h2>Свободные очки — осталось {left}</h2>
      {STAT_KEYS.map((stat) => (
        <div className="stat" key={stat}>
          <span className="stat-name">{STAT_LABEL[stat]}</span>
          <span className="stat-value">{preview?.[stat] ?? 0}</span>
          <button className="tiny" onClick={() => bump(stat, -1)} disabled={spent[stat] === 0}>
            −
          </button>
          <span className="spent">+{spent[stat]}</span>
          <button className="tiny" onClick={() => bump(stat, 1)} disabled={left === 0}>
            +
          </button>
        </div>
      ))}

      <div className="warning">
        <b>Класс выбирается навсегда.</b> Сменить его потом нельзя — можно
        только завести нового героя, и тогда прогресс начнётся с нуля.
        {onCancel && " Прежний герой при этом никуда не денется."}
      </div>

      {failure && <p className="error">{failure}</p>}

      {!confirming ? (
        <div className="row">
          <button disabled={!ready} onClick={() => setConfirming(true)}>
            Создать
          </button>
          {onCancel && (
            <button className="secondary" onClick={onCancel}>
              Отмена
            </button>
          )}
        </div>
      ) : (
        <div className="row">
          <span className="confirm-text">
            {name} навсегда останется тем, кто он есть — {chosen?.name}. Точно?
          </span>
          <button onClick={create}>Да, создать</button>
          <button className="secondary" onClick={() => setConfirming(false)}>
            Ещё подумаю
          </button>
        </div>
      )}

      {!ready && preview?.error && <p className="muted">{preview.error}</p>}
    </div>
  );
}
