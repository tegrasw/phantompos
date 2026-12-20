<!--
  One label on the roll: a caption (number, time, size, copies, fidelity,
  save) above the label on its backing paper (liner). The liner shows the
  die-cut label with rounded corners and half of the gap between labels above
  and below it, so labels in a row read as a strip. The bitmap is drawn by
  SheetTiles with the label renderer (one pixel per printer dot, same zoom as
  the receipts). Copies (`^PQ`, PPLB `P`) appear once, with the count and a
  stack of sheets behind. The gap is the label's own (PPLB `Q`) when it has
  one, else the profile's. Barcodes get a button that opens the close-up.

  Fidelity (SPEC "Fidelidade"): the caption has a "Fidelity" button that says
  what is exact and what is approximate, with the label's own notes (fields
  not drawn, guessed fonts, elements outside the label). It is highlighted
  when the label has notes.
-->
<script lang="ts" module>
  import type { Label } from "../backend";

  /** Liner margin beside the label, in millimetres (as on a real roll). */
  const LINER_MARGIN_MM = 2;

  export function dotsPerMm(label: Label): number {
    return label.dpi === 300 ? 12 : 8;
  }

  /** Width of the liner (label plus margins) in dots. */
  export function linerDots(label: Label): number {
    return label.width + 2 * LINER_MARGIN_MM * dotsPerMm(label);
  }

  /** The caption needs this much room even over a narrow label. */
  const MIN_CAPTION_PX = 300;

  /**
   * Width the entry takes on screen, in CSS pixels: the liner, widened for
   * the caption as far as the roll (`available`) allows.
   */
  export function entryPixels(label: Label, zoom: number, available: number): number {
    const liner = linerDots(label) * zoom;
    return Math.max(liner, Math.min(MIN_CAPTION_PX, available));
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import type { ExportFormat, ImageElement } from "../backend";
  import { formatClock } from "../format";
  import { i18n } from "../i18n";
  import { barcodeImage, isLabelBarcode, isLabelText, renderLabelBand } from "../label/render";
  import { duration } from "../motion";
  import { SheetTiles } from "../receipt/tiles";
  import type { LabelItem } from "../roll.svelte";
  import Icon from "./Icon.svelte";
  import Popover from "./Popover.svelte";
  import ReceiptActions from "./ReceiptActions.svelte";

  let {
    item,
    zoom,
    width,
    gapMm,
    onInspect,
    onSave,
  }: {
    item: LabelItem;
    /** CSS pixels per printer dot. */
    zoom: number;
    /** Width of the entry in CSS pixels (`entryPixels`). */
    width: number;
    /** Gap between labels from the label profile, unless the label sets its own. */
    gapMm: number;
    onInspect?: (image: ImageElement, source: string) => void;
    onSave?: (item: LabelItem, format: ExportFormat) => Promise<void>;
  } = $props();

  const t = $derived(i18n.t.label);
  const r = $derived(i18n.t.roll);

  let host: HTMLElement | undefined = $state();
  let tiles: SheetTiles<Label> | null = null;
  let entered = $state(false);
  let infoButton: HTMLButtonElement | undefined = $state();
  let infoOpen = $state(false);

  const label = $derived(item.label);
  const k = $derived(dotsPerMm(label));
  const margin = $derived(LINER_MARGIN_MM * k);
  const gapDots = $derived(label.gap ?? Math.max(0, gapMm) * k);
  const halfGap = $derived(Math.max(1, gapDots / 2));
  const pplb = $derived(item.language === "pplb");
  const radius = $derived(Math.max(2, 1.2 * k * zoom));
  const size = $derived(t.profile(Math.round(label.width / k), Math.round(label.height / k), label.dpi));
  const time = $derived(formatClock(item.completedAt));
  const copies = $derived(Math.max(1, label.copies));
  const barcodes = $derived(label.elements.filter(isLabelBarcode));
  const guessed = $derived(label.elements.filter(isLabelText).filter((e) => e.approximate).length);
  const notes = $derived(label.notes ?? []);
  const flagged = $derived(notes.length + (guessed > 0 ? 1 : 0));
  const source = $derived(t.source(item.id));
  const noteName = (kind: string): string => t.noteKinds[kind] ?? kind;

  onMount(() => {
    if (!host) return;
    tiles = new SheetTiles<Label>(host, host.closest("[data-scroll-root]"), renderLabelBand);
    const frame = requestAnimationFrame(() => (entered = true));
    return () => {
      cancelAnimationFrame(frame);
      tiles?.destroy();
      tiles = null;
    };
  });

  $effect(() => {
    tiles?.set(label, zoom);
  });
</script>

<article class="label-entry" class:entered title={r.receiptTitle(item.peer, item.connectionId)}>
  <header class="meta" style:width="{width}px">
    <span class="number">{r.receiptNumber(item.id)}</span>
    <time class="time">{time}</time>
    <span class="spacer"></span>
    <span class="detail">{size}</span>
    {#if copies > 1}
      <span class="copies" title={t.copiesTitle(copies, pplb ? "P" : "^PQ")}>{t.copies(copies)}</span>
    {/if}
    <button
      type="button"
      class="info"
      class:flagged={flagged > 0}
      bind:this={infoButton}
      aria-haspopup="dialog"
      aria-expanded={infoOpen}
      title={t.fidelityTitle}
      onclick={() => (infoOpen = !infoOpen)}
    >
      <Icon name="info" size={12} />
      <span>{flagged > 0 ? `${t.fidelity} · ${flagged}` : t.fidelity}</span>
    </button>
    {#if onSave}
      <ReceiptActions
        id={item.id}
        kind="label"
        language={item.language}
        width={label.width}
        height={label.height}
        onSave={(format) => onSave(item, format)}
      />
    {/if}
  </header>

  <div
    class="liner"
    style:width="{linerDots(label) * zoom}px"
    style:padding="{halfGap * zoom}px {margin * zoom}px"
    style:--radius="{radius}px"
  >
    {#if copies > 1}
      <div class="stack" aria-hidden="true"></div>
    {/if}
    <div
      class="label"
      style:width="{label.width * zoom}px"
      style:height="{(entered ? label.height : label.height * 0.96) * zoom}px"
      role="img"
      aria-label={t.sheetLabel(item.id, size, copies)}
    >
      <div class="bitmap" bind:this={host}></div>
      {#if barcodes.length > 0 && onInspect}
        <div class="codes">
          {#each barcodes as code, i (i)}
            {@const image = barcodeImage(code)}
            <button
              type="button"
              class="code"
              style:left="{code.x * zoom}px"
              style:top="{code.y * zoom}px"
              style:width="{code.width * zoom}px"
              style:height="{code.height * zoom}px"
              aria-label={i18n.t.code.inspect(i18n.t.code.kinds.barcode ?? "barcode")}
              title={`${i18n.t.code.inspect(i18n.t.code.kinds.barcode ?? "barcode")}: ${code.value}`}
              onclick={() => onInspect?.(image, `${source} · ${code.value}`)}
            >
              <span class="badge" aria-hidden="true"><Icon name="zoom" size={12} /></span>
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</article>

{#if infoOpen && infoButton}
  <Popover anchor={infoButton} align="end" label={t.fidelityTitle} onClose={() => (infoOpen = false)}>
    <div class="fidelity" in:fade={{ duration: duration("fast") }}>
      <p class="fidelity-title">{t.fidelityTitle}</p>
      <p class="line exact"><Icon name="check" size={12} />{t.fidelityExact}</p>
      <p class="line approx"><Icon name="info" size={12} />{pplb ? t.fidelityLettersPplb : t.fidelityLetters}</p>
      {#if flagged > 0}
        <p class="notes-heading caps-label">{t.notesHeading(flagged)}</p>
        <ul class="notes">
          {#if guessed > 0}
            <li><span class="kind">{noteName("approximateFont")}</span><span class="text">{t.approximateText(guessed)}</span></li>
          {/if}
          {#each notes as note, i (i)}
            <li><span class="kind">{noteName(note.kind)}</span><span class="text">{note.detail}</span></li>
          {/each}
        </ul>
      {/if}
    </div>
  </Popover>
{/if}

<style>
  .label-entry {
    --meta-h: 28px;
    display: flex;
    flex-direction: column;
    align-items: center;
    flex: none;
    margin-bottom: 18px;
  }

  /* Caption ---------------------------------------------------------------- */
  .meta {
    display: flex;
    align-items: center;
    gap: var(--space-1-5);
    height: var(--meta-h);
    min-width: 0;
    max-width: 100%;
    padding: 0 2px var(--space-1-5);
    font-family: var(--font-mono);
    font-size: var(--text-2xs);
    color: var(--text-tertiary);
    white-space: nowrap;
    overflow: hidden;
    font-variant-numeric: tabular-nums;
  }
  .number {
    color: var(--text-secondary);
    font-weight: 700;
  }
  .spacer {
    flex: 1;
  }
  /* A narrow roll drops the time first, then shortens the size. */
  .time,
  .detail {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .time {
    flex-shrink: 4;
  }
  .detail {
    flex-shrink: 1;
  }
  .number,
  .copies,
  .info,
  .meta > :global(*:last-child) {
    flex-shrink: 0;
  }
  .copies {
    padding: 0 var(--space-1-5);
    border-radius: var(--radius-pill);
    background: var(--accent-soft);
    color: var(--accent-text, var(--accent));
    font-weight: 700;
    line-height: 16px;
  }
  .info {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 var(--space-1-5);
    border: 1px solid transparent;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--text-tertiary);
    font: inherit;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }
  .info:hover,
  .info[aria-expanded="true"] {
    background: var(--bg-hover);
    color: var(--text-secondary);
  }
  .info.flagged {
    border-color: var(--border);
    color: var(--text-secondary);
  }
  .info:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }

  /* Liner and label ------------------------------------------------------- */
  .liner {
    position: relative;
    box-sizing: border-box;
    display: flex;
    justify-content: center;
    background:
      linear-gradient(90deg, rgb(0 0 0 / 0.05), transparent 12%, transparent 88%, rgb(0 0 0 / 0.05)),
      var(--liner);
    box-shadow:
      var(--paper-shadow),
      inset 0 0 0 1px var(--liner-edge);
    border-radius: 2px;
  }
  .stack {
    position: absolute;
    inset: 0;
    translate: 4px 4px;
    z-index: -1;
    border-radius: 2px;
    background: var(--liner);
    box-shadow:
      inset 0 0 0 1px var(--liner-edge),
      4px 4px 0 -1px color-mix(in srgb, var(--liner) 80%, transparent),
      4px 4px 0 0 var(--liner-edge);
    opacity: 0.9;
  }
  .label {
    position: relative;
    flex: none;
    overflow: hidden;
    border-radius: var(--radius);
    background-color: var(--paper);
    background-image: var(--paper-grain);
    background-size: 180px 180px;
    box-shadow:
      0 0 0 1px var(--paper-edge),
      0 1px 2px rgb(0 0 0 / 0.12);
    transition: height var(--dur-slow) var(--ease-out);
  }
  .bitmap {
    position: absolute;
    inset: 0;
  }
  .bitmap :global(canvas) {
    position: absolute;
    left: 0;
    display: block;
    image-rendering: var(--receipt-rendering, pixelated);
  }

  .label-entry .liner {
    opacity: 0;
    translate: 0 -6px;
    transition:
      opacity var(--dur-slow) var(--ease-out),
      translate var(--dur-slow) var(--ease-out);
  }
  .label-entry.entered .liner {
    opacity: 1;
    translate: none;
  }

  /* Barcode close-up buttons ---------------------------------------------- */
  .codes {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  .code {
    position: absolute;
    padding: 0;
    border: 0;
    border-radius: 3px;
    background: transparent;
    cursor: zoom-in;
    pointer-events: auto;
  }
  .code::before {
    content: "";
    position: absolute;
    inset: -5px;
    border-radius: 6px;
    box-shadow:
      0 0 0 1.5px var(--paper-accent),
      0 0 0 5px color-mix(in srgb, var(--paper-accent) 14%, transparent);
    opacity: 0;
    transition: opacity var(--dur-fast) var(--ease-out);
  }
  .code:focus-visible {
    outline: none;
  }
  .badge {
    position: absolute;
    top: -11px;
    right: -11px;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--paper-accent);
    color: #fff;
    box-shadow: 0 2px 6px rgb(0 0 0 / 0.25);
    opacity: 0;
    transform: scale(0.6);
    transition:
      opacity var(--dur-fast) var(--ease-out),
      transform var(--dur-base) var(--ease-out);
  }
  .code:hover::before,
  .code:focus-visible::before,
  .code:hover .badge,
  .code:focus-visible .badge {
    opacity: 1;
  }
  .code:hover .badge,
  .code:focus-visible .badge {
    transform: none;
  }

  /* Fidelity popover -------------------------------------------------------- */
  .fidelity {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    width: min(340px, calc(100vw - 32px));
    padding: var(--space-3);
    font-size: var(--text-xs);
    line-height: 1.45;
    color: var(--text-secondary);
  }
  .fidelity-title {
    margin: 0;
    color: var(--text);
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
  }
  .line {
    display: grid;
    grid-template-columns: 14px 1fr;
    gap: var(--space-1-5);
    margin: 0;
  }
  .line :global(.icon) {
    margin-top: 2px;
  }
  .exact :global(.icon) {
    color: var(--accent);
  }
  .approx :global(.icon) {
    color: var(--text-tertiary);
  }
  .notes-heading {
    margin: var(--space-1) 0 0;
  }
  .notes {
    display: flex;
    flex-direction: column;
    gap: var(--space-1-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .notes li {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: var(--space-1-5) var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--bg-sunken);
  }
  .kind {
    color: var(--text);
    font-weight: var(--weight-medium);
  }
  .text {
    font-family: var(--font-mono);
    font-size: var(--text-2xs);
    overflow-wrap: anywhere;
  }

  @media (prefers-reduced-motion: reduce) {
    .label-entry .liner {
      transition: none;
      translate: none;
    }
  }
</style>
