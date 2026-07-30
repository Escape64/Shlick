import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type Choice = { id: string; prompt: string; options: string[] };

type Outcome = {
  prompt: string;
  text: string;
  roll: number;
  modifier: number;
  dc: number;
  success: boolean;
  xp: number;
};

type Entry = { at: number; kind: string; text: string };

function when(at: number) {
  return new Date(at).toLocaleString("ru-RU", {
    day: "numeric",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
}

// Событие, которое ждёт решения.
//
// Оно не всплывает само и не забирает фокус: игрок видит его, только когда
// сам открыл окно, и может думать сколько угодно долго.
export function PendingChoice({
  choice,
  onAnswered,
}: {
  choice: Choice;
  onAnswered: () => void;
}) {
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [busy, setBusy] = useState(false);

  async function answer(option: number) {
    setBusy(true);
    try {
      setOutcome(await invoke<Outcome>("answer_choice", { option }));
    } finally {
      setBusy(false);
    }
  }

  if (outcome) {
    return (
      <div className="panel event">
        <h2>{outcome.prompt}</h2>
        <p className="event-text">{outcome.text}</p>
        <p className="muted">
          d20={outcome.roll} {outcome.modifier >= 0 ? "+" : ""}
          {outcome.modifier} против {outcome.dc} —{" "}
          {outcome.success ? "получилось" : "не вышло"} · +{outcome.xp} опыта
        </p>
        <button onClick={onAnswered}>Идти дальше</button>
      </div>
    );
  }

  return (
    <div className="panel event">
      <h2>На пути</h2>
      <p className="event-text">{choice.prompt}</p>
      <div className="row">
        {choice.options.map((label, i) => (
          <button key={i} disabled={busy} onClick={() => answer(i)}>
            {label}
          </button>
        ))}
      </div>
      <p className="muted">Событие подождёт — можно решить позже.</p>
    </div>
  );
}

export function Journal({ reloadKey }: { reloadKey: number }) {
  const [entries, setEntries] = useState<Entry[]>([]);

  useEffect(() => {
    invoke<Entry[]>("journal", { limit: 30 }).then(setEntries);
  }, [reloadKey]);

  if (entries.length === 0) {
    return (
      <p className="muted">
        Дневник пуст. Персонаж только вышел в путь — загляните позже.
      </p>
    );
  }

  return (
    <ul className="journal">
      {entries.map((e, i) => (
        <li key={i} className={e.kind}>
          <span className="when">{when(e.at)}</span>
          <span>{e.text}</span>
        </li>
      ))}
    </ul>
  );
}
