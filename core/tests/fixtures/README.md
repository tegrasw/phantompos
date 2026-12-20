# Parser fixtures

Each case is a pair `<name>.bin` (raw bytes as sent to port 9100) and
`<name>.json` (expected output):

```json
{ "paper": "80mm", "commands": [ ...log items... ], "receipts": [ ... ], "drawerKicks": [ ... ] }
```

Three more keys appear only when they are not empty: `"status"` (the
simulated state, when not the normal one), `"replies"` (every reply the
printer sent, in order: `{ request, kind, bytes, flags }`, see the core
README) and `"suppressed"` (`{ reason, bytes }`: total bytes discarded
because they arrived in an error state).

`receipts` lists every receipt in closing order (one per cut); the last one,
not cut (`"cut": null`), is included when the stream ended with content on it.
`drawerKicks` lists the `ESC p` pulses (`{ pin, onMs, offMs }`).

- `<name>.58mm.bin` is rendered on 58 mm paper; every other `.bin` on 80 mm.
  The JSON repeats the profile in `"paper"`.
- `<name>.<states>.bin`, where `<states>` is `paperOut`, `coverOpen`,
  `offline` and/or `drawerOpen` joined by `+` (for example
  `status_requests.coverOpen+paperOut.bin`), runs the whole stream in that
  simulated state; no tag is the normal state. A drawer kick in the stream
  opens the drawer for the rest of it, as in the app. Unknown tags fail the
  test. Changing the state in the middle of a stream is covered by unit
  tests (`src/session.rs`) and the backend tests, not by fixtures.
- Default parser settings: CP437 as the default code page, `CR` ignored.
- `tests/fixtures.rs` checks every pair; a `.bin` without `.json` fails.
- `tests/fragmentation.rs` replays every `.bin` whole, byte by byte and in
  other chunkings, and requires identical results (commands, receipts,
  drawer kicks, replies and discarded bytes).

## Regenerating the `.bin` files

The bytes come from [python-escpos](https://github.com/python-escpos/python-escpos)
(Dummy printer) plus hand-written edge cases, all in `generate.py`. Install the
library in a virtualenv **outside** the repository:

```bash
python3 -m venv ~/.venvs/phantompos-fixtures  # any directory outside the repo
~/.venvs/phantompos-fixtures/bin/pip install python-escpos pillow   # 3.1 / 13.0 were used
~/.venvs/phantompos-fixtures/bin/python core/tests/fixtures/generate.py
```

## Updating the expected JSON

```bash
UPDATE_FIXTURES=1 cargo test -p phantompos-core --test fixtures
```

Review every changed JSON against the Epson reference before committing: a
fixture that enshrines a bug is worse than none.

## Cases

| Fixture | Source | What it covers |
| --- | --- | --- |
| `plain_text` | python-escpos | ASCII text and LF |
| `styles_bold_underline` | python-escpos | `ESC E`, `ESC -` 1 and 2 dots |
| `styles_reverse_font_b` | python-escpos | `GS B`, `ESC M`; no underline on reverse text |
| `styles_sizes` | python-escpos | double width/height via `ESC !`, `GS !` 3x2 and 8x8 |
| `alignment`, `alignment.58mm` | python-escpos | `ESC a` left/center/right, wide centered text |
| `codepage_cp437/cp850/cp860/cp858/wpc1252` | python-escpos | `ESC t` with Portuguese text (ç, ã, é, ª, º, €) |
| `line_feeds_spacing` | python-escpos | blank LFs, `ESC 3`, `ESC 2`, `ESC d` |
| `wrapping`, `wrapping.58mm` | python-escpos | auto line feed at 32/48 columns, double width, font B |
| `receipt_small`, `receipt_small.58mm` | python-escpos | realistic receipt in CP858 ending with `ESC d 6` + `GS V 0` |
| `receipt_full`, `receipt_full.58mm` | python-escpos | realistic receipt ending with feed + full cut + drawer kick |
| `cut_full`, `cut_partial` | python-escpos | `cut()`: `ESC d 6` then `GS V 0` / `GS V 1` |
| `cut_no_feed` | python-escpos | `cut(feed=False)`: `GS V 66 0` |
| `two_receipts` | python-escpos | two receipts; alignment and bold survive the cut |
| `three_receipts` | python-escpos | three cut receipts plus a pending one closed by end of stream |
| `drawer_kick` | python-escpos | `cashdraw(2)`, `cashdraw(5)`, custom `ESC p '0' 25 250` |
| `print_mode_combos` | hand-written | `ESC !` bits; underline thickness kept across `ESC - 0`; `GS !` after `ESC !` |
| `underline_ascii_params` | hand-written | ASCII `'0'..'2'` parameters of `ESC -`, `ESC a`, `ESC M` |
| `mid_line_alignment` | hand-written | `ESC a` ignored when not at the beginning of a line |
| `unknown_sequences` | hand-written | unimplemented `ESC` commands, `FS p` (consumed as `unsupportedImage`), NUL/BEL/FF/CAN, `ESC ESC` |
| `later_stage_commands` | hand-written | stage 3-5 commands in one stream, all decoded: cut, drawer, raster, QR (wrong length), barcode, `DLE EOT 1`, `GS r 1`, `GS a 255` (with their replies) |
| `cut_functions` | hand-written | every `GS V` function (A-D, full/partial) and `ESC i` / `ESC m` |
| `cut_empty` | hand-written | cuts with nothing printed produce no receipt; a feed-only (`GS V 65 40`) receipt is produced |
| `cut_mid_line` | hand-written | a cut with data in the print buffer (text, HT) is ignored; the data continues the receipt |
| `drawer_kick_params` | hand-written | ASCII pin, `t2 < t1`, zero times, out-of-range pin, kick mid-line |
| `cut_drawer_out_of_range` | hand-written | `GS V` with `m` outside the table, `ESC p` with an invalid pin |
| `incomplete_cut_eof` | hand-written | stream ends inside `GS V 65` (no `n`) |
| `incomplete_drawer_eof` | hand-written | stream ends inside `ESC p` |
| `out_of_range_params` | hand-written | out-of-range `ESC -`, `ESC M`, `GS !`, `ESC a`, `ESC t`; LSB of `ESC E`; `ESC R` |
| `incomplete_eof` | hand-written | stream ends inside `ESC 3` |
| `incomplete_eof_prefix` | hand-written | stream ends after a lone `GS` |
| `unterminated_text` | hand-written | last line without LF is printed at end of stream |
| `cr_lf_combos` | hand-written | CRLF, LFCR, lone CR (ignored), double CR |
| `tabs` | hand-written | HT with default stops, last stop, wrap past the right edge |
| `initialize_reset` | hand-written | `ESC @` discards the unprinted line and resets modes and code page |
| `raw_feeds` | hand-written | `ESC J`/`ESC d` with and without data, tall characters, zero spacing |
| `utf8_bytes` | hand-written | UTF-8 bytes decoded as CP437 (mojibake, as a printer prints it) |
| `empty` | hand-written | empty stream |
| `image_raster_logo`, `image_raster_logo.58mm` | python-escpos | centred `GS v 0` logo drawn with PIL in `generate.py` |
| `image_alignment` | python-escpos | `GS v 0` left/center/right; double width, double height, quadruple |
| `image_wider_than_paper`, `.58mm` | python-escpos | 640-dot image clipped to 576 / 384 dots at the left edge |
| `qr_codes` | python-escpos | native QR: defaults, URL size 6 level M, UTF-8 Portuguese size 4 level Q centred, numeric size 2 level H right |
| `qr_models` | python-escpos | model 1 (drawn as model 2) and Micro QR |
| `barcode_ean13` | python-escpos | EAN-13 function A (check digit added) and B (sent) |
| `barcode_symbologies_a` / `_b` | python-escpos | every drawn symbology in function A / B (CODE93, CODE128 with `{A`/`{B`/`{C` in B only) |
| `barcode_hri` | python-escpos | HRI none/above/below/both, fonts A/B, heights, module widths 2-6, alignment |
| `receipt_codes`, `receipt_codes.58mm` | python-escpos | stage 4 acceptance example: logo, items, EAN-13, QR Code, cut |
| `unsupported_graphics` | python-escpos | `image(impl="graphics")` (`GS ( L` fn 112/50) and `impl="bitImageColumn"` (`ESC *`): consumed, not drawn |
| `image_edge_cases` | hand-written | zero-size images, ASCII mode, invalid mode, image mid-line (ignored), right alignment |
| `image_truncated_eof` | hand-written | stream ends inside `GS v 0` data |
| `image_huge_declared` | hand-written | 65535 x 65535 declared: header emitted, data skipped, stream ends early |
| `barcode_invalid` | hand-written | invalid data per symbology, wrong check digit (printed), GS1 (not drawn), unknown `m`, `n = 0`, function A without NUL |
| `barcode_settings` | hand-written | `GS h`/`GS w`/`GS H`/`GS f` out of range, ASCII values, font C ignored, `ESC @` defaults, too wide |
| `qr_edge_cases` | hand-written | print with no data, `m != 48`, invalid parameters, wrong length, too long for level H, too wide, mid-line, `ESC @` |
| `unsupported_symbols` | hand-written | PDF417, MaxiCode, DataMatrix, `GS 8 L`, `GS *`, `GS /`, `FS p`, `GS ( E`, `ESC *` with an unknown mode |
| `incomplete_qr_eof` | hand-written | stream ends inside `GS ( k` fn 80 |
| `status_requests` + `.drawerOpen`, `.paperOut`, `.coverOpen`, `.offline`, `.coverOpen+paperOut`, `.coverOpen+drawerOpen+offline+paperOut` | python-escpos | `query_status`/`is_online` (`DLE EOT 1`), `paper_status` (`DLE EOT 4`), plus `DLE EOT 2`/`3`, `GS r 1`/`49`/`2`/`50`, `DLE DC4 7 1`, text and a cut: every reply in every state; nothing printed offline |
| `status_asb`, `status_asb.paperOut` | hand-written | `GS a` 2, 0, reserved bits only, 255, `ESC @` (disables; discarded offline), ASB on the connection's own drawer kicks |
| `status_asb_kick`, `status_asb_kick.offline` | hand-written | drawer item enabled, `ESC p` (discarded offline) and `DLE DC4 1` kick, then `GS r 2` |
| `status_inside_data` | hand-written | `DLE EOT`, `GS r`, `DLE DC4 8` bytes inside `GS v 0` data, QR data, barcode data and as `ESC 3`'s parameter are not requests; one real `DLE EOT 1` |
| `status_realtime_functions`, `.coverOpen` | hand-written | `DLE DC4` 1 (valid and invalid `m`/`t`), 2, 3, 7 (`m` 1, 2, 4, 5), 8 (valid: clears the pending line; invalid), unknown `fn`; `DLE ENQ` 0-3 |
| `status_invalid` | hand-written | `DLE EOT` with `n`/`a` outside the reference, ink/peeler/interface/DM-D (not answered), `GS r` 0, 3, 4, 52, 255, unknown `DLE` command |
| `print_suppressed.paperOut`, `.coverOpen`, `.offline` | python-escpos | a full receipt (styles, raster image, QR Code, EAN-13, cut, drawer kick) in each error state: logged, `suppressed`, no receipt or kick |
| `incomplete_status_eof` | hand-written | stream ends inside `DLE EOT 7` (no `a`) |
| `incomplete_dc4_eof` | hand-written | stream ends inside `DLE DC4 8` |

## ZPL fixtures (`zpl/`)

Stages 7 and 8. Each case is `zpl/<name>.zpl` (bytes as sent to port 9100)
and `zpl/<name>.json`:

```json
{ "dpi": 203, "commands": [ ...log items... ], "labels": [ ... ] }
```

plus `"incomplete": { "elements" }` when the stream leaves a format open (not
printed), `"replies": [{ "request", "kind", "bytes", "flags" }]` for `~HS`
replies, `"status"` when the case runs in an error state and `"suppressed":
{ "reason", "bytes" }` when data was not printed. The label profile is
100 x 50 mm (8 or 12 dots/mm). Tags in the file name, joined by `+`, set the
case: `300dpi` renders at 300 dpi (anything else at 203 dpi), and
`paperOut`, `coverOpen` and `offline` set the printer state, as in
`<name>.<states>.bin` above. `tests/zpl.rs` runs every pair through
`ZplSession`, replays every fixture in several chunkings and runs random
input.

All `.zpl` files are hand-written from the Zebra ZPL programming guide, with
fictitious data, by `zpl/generate.py`:

```bash
cd core/tests/fixtures/zpl && python3 generate.py
UPDATE_FIXTURES=1 cargo test -p phantompos-core --test zpl
```

Review every changed JSON against the guide before committing.

| Fixture | What it covers |
| --- | --- |
| `empty` | empty stream |
| `minimal_text` | `^XA`, `^FO`, `^A` D 2x2, `^FD`, `^FS`, `^XZ` |
| `crlf_between_commands` | line breaks between commands (kept in the next item's bytes, a final `lineBreaks` item) |
| `fonts_a_to_h` | every resident bitmap font at its base size |
| `fonts_e_h.300dpi` | E (42 x 20) and H (34 x 22) at 300 dpi: approximate gaps and baselines |
| `font_magnification` | both sizes, height only, width only, non-multiples (lower multiple), independent axes, cap at 10x |
| `change_default_font` | power-up `^CF` A 9 x 5, `^CF` with font and height, one-field `^A`, `^CF` font only |
| `field_typeset` | `^FT` text baseline, `^FT` without coordinates (continues after the text), barcode base, box bottom |
| `label_home` | `^LH` offsets fields and is kept for the next label |
| `right_justified` | `^FO` justification 1 for text and boxes |
| `graphic_box` | box, horizontal and vertical lines (`w`/`h` = `t`), solid, white, rounded, all defaults |
| `code128_subset_b` | `^BY`, `^BC` default subset B with and without the interpretation line, line above, `>:` |
| `code128_invocation_codes` | `>;` subset C with a change to B, ignored non-digit, `>9` subset A, `>0` and `>=`, FNC1 |
| `code128_automatic_mode` | mode A: digits to subset C at the start, odd run in the middle, short digits stay in B |
| `code128_unsupported` | modes U and D, UCC check digit, empty data, rotated barcode: left out with notes |
| `encoding_cp850` | `^CI13` accents and backslash; `^CI0` cent sign at 5C |
| `encoding_utf8` | `^CI28` accents and an invalid sequence |
| `encoding_cp1252` | `^CI27`; an unsupported `^CI99` keeps the previous set |
| `field_hex` | `^FH` with `_5E` / `_7E`, no `^FH`, custom indicator, UTF-8 bytes, invalid escapes |
| `print_quantity` | `^PQ2`, `^PQ0` (invalid: 1 copy) |
| `print_width_length` | `^PW`/`^LL` kept for the next label, `^PW` capped at 104 mm, `^LL0` ignored |
| `outside_label` | elements past the right and bottom edges: notes |
| `outside_format` | commands before `^XA` and after `^XZ` have no effect; stray data |
| `unterminated_format` | stream ends without `^XZ`: nothing printed, `incomplete` |
| `field_data_ends` | `^FD` without `^FS`, ended by the next `^FO` and by `^XZ` |
| `field_data_line_breaks` | CR LF inside field data are ignored |
| `settings_and_comments` | `^FX` and commands with no effect on the drawing (`^MD`, `^PR`, `~SD`, `^MN`, `^PO N`...) |
| `unknown_and_unsupported` | unknown `^QQ`, `^GF` and `^BQ` (fields left out), font 0 (approximate), `^A` R and `^FW R` (rotated, left out) |
| `host_status` | `~HS` alone: the idle reply |
| `host_status_states` + `.offline`, `.paperOut`, `.coverOpen`, `.coverOpen+offline+paperOut` | `~HS`, a format with `^LL240` and a `~HS` inside it (partial format flag, length 240), then `^XZ` and `~HS`: paused replies when offline, no reply and nothing printed with no labels or the head open |
| `two_labels` | two formats in one stream |
| `test_label_100x50` | a realistic test label: frame, accents in UTF-8, separator, Code 128 with its own text |
| `test_label_100x50.300dpi` | the same label at 300 dpi (`^PW1200 ^LL600`, every position scaled) |
| `test_label_100x150` | a shipping-style label at 203 dpi in CP850: rounded box, recipient with accents, Code 128 with the interpretation line in the field's `^A` font |
| `test_label_100x150.300dpi` | the same at 300 dpi (`^PW1200 ^LL1800`) |

## PPLB fixtures (`pplb/`)

Stage 10. Each case is `pplb/<name>.prn` and `pplb/<name>.json` (`{ "dpi",
"commands", "labels" }`, plus `"status"` and `"suppressed"` as above), with
the same file name tags. `tests/pplb.rs` runs every pair through
`PplbSession`, replays them in several chunkings, runs random input and
checks that the four test labels have the geometry of their ZPL twins.
The `.prn` files are written by `pplb/generate.py` from Elgin's BPLB manual
and Zebra's EPL guide, with fictitious data:

```bash
cd core/tests/fixtures/pplb && python3 generate.py
UPDATE_FIXTURES=1 cargo test -p phantompos-core --test pplb
```

| Fixture | What it covers |
| --- | --- |
| `empty` | empty stream |
| `minimal_text` | `N`, `A` font 3, `P1` with LF only |
| `test_label_100x50` (+ `.300dpi`) | the stage 9 test label in CP850 (`I8,1`): same frame, separator, Code 128 bars and text origins as the ZPL one; `Q` gap |
| `test_label_100x50.paperOut`, `.coverOpen`, `.offline` | the same in each error state: logged, nothing printed |
| `test_label_100x150` (+ `.300dpi`) | the shipping label in CP860 (`I8,3`), Code 128 with its readable line |
| `fonts_1_to_5` (+ `.300dpi`) | every resident font, lowercase in font 5 (approximate), multipliers, reverse, multipliers out of range |
| `code_pages` | default CP437, `I8,1` CP850, `I8,3` CP860, `I8,A` 1252, `I8,2` (not simulated: noted, 1252 kept) |
| `quotes_and_backslash` | `\"` and `\\` in text and barcode data, commas inside quotes |
| `gap_and_media` | `Q` with a gap, continuous (`0`) and black mark with offset |
| `boxes_and_lines` | `X` (also reversed corners), `LO` horizontal and vertical, `LW`, `LE` (noted), zero width |
| `reference_point` | `R` offsets everything and is kept until changed |
| `code128_types` | types `1`, `1A`, `1B`, `1C`; invalid data for C and A; `0` (UCC, option note); Code 39 (unsupported); narrow 3 |
| `print_copies` | `P3,2` (6 copies), `P` reprints the kept buffer, `N` then `P1` (blank label) |
| `settings_and_comments` | `;` comments and settings with no effect on the drawing |
| `unsupported_and_unknown` | rotation, soft font, variables, `b`, `GG`, `LS`, `V`, `C`, `U`, `^ee`, `?`, an unknown line, `GW` with line feeds in its data |
| `form_storage` | commands between `FS` and `FE` are stored, not drawn; `FR` noted |
| `incomplete_line` | `P1` without its LF: not run |
| `outside_label` | text, box, line and barcode past the `q`/`Q` edges: notes |
| `elgin_manual_examples` | the `A`, `B` and `X` examples of the Elgin manual |

