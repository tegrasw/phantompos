// Label renderer: draws a Label (core's model, in printer dots) onto a canvas
// whose bitmap is exactly one pixel per dot, reduced to two colours like the
// receipt renderer (same threshold, same font, same 1-bit barcode overlay).
//
// Text: the Zebra resident fonts are proprietary bitmaps, so each character
// is drawn with the receipt font inside its exact cell (SPEC "Fidelidade":
// the cell is exact, the letter shape is approximate). The glyph is stretched
// so its advance fills the cell width and its capital height reaches from the
// cell's baseline to the top of the cell; descenders use the rest of the
// cell. Wide cells are drawn in the bold weight, as the resident fonts are.
// Reverse text (PPLB `A ... R`) is white letters on a black band covering
// the field's width and height.
//
// Boxes (`^GB`): the outline lies inside the box's width and height; a
// thickness of half the shorter side or more fills it. Rounded corners use
// radius rounding / 8 x (shorter side / 2), as the guide gives it. A white
// box draws paper over what is under it (elements are drawn in order).
// Barcodes are written dot for dot after the threshold.

import type { ImageElement, Label, LabelBarcodeElement, LabelBoxElement, LabelElement, LabelTextElement } from "../backend";
import { overlayImage } from "../receipt/images";
import { RECEIPT_FONT_STACK } from "../receipt/font";
import { EXPORT_COLORS, SCREEN_COLORS, threshold, type RenderColors } from "../receipt/render";

const DRAW_INK = "#000";
const DRAW_PAPER = "#fff";
/** JetBrains Mono: advance 0.6 em, capital height 0.73 em. */
const ADVANCE_EM = 0.6;
const CAP_EM = 0.73;
/** Cells at least this wide use the bold weight. */
const BOLD_FROM_DOTS = 8;
/** A glyph can reach this far outside its cell (accents above capitals). */
const OVERFLOW = 0.5;

const num = (value: unknown): value is number => typeof value === "number" && Number.isFinite(value);

export function isLabelText(element: LabelElement): element is LabelTextElement {
  const e = element as Partial<LabelTextElement>;
  return (
    e.type === "text" &&
    num(e.x) &&
    num(e.y) &&
    num(e.charWidth) &&
    num(e.charHeight) &&
    num(e.advance) &&
    num(e.baseline) &&
    typeof e.text === "string" &&
    e.charWidth > 0 &&
    e.charHeight > 0
  );
}

export function isLabelBox(element: LabelElement): element is LabelBoxElement {
  const e = element as Partial<LabelBoxElement>;
  return e.type === "box" && num(e.x) && num(e.y) && num(e.width) && num(e.height) && num(e.thickness);
}

export function isLabelBarcode(element: LabelElement): element is LabelBarcodeElement {
  const e = element as Partial<LabelBarcodeElement>;
  return (
    e.type === "barcode" &&
    num(e.x) &&
    num(e.y) &&
    num(e.width) &&
    num(e.height) &&
    e.width >= 1 &&
    e.height >= 1 &&
    e.width * e.height <= 4096 * 4096 &&
    typeof e.data === "string"
  );
}

/** A barcode as the receipt image element the bitmap helpers expect. */
export function barcodeImage(barcode: LabelBarcodeElement): ImageElement {
  return {
    type: "image",
    kind: "barcode",
    x: barcode.x,
    y: barcode.y,
    width: barcode.width,
    height: barcode.height,
    advance: 0,
    data: barcode.data,
  };
}

const images = new WeakMap<LabelBarcodeElement, ImageElement>();
function imageOf(barcode: LabelBarcodeElement): ImageElement {
  let image = images.get(barcode);
  if (!image) {
    image = barcodeImage(barcode);
    images.set(barcode, image);
  }
  return image;
}

/** Draws paper rows `[top, top + rows)` of the label into `canvas`. */
export function renderLabelBand(
  canvas: HTMLCanvasElement | OffscreenCanvas,
  label: Label,
  top: number,
  rows: number,
  colors: RenderColors = SCREEN_COLORS,
): void {
  const width = Math.max(1, Math.round(label.width));
  const height = Math.max(1, Math.ceil(rows));
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
  const ctx = canvas.getContext("2d", { willReadFrequently: true }) as CanvasRenderingContext2D | null;
  if (!ctx) return;

  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalAlpha = 1;
  ctx.globalCompositeOperation = "source-over";
  ctx.fillStyle = DRAW_PAPER;
  ctx.fillRect(0, 0, width, height);
  ctx.textAlign = "center";
  ctx.textBaseline = "alphabetic";

  const bottom = top + height;
  const barcodes: ImageElement[] = [];
  for (const element of label.elements) {
    if (isLabelBarcode(element)) {
      if (element.y < bottom && element.y + element.height > top) barcodes.push(imageOf(element));
    } else if (isLabelBox(element)) {
      if (element.y < bottom && element.y + element.height > top) drawBox(ctx, element, top);
    } else if (isLabelText(element)) {
      const reach = element.charHeight * OVERFLOW;
      if (element.y + element.charHeight + reach > top && element.y - reach < bottom) drawText(ctx, element, top);
    }
  }

  threshold(ctx, width, height, colors, (pixels) => {
    for (const image of barcodes) overlayImage(pixels, width, top, height, image, colors.ink);
  });
}

/** The whole label on a new canvas (black on white). */
export function renderLabel(label: Label, colors: RenderColors = EXPORT_COLORS): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  renderLabelBand(canvas, label, 0, label.height, colors);
  return canvas;
}

function drawBox(ctx: CanvasRenderingContext2D, box: LabelBoxElement, top: number): void {
  const w = Math.max(0, box.width);
  const h = Math.max(0, box.height);
  if (w === 0 || h === 0) return;
  const shorter = Math.min(w, h);
  const radius = (Math.min(8, Math.max(0, box.rounding ?? 0)) / 8) * (shorter / 2);
  const t = Math.max(1, box.thickness);
  const x = box.x;
  const y = box.y - top;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.fillStyle = box.color === "white" ? DRAW_PAPER : DRAW_INK;
  ctx.beginPath();
  roundRect(ctx, x, y, w, h, radius);
  if (t * 2 < shorter) roundRect(ctx, x + t, y + t, w - 2 * t, h - 2 * t, Math.max(0, radius - t));
  ctx.fill("evenodd");
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number): void {
  if (r <= 0) {
    ctx.rect(x, y, w, h);
    return;
  }
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

function drawText(ctx: CanvasRenderingContext2D, text: LabelTextElement, top: number): void {
  const em = text.charWidth / ADVANCE_EM;
  const weight = text.charWidth >= BOLD_FROM_DOTS ? 700 : 400;
  const font = `${weight} ${em}px ${RECEIPT_FONT_STACK}`;
  // Capital height = baseline (from the top of the cell).
  const sy = Math.max(text.baseline, 1) / (CAP_EM * em);
  const baseline = text.y - top + text.baseline;
  ctx.font = font;
  if (text.reverse) {
    ctx.fillStyle = DRAW_INK;
    ctx.fillRect(text.x, text.y - top, text.width, text.height);
  }
  ctx.fillStyle = text.reverse ? DRAW_PAPER : DRAW_INK;
  let column = 0;
  for (const char of text.text) {
    const x = text.x + column * text.advance;
    column++;
    const cp = char.codePointAt(0) ?? 0x20;
    if (cp === 0x20 || cp === 0xa0) continue;
    const fit = Math.min(1, (em * ADVANCE_EM) / glyphWidth(ctx, font, char));
    ctx.setTransform(fit, 0, 0, sy, x + text.charWidth / 2, baseline);
    ctx.fillText(char, 0, 0);
  }
  ctx.setTransform(1, 0, 0, 1, 0, 0);
}

const widths = new Map<string, number>();

function glyphWidth(ctx: CanvasRenderingContext2D, font: string, char: string): number {
  const key = `${font}|${char}`;
  let width = widths.get(key);
  if (width === undefined) {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    width = Math.max(1, ctx.measureText(char).width);
    if (widths.size > 4096) widths.clear();
    widths.set(key, width);
  }
  return width;
}
