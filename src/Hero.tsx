import { heroStyle, type Appearance } from "./sprites";
import { SPRITE_SCALE } from "./scale";

/**
 * Фигурка героя.
 *
 * Масштаб задаётся не произвольно, а множителем от базового пикселя
 * интерфейса — и только целым. Дробное масштабирование даёт мыло и рваные
 * края, а пиксельный стиль на этом разваливается.
 */
export default function Hero({
  look,
  scale = SPRITE_SCALE,
}: {
  look: Appearance;
  scale?: number;
}) {
  return <div className="hero" style={heroStyle(look, scale)} aria-hidden />;
}
