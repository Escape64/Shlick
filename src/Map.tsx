import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type RoutePoint = {
  at: number;
  x: number;
  y: number;
  steps: number;
  note: string | null;
};

/** Поля вокруг пути, чтобы точки не липли к краю. */
const PADDING = 14;

function when(at: number) {
  return new Date(at).toLocaleString("ru-RU", {
    day: "numeric",
    month: "long",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export default function Map({ onBack }: { onBack: () => void }) {
  const [route, setRoute] = useState<RoutePoint[] | null>(null);
  const [chosen, setChosen] = useState<RoutePoint | null>(null);

  useEffect(() => {
    invoke<RoutePoint[]>("route").then(setRoute);
  }, []);

  if (!route) return <div className="panel">Разворачиваю карту…</div>;

  if (route.length === 0) {
    return (
      <div className="panel">
        <h1>Карта</h1>
        <p className="muted">
          Пути пока нет. Он появится после первого привала — поработайте, а
          потом сделайте перерыв, и герой отметит пройденное.
        </p>
        <button className="secondary" onClick={onBack}>
          Назад
        </button>
      </div>
    );
  }

  // Начало пути — точка, из которой герой вышел.
  const points = [{ at: 0, x: 0, y: 0, steps: 0, note: null }, ...route];
  const xs = points.map((p) => p.x);
  const ys = points.map((p) => p.y);
  const minX = Math.min(...xs);
  const minY = Math.min(...ys);
  const width = Math.max(...xs) - minX || 1;
  const height = Math.max(...ys) - minY || 1;

  const at = (p: { x: number; y: number }) => ({
    x: p.x - minX + PADDING,
    y: p.y - minY + PADDING,
  });
  const path = points.map(at).map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`);
  const total = route.reduce((sum, p) => sum + p.steps, 0);

  return (
    <div className="panel">
      <h1>Карта</h1>
      <p className="muted">
        {route.length} привалов · {total} шагов пройдено
      </p>

      <div className="map-frame">
        <svg
          viewBox={`0 0 ${width + PADDING * 2} ${height + PADDING * 2}`}
          className="map"
          role="img"
          aria-label="Пройденный путь"
        >
          <polyline points={path.join(" ")} className="map-path" />
          {points.map((p, i) => {
            const c = at(p);
            const isStart = i === 0;
            const isHere = i === points.length - 1;
            return (
              <circle
                key={i}
                cx={c.x}
                cy={c.y}
                r={isStart || isHere ? 3.4 : p.note ? 2.8 : 1.8}
                className={
                  isStart
                    ? "map-start"
                    : isHere
                      ? "map-here"
                      : p.note
                        ? "map-event"
                        : "map-rest"
                }
                onClick={() => !isStart && setChosen(p)}
              />
            );
          })}
        </svg>
      </div>

      <p className="muted map-legend">
        <span className="map-key start" /> начало пути
        <span className="map-key event" /> привал с событием
        <span className="map-key rest" /> тихий привал
        <span className="map-key here" /> сейчас здесь
      </p>

      {chosen && (
        <div className="warning">
          <b>{when(chosen.at)}</b>
          <br />
          Прошёл {chosen.steps} шагов.{" "}
          {chosen.note ?? "Привал прошёл тихо, ничего не случилось."}
        </div>
      )}

      <button className="secondary" onClick={onBack}>
        Назад
      </button>
    </div>
  );
}
