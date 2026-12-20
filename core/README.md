# phantompos-core

ESC/POS parser and receipt model for PhantomPOS, and (module `zpl`, stage 7)
the ZPL parser and label model. No network, disk, Tokio or Tauri: bytes in,
typed commands and a receipt or label model out, all serializable to JSON
with `serde`. ZPL is described in [ZPL](#zpl) at the end.

## Usage (one `Session` per connection)

The backend drives a `Session`: parser + receipt builder + status replies.

```rust
use phantompos_core::{ParserConfig, PrinterStatus, ReceiptConfig, Session, SessionEvent};

let mut session = Session::new(ParserConfig::default(), ReceiptConfig::default(), status);

// Every socket read, with the current simulated state:
let out = session.feed(&chunk, status);
// out.commands: Vec<DecodedCommand> for the log (discarded ones included)
for event in out.events {                   // stream order
    match event {
        SessionEvent::ReceiptCompleted { receipt, end } => { /* closed by a cut */ }
        SessionEvent::DrawerKick(kick) => { /* ESC p or DLE DC4 1; set drawerOpen */ }
        SessionEvent::Reply(reply) => { /* write reply.reply.bytes to the socket */ }
    }
}
// out.suppressed: Some(Suppressed { reason, bytes }) when data was discarded
let update = session.take_update();          // in-progress receipt, if changed

// The shared state changed (UI switch, another connection's kick):
if let Some(asb) = session.status_changed(new_status) { /* write asb.reply.bytes */ }

// Connection closed: flushed commands, events, and the pending receipt.
let tail = session.finish(status);
```

`end` is the stream offset just after the receipt (the end of its cut
command, or the stream length when `finish` closed it). A receipt owns the
bytes `[previous receipt's end (or 0), end)`, which is what the app exports
as its `.bin`: everything the host sent in between, including status
requests, empty cuts (a cut with nothing on paper closes no receipt) and data
discarded in an error state. Bytes after the last receipt belong to none when
the stream ends without content. Replaying a range alone reproduces the
receipt when it does not depend on state set by an earlier receipt (styles,
code page, line spacing: a cut is not a reset); the first receipt of a stream
always replays exactly (`tests/receipt_slices.rs`).

`set_paper`, `paper`, `snapshot` and `take_update` pass through to the
builder. The lower-level API below still works on its own (no status).

### Parser and builder

```rust
use phantompos_core::{Effect, Parser, ParserConfig, ReceiptBuilder, ReceiptConfig};

let mut parser = Parser::new(ParserConfig::default()); // default code page CP437
let mut builder = ReceiptBuilder::new(ReceiptConfig::default()); // 80 mm, CR ignored

// Every socket read:
let batch = parser.feed(&chunk);            // Vec<DecodedCommand>, may be empty
builder.set_paper(current_paper);           // optional; see below
for effect in builder.apply_all(&batch) {   // the same batch goes to the command log
    match effect {
        Effect::ReceiptCompleted(receipt) => { /* closed by a cut; receipt.cut is Some */ }
        Effect::DrawerKick(kick) => { /* kick.pin (2 | 5), kick.on_ms, kick.off_ms */ }
    }
}
if let Some(in_progress) = builder.take_update() { /* changed and non-empty; cut None */ }

// Connection closed:
let tail = parser.finish();                 // pending text / incomplete command
let effects = builder.apply_all(&tail);
let last = builder.finish();                // Option<Receipt>, cut None; None if empty
```

`ReceiptBuilder` API:

| Method | What |
| --- | --- |
| `apply(&Command) -> Option<Effect>` | One command; a cut or drawer kick may produce an effect. |
| `apply_all(batch) -> Vec<Effect>` | Every command of a batch, effects in stream order. |
| `take_update() -> Option<Receipt>` | The in-progress receipt if it changed since the last call and has something on paper. |
| `snapshot() -> Option<Receipt>` | The in-progress receipt (`cut: null`), `None` if nothing is on paper. |
| `finish() -> Option<Receipt>` | End of stream: prints the pending line and closes the receipt with `cut: null`. The builder stays usable. |
| `set_paper(PaperProfile)` / `paper()` | Paper for receipts started from now on; a receipt with content keeps its paper and the change applies after it closes. |
| `is_empty()` | Nothing printed and nothing in the print buffer. |

`Effect` is `ReceiptCompleted(Receipt)` or `DrawerKick(DrawerKick)`; the
backend never needs to look at commands. `parse(bytes, config)` and
`render(commands, config) -> RenderOutput { receipts, drawer_kicks }` do
everything in one call.

Receipts: a cut closes the current receipt and starts a new one with the same
printer settings (a cut is not a reset). A receipt with nothing on it (zero
height) is never produced. Only the paper is a receipt: text still in the
print buffer (no `LF` yet) is not in snapshots; it is printed by `finish()`.

Text is emitted only when a non-printable byte arrives, after 4096 bytes, or on
`finish()`, so the output never depends on how the stream was split.

Commands with binary data (`GS v 0`, `GS ( k`, `GS ( L`, `GS 8 L`, `ESC *`,
`GS *`, `GS k`) are framed by the lengths they declare and emitted once
complete; their data never leaks into the receipt as text. Memory is bounded:
a payload over `MAX_PAYLOAD` (1 MiB) is not stored; its command is emitted
with the header only and the data follows as `skippedData` items of at most
`SKIP_CHUNK` (64 KiB) bytes. `Parser::pending_bytes()` reports what the parser
holds.

## Command log JSON

Every log item:

```json
{ "offset": 0, "bytes": [27, 69, 1], "command": { "type": "setBold", "enabled": true } }
```

- `offset`: position of the first byte in the connection stream (u64).
- `bytes`: the exact bytes; concatenating all items reproduces the stream.
- `command.type`: one of the variants below. Other keys are the fields.
  `null` means the parameter is outside the Epson range: the command is
  logged and has no effect on the receipt.

| `type` | Fields | Bytes |
| --- | --- | --- |
| `text` | `text`: string (decoded with the active code page) | 0x20-0xFF |
| `initialize` | - | `ESC @` |
| `lineFeed` | - | `LF` |
| `carriageReturn` | - | `CR` |
| `horizontalTab` | - | `HT` |
| `feedLines` | `lines`: 0-255 | `ESC d n` |
| `feedDots` | `dots`: 0-255 | `ESC J n` |
| `resetLineSpacing` | - | `ESC 2` |
| `setLineSpacing` | `dots`: 0-255 | `ESC 3 n` |
| `setBold` | `enabled`: bool | `ESC E n` |
| `setUnderline` | `mode`: `"off"` \| `"oneDot"` \| `"twoDots"` \| null | `ESC - n` |
| `setReverse` | `enabled`: bool | `GS B n` |
| `setFont` | `font`: `"a"` \| `"b"` \| `"c"` \| `"d"` \| `"e"` \| `"specialA"` \| `"specialB"` \| null | `ESC M n` |
| `setCharacterSize` | `width`: 1-8 \| null, `height`: 1-8 \| null | `GS ! n` |
| `setPrintMode` | `font`: `"a"` \| `"b"`, `bold`, `doubleHeight`, `doubleWidth`, `underline`: bool | `ESC ! n` |
| `setAlignment` | `alignment`: `"left"` \| `"center"` \| `"right"` \| null | `ESC a n` |
| `setCodePage` | `page`: 0-255 (the `n`), `codePage`: `"cp437"` \| `"cp850"` \| `"cp860"` \| `"windows1252"` \| `"cp858"` \| null | `ESC t n` |
| `setInternationalCharset` | `n`: 0-255 | `ESC R n` |
| `cut` | `mode`: `"full"` \| `"partial"` \| null, `function`: `"a"` \| `"b"` \| `"c"` \| `"d"` \| null, `feed`: 0-255 \| null | `GS V m [n]`, `ESC i`, `ESC m` |
| `drawerKick` | `pin`: 2 \| 5 \| null, `onMs`: 0-510, `offMs`: 0-510 | `ESC p m t1 t2` |
| `realTimeStatus` | `n`: 0-255, `a`: 0-255 \| null, `status`: `"printer"` \| `"offlineCause"` \| `"errorCause"` \| `"rollPaperSensor"` \| `"inkA"` \| `"inkB"` \| `"peeler"` \| `"interface"` \| `"dmd"` \| null | `DLE EOT n [a]` |
| `transmitStatus` | `n`: 0-255 | `GS r n` |
| `setAutomaticStatusBack` | `n`: 0-255, `drawer`, `onlineOffline`, `error`, `rollPaperSensor`, `panelSwitch`: bool | `GS a n` |
| `realTimeRequest` | `n`: 0-255, `request`: `"feedButton"` \| `"recoverAndRestart"` \| `"recoverAndClear"` \| null | `DLE ENQ n` |
| `realTimePulse` | `pin`: 2 \| 5 \| null, `onMs`, `offMs`: `t` x 100 | `DLE DC4 1 m t` |
| `powerOff` | `valid`: bool | `DLE DC4 2 a b` |
| `soundBuzzer` | `a`, `n`, `r`, `t1`, `t2`: 0-255 | `DLE DC4 3 a n r t1 t2` |
| `transmitSpecifiedStatus` | `m`: 0-255 | `DLE DC4 7 m` |
| `clearBuffers` | `valid`: bool | `DLE DC4 8 d1...d7` |
| `rasterImage` | `mode`: `"normal"` \| `"doubleWidth"` \| `"doubleHeight"` \| `"quadruple"` \| null, `width` (dots, `x` x 8), `height` (dots), `bytesExpected` | `GS v 0 m xL xH yL yH d...` |
| `setQrModel` | `model`: `"model1"` \| `"model2"` \| `"micro"` \| null | `GS ( k` cn 49 fn 65 |
| `setQrModuleSize` | `size`: 1-16 \| null | `GS ( k` cn 49 fn 67 |
| `setQrErrorCorrection` | `level`: `"l"` \| `"m"` \| `"q"` \| `"h"` \| null | `GS ( k` cn 49 fn 69 |
| `qrStoreData` | `length` (data bytes), `valid`: bool | `GS ( k` cn 49 fn 80 |
| `qrPrint` | - | `GS ( k` cn 49 fn 81 |
| `qrRequestSize` | - (no reply yet) | `GS ( k` cn 49 fn 82 |
| `setBarcodeHeight` | `dots`: 1-255 \| null | `GS h n` |
| `setBarcodeWidth` | `module`: 2-6 \| null | `GS w n` |
| `setHriPosition` | `position`: `"none"` \| `"above"` \| `"below"` \| `"both"` \| null | `GS H n` |
| `setHriFont` | `font`: as `setFont` | `GS f n` |
| `barcode` | `symbology`, `function`: `"a"` \| `"b"` \| null, `data`: string, `valid`: bool, `problem`: string \| null | `GS k m ...` |
| `unsupportedImage` | `command`: string (e.g. `"GS ( L fn=112"`), `length` | `ESC *`, `GS ( L`, `GS 8 L`, `GS *`, `GS /`, `FS p`, `GS ( k` other than QR |
| `skippedData` | `length` | data of a payload over 1 MiB |
| `unknown` | `reason`: `"unsupportedCommand"` \| `"controlCharacter"` \| `"incomplete"` | anything else |

`cut`: `GS V` functions A (`m` 0/48 full, 1/49 partial), B (65 full, 66
partial: feed `n` dots, then cut), C (97/98: preset cutting position + `n`) and
D (103/104: feed `n`, cut, reverse feed); `feed` is `n` for B-D and null for A.
`ESC i` and `ESC m` are obsolete partial cuts (one and three points left uncut
in the Epson reference) and log as `{ mode: "partial", function: "a" }`. An `m`
outside that list is consumed as `GS V m` with every field null and ignored.
A cut is executed only at the beginning of a line: with data in the print
buffer it is logged and ignored (Epson notes for `GS V`). C is drawn as B; the
head-to-cutter distance is not modelled.

`barcode`: `symbology` is `"upcA"`, `"upcE"`, `"ean13"`, `"ean8"`, `"code39"`,
`"itf"`, `"codabar"`, `"code93"`, `"code128"` (drawn), or `"gs1128"`,
`"gs1DataBarOmnidirectional"`, `"gs1DataBarTruncated"`,
`"gs1DataBarLimited"`, `"gs1DataBarExpanded"`, `"code128Auto"` (logged with
`problem: "unsupportedSymbology"`), or null for an `m` in neither table
(`GS k m` only, `problem: "unknownSymbology"`). Function A (`m` 0-6) reads up
to NUL, at most 255 bytes (`"missingTerminator"` beyond); function B (`m`
65-79) reads `n` bytes. `data` is printable ASCII as is, other bytes as `\xNN`
and `\` as `\\`. Other `problem` values: `"invalidLength"`,
`"invalidCharacter"`, `"invalidStartStop"` (CODABAR), `"invalidNumberSystem"`
and `"notCompressible"` (UPC-E). UPC/EAN check digits are computed when
missing and printed as sent otherwise (the printer does not check them).
CODE128 data starts with `{A`, `{B` or `{C`; `{S` is SHIFT, `{1`-`{4` FNC1-4,
`{{` is `{`; in code set C each byte is a value 0-99. Encoding rules are in
`src/barcode.rs`.

QR Code: `qrStoreData` with `valid: false` (`m` not 48 or length outside
4-7092) stores nothing. Malformed QR functions (wrong `pL`) log as
`unsupportedImage`. Defaults: model 2, module 3 dots, level L.

`drawerKick`: `m` 0/48 is connector pin 2, 1/49 pin 5 (else `pin: null`, no
pulse). ON time is `t1 x 2` ms; OFF time is `t2 x 2` ms, or the ON time when
`t2 < t1` (reference note).

`unknown` reasons:

- `unsupportedCommand`: a prefix (`ESC`, `GS`, `DLE`, `FS`) and a command byte
  not implemented yet. Only those two bytes are consumed; parameters that
  follow are parsed as ordinary data until their stage implements them.
  Exceptions: every `GS ( x`, `ESC ( x` and `FS ( x` is consumed whole, by its
  `pL pH`; `GS v` not followed by `0`, `GS 8 x` other than `GS 8 L` and
  `DLE DC4 fn` with `fn` not 1, 2, 3, 7 or 8 take three bytes.
- `controlCharacter`: a lone byte 0x00-0x1F that is not a command (the
  printer ignores it).
- `incomplete`: the stream ended inside a command.

## Receipt JSON

```json
{
  "paper": "80mm", "width": 576, "height": 120, "cut": "full",
  "elements": [
    { "type": "line", "y": 0, "height": 24, "baseline": 21, "advance": 30,
      "alignment": "center", "contentWidth": 72,
      "spans": [
        { "text": "center", "x": 252, "y": 0, "width": 72, "columns": 6,
          "charWidth": 12, "charHeight": 24,
          "style": { "font": "a", "bold": false, "underline": "off", "reverse": false,
                     "widthMultiplier": 1, "heightMultiplier": 1 } }
      ] }
  ]
}
```

Images (`GS v 0`, QR Codes, barcodes) are `image` elements:

```json
{ "type": "image", "kind": "barcode", "x": 193, "y": 24, "width": 190,
  "height": 50, "advance": 50, "data": "<base64>" }
```

`kind` is `"raster"`, `"qrCode"` or `"barcode"`. `data` is standard base64
(with padding) of the bitmap rows, top to bottom, each `ceil(width / 8)` bytes,
most significant bit first, 1 = black dot; scaling (raster mode, QR module
size, `GS w`, `GS h`) is already applied. `x` includes the `ESC a` alignment
and `x + width` never exceeds the paper (raster images are clipped; barcodes
and QR Codes that do not fit are not printed). `advance` equals `height`. The
HRI of a barcode (`GS H`, font `GS f`) is ordinary `line` elements, one span
centred on the bars, above and/or below the image.

`cut` is how the receipt ended: `"full"` or `"partial"` (the cut that closed
it), or `null` when it was closed by the end of the stream or is still in
progress. All sizes are printer dots. A line starts at `y` and the next element at
`y + advance`; `span.x` already includes the alignment offset; `span.y` is the
top of the character cells inside the line (characters share the baseline).
`underline` is the effective one (never drawn under reverse text). Blank feeds
are lines with no spans. Fonts: A is 12x24 (baseline 21), B is 9x17
(baseline 16); paper is 384 dots (58 mm) or 576 dots (80 mm).

Drawer kick effect (`DrawerKick`): `{ "pin": 2, "onMs": 100, "offMs": 100 }`.

Layout rules and deliberate deviations from the Epson reference are documented
in `src/receipt.rs` and `src/parser.rs`.

## Status

Status requests are answered from the simulated state `PrinterStatus`:

```json
{ "paperOut": false, "coverOpen": false, "offline": false, "drawerOpen": false }
```

`PrinterStatusPatch` is the same object with every field optional (a partial
update; unknown fields are rejected). A reply (`StatusReply`):

```json
{ "kind": "realTime", "bytes": [26], "flags": ["offline", "drawerLow"] }
```

- `kind`: `"realTime"` (`DLE EOT`, `DLE DC4 7 1`, `DLE DC4 8`), `"transmit"`
  (`GS r`) or `"automatic"` (ASB).
- `flags`: the conditions the bytes report as active, decoded from the bits,
  in this order of the byte(s). Vocabulary: `online` / `offline`,
  `drawerHigh` / `drawerLow` (kick-out connector pin 3; HIGH = drawer open
  in PhantomPOS), `coverOpen` / `coverClosed`, `paperPresent` / `paperEnd`
  (roll paper end sensor), `paperAdequate` / `paperNearEnd` (near-end
  sensor), `paperEndStop` (printing stopped at a paper end, `DLE EOT 2`),
  `noError` or any of `recoverableError`, `autocutterError`,
  `unrecoverableError`, `autoRecoverableError` (`DLE EOT 3`, ASB),
  `errorOccurred` (`DLE EOT 2` bit 6), `waitingForOnlineRecovery`,
  `feedButtonPressed`, `paperFedByButton` (never simulated),
  `buffersCleared` (`DLE DC4 8` Clear response `37 25 00`), and for the ZPL
  `~HS` reply `paused` and `partialFormat` (see "ZPL status" below).

Replies per request and state (hex). Generated from the code by
`tests/status_table.rs`; pages are under
<https://download4.epson.biz/sec_pubs/pos/reference_en/escpos/>.

<!-- status-table:start -->
| Request | Epson page | Normal | Drawer open | Paper out | Cover open | Offline | Cover open + paper out | All four |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `DLE EOT 1` printer | `dle_eot.html` | `12` | `16` | `1A` | `1A` | `1A` | `1A` | `1E` |
| `DLE EOT 2` offline cause | `dle_eot.html` | `12` | `12` | `32` | `16` | `12` | `36` | `36` |
| `DLE EOT 3` error cause | `dle_eot.html` | `12` | `12` | `12` | `12` | `12` | `12` | `12` |
| `DLE EOT 4` roll paper sensor | `dle_eot.html` | `12` | `12` | `72` | `12` | `12` | `72` | `72` |
| `GS r 1` / `GS r 49` paper sensor | `gs_lr.html` | `00` | `00` | `0C` | `00` | `00` | `0C` | `0C` |
| `GS r 2` / `GS r 50` drawer connector | `gs_lr.html` | `00` | `01` | `00` | `00` | `00` | `00` | `01` |
| ASB (`GS a`), `DLE DC4 7 1` | `gs_la.html, dle_dc4_fn7.html` | `10 00 00 00` | `14 00 00 00` | `18 00 0C 00` | `38 00 00 00` | `18 00 00 00` | `38 00 0C 00` | `3C 00 0C 00` |
<!-- status-table:end -->

Mapping (details and reference inconsistencies in `src/status.rs`): cover
open, paper out and the offline switch all make the printer offline; cover
open sets the cover bit (`DLE EOT 2` bit 2, ASB byte 1 bit 5); paper out sets
the roll paper end sensor (`DLE EOT 4` bits 5-6, `GS r 1` bits 2-3, ASB byte
3 bits 2-3) and "printing stops due to a paper-end" (`DLE EOT 2` bit 5); the
offline switch sets no cause. The near-end sensor, the feed button and every
error are never active. Reserved bits are 0.

Not answered (logged only): `DLE EOT` 7/8/18 (ink, peeler, interface, DM-D:
not on this printer) and any `n`/`a` outside the reference, `GS r 4`/`52`
(ink) and other `n`, `DLE DC4 7` with `m` other than 1, `DLE DC4 2`
(power-off notice), `DLE DC4 3` (buzzer), `DLE ENQ` (it acts only on a
recoverable error, never simulated).

**Automatic Status Back** (`GS a n`, per connection): any of bits 0
(drawer), 1 (online/offline), 2 (error), 3 (roll paper sensor), 6 (panel
switch) enabled sends the current 4-byte status at once, then again whenever
an enabled item changes. The 4 bytes always describe the whole current state.
Bit 1 covers the offline, cover and paper end bits; bit 3 the paper sensor
bits; bit 0 the drawer bit; bits 2 and 6 cover conditions that never change.
`GS a 0`, a mask with only reserved bits (4, 5, 7) and `ESC @` disable ASB.

**Error states** (`paperOut`, `coverOpen`, `offline`): commands are still
decoded for the log, but only status commands (`DLE EOT`, `DLE ENQ`,
`DLE DC4`, `GS r`, `GS a`) take effect; everything else (text, feeds,
images, cuts, styles, `ESC @`, `ESC p`) is discarded and reported in
`suppressed` (reason priority: `coverOpen`, `paperOut`, `offline`). A command
is discarded when its last byte arrived in an error state. The receipt in
progress before the error continues after recovery; `finish` still closes it.
`DLE DC4 1` opens the drawer in any state. Real-time command bytes inside
another command's parameters or data are data, never requests (deliberate
deviation from the Epson notes; see `src/parser.rs`).

## Code pages

Tables are generated by `tools/gen_codepages.py` from Python's codecs
(`python3 core/tools/gen_codepages.py > core/src/codepage_tables.rs`). The five
undefined Windows-1252 bytes print as spaces, as in Epson's page 16 table.

## ZPL

Module `phantompos_core::zpl` (stages 7 and 8). Source:
the [Zebra ZPL programming guide](https://docs.zebra.com/us/en/printers/software/zpl-pg.html).
Deliberate deviations are documented in each file of `src/zpl/`.

```rust
use phantompos_core::zpl::{LabelBuilder, LabelConfig, ZplParser};

let mut parser = ZplParser::new();
let mut builder = LabelBuilder::new(LabelConfig::default()); // 100 x 50 mm, 203 dpi

let batch = parser.feed(&chunk);             // Vec<ZplDecoded>, for the log
let labels = builder.apply_all(&batch);      // Vec<Label>, one per ^XZ

// Connection closed:
let tail = parser.finish();
builder.apply_all(&tail);
let left_open = builder.finish();            // Some(IncompleteFormat) without ^XZ
```

`parse_zpl(bytes)` and `render_zpl(commands, config) -> ZplRender { labels,
incomplete }` do everything in one call.

A connection uses `ZplSession`, which wraps both with the printer status, as
`Session` does for ESC/POS:

```rust
use phantompos_core::zpl::{ZplEvent, ZplSession};

let mut session = ZplSession::new(config, status);
session.set_config(config);                  // the profile for the next label
let out = session.feed(&chunk, status);      // ZplOutput { commands, events, suppressed }
for event in out.events {
    match event {
        ZplEvent::LabelCompleted { label, end } => { /* end: offset after its ^XZ */ }
        ZplEvent::Reply(reply) => { /* write reply.reply.bytes to the socket */ }
        ZplEvent::FormatIncomplete(_) => { /* only from finish() */ }
    }
}
let tail = session.finish(status);           // connection closed
```

While `paperOut`, `coverOpen` or `offline` is active, every command except
`~HS` is decoded and logged but not applied (`suppressed` counts its bytes,
with the reason in that priority). As for ESC/POS, the state when a command's
last byte arrives decides. `LabelConfig::from_mm(dpi, width,
height)` builds a profile; `Dpi` serializes as `203` or `300`.

Parsing: a command is a prefix (`^`, `~`), a two-character name (`^A` takes
the font right after it) and parameters up to the next prefix, so a command
is emitted when the next prefix arrives or on `finish()`. `^XA`, `^XZ`, `^FS`
and `~HS` have no parameters and are emitted at once. CR and LF are ignored
(kept in the bytes of the next item, or a final `lineBreaks` item).
Parameters over `MAX_PARAMS` (64 KiB) end their command there; the rest is
`skippedData`. The parser tracks `^CI` and `^FH` to decode field data.

### ZPL command log JSON

Same item shape as ESC/POS (`{ offset, bytes, command: { type, ... } }`).
Numeric fields are `null` when omitted or not a number.

| `type` | Fields | Command |
| --- | --- | --- |
| `startFormat` / `endFormat` | - | `^XA` / `^XZ` |
| `comment` | `text` | `^FX` |
| `fieldOrigin` / `fieldTypeset` | `x`, `y`, `justification`: `"left"` \| `"right"` \| `"auto"` \| null | `^FO` / `^FT` |
| `fieldData` | `text` (decoded) | `^FD` |
| `fieldSeparator` | - | `^FS` |
| `fieldHex` | `indicator` | `^FH` |
| `fieldOrientation` | `orientation`: `"normal"` \| `"rotated"` \| `"inverted"` \| `"bottom"` \| null | `^FW` |
| `font` | `font` (null: the `^CF` font), `orientation`, `height`, `width` | `^A` |
| `defaultFont` | `font`, `height`, `width` | `^CF` |
| `changeEncoding` | `value`, `encoding`: `"usa1"` \| `"cp850"` \| `"cp1252"` \| `"utf8"` \| null | `^CI` (0, 13, 27, 28) |
| `printWidth` / `labelLength` | `dots` | `^PW` / `^LL` |
| `labelHome` | `x`, `y` | `^LH` |
| `printQuantity` | `quantity` | `^PQ` |
| `graphicBox` | `width`, `height`, `thickness`, `color`: `"black"` \| `"white"` \| null, `rounding` | `^GB` |
| `barcodeDefaults` | `moduleWidth`, `ratio` (string), `height` | `^BY` |
| `code128` | `orientation`, `height`, `interpretationLine`, `interpretationAbove`, `uccCheckDigit`, `mode`: `"none"` \| `"ucc"` \| `"automatic"` \| `"uccEan"` | `^BC` |
| `hostStatus` | - | `~HS` |
| `setting` | `command`, `params` | no effect on the drawing (`^MD`, `^PR`, `~SD`, `^MN`, `^PO N`...) |
| `unsupported` | `command`, `params` | not simulated (`^GF`, `^FB`, `^FR`, other barcodes...) |
| `skippedData` | - | rest of oversized parameters |
| `lineBreaks` | - | CR/LF at the end of the stream |
| `unknown` | `reason`: `"unknownCommand"` \| `"strayData"` \| `"incomplete"`, `text` | anything else |

### Label JSON

```json
{ "width": 800, "height": 400, "dpi": 203, "copies": 1, "gap": 24, "elements": [ ... ], "notes": [ ... ] }
```

`gap` (dots between labels, `0` for continuous media) is only present when
the stream set it (PPLB `Q`); otherwise the UI uses the profile's gap.

All values in dots; element coordinates are from the label's top-left
corner and may fall outside it (the drawing clips; a note says so).

| `type` | Fields |
| --- | --- |
| `text` | `x`, `y` (top of the cells), `font`, `charWidth`, `charHeight`, `advance`, `baseline`, `width`, `height`, `text`, `approximate`, `reverse` (only when `true`: white on black, PPLB `A ... R`) |
| `box` | `x`, `y`, `width`, `height`, `thickness`, `color`, `rounding` (0-8) |
| `barcode` | `x`, `y`, `width`, `height`, `symbology` (`"code128"`), `value` (field data), `data` (1-bit rows, base64, as the receipt `image`) |

Character `i` of a `text` element occupies `[x + i * advance, x + i * advance
+ charWidth)` by `[y, y + charHeight)`; `approximate` means the font is not
a resident bitmap font (or E/H at 300 dpi), or the `^BC` interpretation line
font is guessed. A box with thickness below its sides is an outline; the
rounding radius is `rounding / 8 x (shorter side / 2)`.

`notes`: `{ kind, detail }` with `kind` `rotated`, `unsupported`,
`approximateFont`, `invalidBarcode`, `barcodeOption` or `outsideLabel`.

### ZPL status

`host_status_reply(status, label_length, partial_format)` builds the `~HS`
reply (request mnemonic `HOST_STATUS_MNEMONIC`, kind `realTime`): three
strings, each `STX ... ETX CR LF`, as in the guide. The guide says a printer
sends **no reply** with the media out or the head open, so the function
returns `None` for `paperOut` and `coverOpen`; the host sees a timeout.

| State | Reply | Flags |
| --- | --- | --- |
| Normal | `030,0,0,LLLL,000,0,0,F,000,0,0,0` / `000,0,0,0,0,2,0,0,00000000,1,000` / `1234,0` | `online` (+ `partialFormat`) |
| Paused (`offline`) | the same with field `c` (pause) = `1` | `paused` (+ `partialFormat`) |
| No labels (`paperOut`), head open (`coverOpen`) | none | - |

`LLLL` is the length of the next label in dots (`^LL` or the profile, at most
9999); `F` is `1` while a format is open (`^XA` without `^XZ`). The value of
every other field is documented in `src/zpl/status.rs`.

## PPLB

Module `phantompos_core::pplb` (stage 10). Argox's own PPLB command
reference could not be obtained; the module follows Elgin's "BPLB Manual de
programação" rev. 3.0 (the PPLB of the Elgin L42) and, where it is silent,
Zebra's EPL Programming Guide 14245L-003, since Argox describes PPLB as
compatible with Eltron's language (font cells, escapes in quoted data, Code
128 types). Deliberate choices are documented in `src/pplb/`. Labels use the
ZPL model above, so they are drawn and exported the same way.

```rust
use phantompos_core::pplb::{PplbEvent, PplbSession};

let mut session = PplbSession::new(config, status);
let out = session.feed(&chunk, status);      // PplbOutput { commands, events, suppressed }
for event in out.events {
    let PplbEvent::LabelCompleted { label, end } = event; // end: offset after the P line
}
let tail = session.finish(status);           // connection closed; an unprinted image is dropped
```

`parse_pplb(bytes)` and `render_pplb(commands, config) -> Vec<Label>` do it in
one call. PPLB has no status query in the SPEC: `paperOut`, `coverOpen` and
`offline` only discard commands, as for ZPL.

Parsing: one command per line, ended by LF (a CR before it is ignored);
commands are case sensitive. A line is emitted when its LF arrives; a last
line without one is `unknown` / `incomplete` and is not run. Blank lines go
with the next item (or a final `blankLines` item). Parameters are split at
commas outside double quotes; inside quotes `\"` is a quote and `\\` a
backslash. Quoted text is decoded with the `I` code page (default CP437).
`GW` carries its binary raster in the same item. Lines over `MAX_LINE`
(64 KiB) are cut as `lineTooLong`.

Drawing: `N` clears the image buffer and `P` prints it (the buffer is kept
after `P`); `q`, `Q` and `R` are kept for the connection. Fonts 1 to 5 use
the EPL cells (203 dpi: 8 x 12, 10 x 16, 12 x 20, 14 x 24, 32 x 48 with a
pitch of 10, 12, 14, 16, 36 dots; 300 dpi: 12 x 20, 16 x 28, 20 x 36,
24 x 44, 48 x 80, no gap). Rotated fields, soft fonts, symbologies other
than Code 128, `LE`, graphics and variables are left out with a note.

### PPLB command log JSON

| `type` | Fields | Command |
| --- | --- | --- |
| `clearBuffer` | - | `N` |
| `print` | `labels`, `copies` | `P` |
| `labelWidth` | `width` | `q` |
| `formLength` | `length`, `media`: `{ kind: "gap" \| "blackMark", dots }` \| null, `offset` | `Q` |
| `referencePoint` | `x`, `y` | `R` |
| `text` | `x`, `y`, `rotation`, `font` (string), `horizontal`, `vertical`, `reverse`, `text` (decoded, null without quotes), `variables` | `A` |
| `barcode` | `x`, `y`, `rotation`, `symbology` (string), `narrow`, `wide`, `height`, `readable`, `text`, `variables` | `B` |
| `codePage` | `bits`, `page`, `country`, `encoding`: `"cp437"` \| `"cp850"` \| `"cp860"` \| `"windows1252"` \| null | `I` |
| `box` | `x`, `y`, `thickness`, `xEnd`, `yEnd` | `X` |
| `line` | `mode`: `"black"` \| `"white"` \| `"xor"`, `x`, `y`, `width`, `height` | `LO`, `LW`, `LE` |
| `setting` | `name`, `value` | no effect on the drawing (`D`, `S`, `O`, `Z`, `Y`, `JF`, `JB`) |
| `comment` | `text` | `;` |
| `unsupported` | `name` | not simulated (`b`, `GW`, `GG`, `LS`, `FS`/`FE`/`FR`, `V`, `C`, `U`, `?`...) |
| `blankLines` | - | empty lines at the end of the stream |
| `unknown` | `reason`: `"unknownCommand"` \| `"incomplete"` \| `"lineTooLong"` | anything else |

Numeric fields are `null` when omitted or not a number.

