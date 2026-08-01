import sheetUrl from "./assets/kenney-characters.png";

// Спрайты персонажей: набор Kenney Roguelike Characters, лицензия CC0.
// Лежит одним листом — отдельных файлов в наборе нет, режем по сетке.
//
// Измерено: тайл 16×16, поле в 1 пиксель между тайлами, лист 54×12 ячеек.
export const TILE = 16;
export const STEP = TILE + 1;
export const SHEET_COLS = 54;
export const SHEET_ROWS = 12;

/** Ячейка листа: колонка и строка. */
export type Part = readonly [col: number, row: number];

/**
 * Персонаж собирается из слоёв, снизу вверх: база, одежда, голова, оружие.
 *
 * Про оружие важно знать: в наборе эти спрайты нарисованы как предметы, а не
 * как накладки на фигуру. Положенные под низ, они целиком прячутся за телом —
 * проверено, видно только кончик. Поэтому оружие кладётся **поверх** и
 * частично перечёркивает торс. Выглядит это как клинок в руке и признано
 * приемлемым; высокие предметы (мечи, посохи) садятся лучше коротких.
 *
 * Если решим, что мешает, — оружие снимается без следов: достаточно везде
 * оставить `weapon: null`, слой просто перестанет рисоваться.
 */
export type Appearance = {
  base: Part;
  clothing: Part;
  /** Волосы или головной убор. Пусто — непокрытая голова. */
  head: Part | null;
  /** Пусто — с пустыми руками. */
  weapon: Part | null;
};

/** Тона кожи. Последняя пара — зелёная, из набора. */
export const BASES: Part[] = [
  [0, 0],
  [1, 0],
  [0, 1],
  [1, 1],
  [0, 2],
  [1, 2],
  [0, 3],
  [1, 3],
];

/**
 * Что каждому классу разрешено носить.
 *
 * Список выверен глазами, а не собран перебором: произвольные сочетания
 * конфликтуют — шлем налезает на причёску, плащ спорит с наплечниками.
 * Поэтому у каждого класса свой короткий набор, а не общий склад.
 */
export type ClassWardrobe = {
  clothing: Part[];
  /** `null` в списке — вариант «с непокрытой головой». */
  head: (Part | null)[];
  /** `null` — «с пустыми руками». Есть у каждого класса. */
  weapon: (Part | null)[];
};

export const WARDROBE: Record<string, ClassWardrobe> = {
  warrior: {
    clothing: [
      [11, 4],
      [12, 4],
      [13, 4],
      [6, 4],
    ],
    head: [
      [28, 0],
      [29, 0],
      [30, 0],
      [31, 0],
      [28, 6],
    ],
    weapon: [[44, 6], [43, 6], [45, 6], [42, 6], null],
  },
  wizard: {
    clothing: [
      [17, 2],
      [16, 2],
      [14, 2],
      [15, 2],
    ],
    head: [
      [30, 8],
      [29, 8],
      [28, 8],
      [31, 8],
    ],
    weapon: [[45, 2], [44, 2], [43, 2], [42, 0], null],
  },
  rogue: {
    clothing: [
      [14, 5],
      [15, 5],
      [16, 5],
      [8, 7],
    ],
    head: [
      [24, 4],
      [24, 5],
      [26, 4],
      [28, 2],
      null,
    ],
    weapon: [[44, 8], [43, 8], [45, 8], [42, 8], null],
  },
  monk: {
    clothing: [
      [11, 6],
      [13, 5],
      [11, 3],
      [13, 6],
    ],
    head: [null, [19, 0], [23, 0], [30, 1]],
    weapon: [[42, 0], [43, 0], [44, 0], [45, 0], null],
  },
  paladin: {
    clothing: [
      [10, 4],
      [12, 4],
      [13, 4],
      [11, 4],
    ],
    head: [
      [28, 6],
      [29, 6],
      [30, 6],
      [31, 6],
      [29, 0],
    ],
    weapon: [[45, 7], [44, 7], [46, 7], [43, 7], null],
  },
  bard: {
    clothing: [
      [12, 0],
      [11, 0],
      [13, 1],
      [14, 2],
    ],
    head: [
      [29, 8],
      [28, 8],
      [30, 8],
      [31, 8],
    ],
    weapon: [[43, 8], [44, 8], [42, 0], [45, 8], null],
  },
  berserker: {
    clothing: [
      [6, 4],
      [8, 4],
      [9, 0],
      [7, 3],
    ],
    head: [
      [28, 7],
      [29, 7],
      [30, 7],
      [31, 7],
      [25, 3],
    ],
    weapon: [[49, 0], [48, 0], [50, 0], [43, 6], null],
  },
  ranger: {
    clothing: [
      [9, 5],
      [8, 5],
      [7, 5],
      [6, 5],
    ],
    head: [
      [31, 8],
      [28, 2],
      [31, 5],
      [21, 0],
      null,
    ],
    weapon: [[52, 3], [52, 0], [53, 3], [53, 0], null],
  },
};

/** Вид по умолчанию — первый допустимый набор класса. */
export function defaultLook(classId: string): Appearance {
  const w = WARDROBE[classId] ?? WARDROBE.warrior;
  return {
    base: BASES[0],
    clothing: w.clothing[0],
    head: w.head[0],
    weapon: w.weapon[0],
  };
}

/**
 * Стиль для одного элемента, рисующего героя целиком.
 *
 * Слои — это несколько фонов на одном элементе: в CSS первый в списке лежит
 * сверху, поэтому порядок обратный порядку сборки. Так обходимся без canvas
 * и без вложенных элементов.
 */
export function heroStyle(look: Appearance, scale: number): React.CSSProperties {
  // В CSS первый фон лежит сверху, поэтому порядок обратный порядку сборки.
  const layers = [look.weapon, look.head, look.clothing, look.base].filter(
    Boolean,
  ) as Part[];
  const size = `${SHEET_COLS * STEP * scale}px ${SHEET_ROWS * STEP * scale}px`;
  return {
    width: TILE * scale,
    height: TILE * scale,
    backgroundImage: layers.map(() => `url(${sheetUrl})`).join(", "),
    backgroundPosition: layers
      .map(([c, r]) => `${-c * STEP * scale}px ${-r * STEP * scale}px`)
      .join(", "),
    backgroundSize: layers.map(() => size).join(", "),
    backgroundRepeat: "no-repeat",
    imageRendering: "pixelated",
  };
}
