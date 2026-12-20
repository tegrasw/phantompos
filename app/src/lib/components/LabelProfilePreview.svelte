<!--
  Small live drawing of the label profile in Settings: two die-cut labels on
  their liner, in proportion, with the gap between them, and the size in
  printer dots below. Width and length change smoothly; no motion under
  reduced motion (the tokens drop to zero).
-->
<script lang="ts">
  import type { LabelDpi } from "../backend";
  import { i18n } from "../i18n";

  let {
    widthMm,
    heightMm,
    gapMm,
    dpi,
  }: { widthMm: number; heightMm: number; gapMm: number; dpi: LabelDpi } = $props();

  const t = $derived(i18n.t.settings);

  /** Dots in `mm` millimetres, as the core computes them (8 or 12 dots/mm). */
  function dots(mm: number): number {
    return mm * (dpi === 300 ? 12 : 8);
  }
  const maxWidth = $derived(dpi === 203 ? 832 : 1228);
  const widthDots = $derived(Math.min(Math.max(dots(widthMm), 2), maxWidth));
  const heightDots = $derived(Math.max(dots(heightMm), 1));

  // Drawing box: the liner is 104 mm wide at most; labels keep their ratio.
  const BOX_W = 112;
  const BOX_H = 104;
  const MARGIN = 4;
  const scale = $derived(Math.min((BOX_W - 2 * MARGIN) / 104, (BOX_H - MARGIN) / (heightMm + gapMm + heightMm * 0.35)));
  const w = $derived(widthMm * scale);
  const h = $derived(heightMm * scale);
  const gap = $derived(Math.max(gapMm * scale, gapMm > 0 ? 1.5 : 0));
  const linerW = $derived(w + 2 * MARGIN);
  const x = $derived((BOX_W - linerW) / 2);
</script>

<figure class="preview" aria-label={t.labelPreview(widthMm, heightMm, gapMm)}>
  <svg viewBox="0 0 {BOX_W} {BOX_H}" width={BOX_W} height={BOX_H} aria-hidden="true">
    <rect class="liner" x={x} y="0" width={linerW} height={BOX_H} rx="2" />
    <rect class="label" x={x + MARGIN} y={MARGIN} width={w} height={h} rx="2.5" />
    <rect class="label next" x={x + MARGIN} y={MARGIN + h + gap} width={w} height={h} rx="2.5" />
    <!-- A hint of content on the first label: a title and a barcode. -->
    <rect class="ink" x={x + MARGIN + w * 0.1} y={MARGIN + h * 0.18} width={w * 0.5} height={Math.max(h * 0.1, 1.5)} rx="0.5" />
    {#each [0, 0.06, 0.1, 0.17, 0.21, 0.29, 0.33, 0.4, 0.46, 0.5, 0.58, 0.62] as bar, index (index)}
      <rect class="ink" x={x + MARGIN + w * (0.1 + bar)} y={MARGIN + h * 0.5} width={Math.max(w * (index % 3 === 0 ? 0.03 : 0.015), 0.6)} height={h * 0.32} />
    {/each}
  </svg>
  <figcaption>
    <span class="mm">{widthMm} × {heightMm} {t.mm}</span>
    <span class="dots">{t.labelDots(widthDots, heightDots)}</span>
  </figcaption>
</figure>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-1-5);
    margin: 0;
    padding: var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background:
      radial-gradient(120% 90% at 50% 0%, var(--bg-sunken), transparent 75%),
      var(--bg-surface);
  }
  svg {
    display: block;
    /* The next label runs off the bottom, as on a roll. */
    overflow: hidden;
  }
  .liner {
    fill: color-mix(in srgb, var(--bg-active), var(--accent) 6%);
    stroke: var(--border);
    stroke-width: 0.75;
  }
  .label {
    fill: var(--paper);
    stroke: var(--paper-edge);
    stroke-width: 0.75;
    filter: drop-shadow(0 0.5px 0.75px rgb(0 0 0 / 0.18));
  }
  .label.next {
    opacity: 0.7;
  }
  .ink {
    fill: var(--paper-ink);
  }
  rect {
    transition:
      x var(--dur-base) var(--ease-out),
      y var(--dur-base) var(--ease-out),
      width var(--dur-base) var(--ease-out),
      height var(--dur-base) var(--ease-out);
  }
  figcaption {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 1px;
    font-variant-numeric: tabular-nums;
  }
  .mm {
    color: var(--text);
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    font-weight: 700;
  }
  .dots {
    color: var(--text-tertiary);
    font-size: var(--text-2xs);
  }
</style>
