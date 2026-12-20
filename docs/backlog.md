# Backlog

Ideas that are out of scope for PhantomPOS v1. Nothing listed here is implemented or
planned for a specific release; an item only moves into scope through a change to the
specification.

## Out of scope for v1

- Web interface, HTTP server or WebSocket server.
- CLI, headless mode and Docker image.
- USB, serial and Bluetooth transports.
- Installation as a system printer (CUPS, Windows print spooler).
- Multiple virtual printers at the same time.
- Proprietary commands from Bematech, Elgin and Daruma.
- Receipt history preserved between runs.
- Automatic application updates.
- Drawing other graphics commands: `ESC *`, `GS ( L` / `GS 8 L`, `GS *` / `GS /`,
  `FS p` / `FS q` (today they are consumed and logged as unsupported).
- Other 2D symbols (PDF417, MaxiCode, DataMatrix, Aztec) and GS1-128, GS1 DataBar and
  CODE128 auto barcodes.
- True QR model 1, and QR scaling by character size (`GS !`).
- Incremental `receipt:updated` and a lighter `bytes` field for large commands in
  `commands:received`.

## Out of scope for the label stages (7 to 10)

- Other label languages: PPLA, EPL, TSPL, DPL, IPL.
- Detecting the printer language automatically from the incoming bytes.
- ZPL: the scalable font 0 and downloaded fonts, rotated fields (`R`, `I`, `B`),
  field blocks (`^FB`, `^TB`), reverse fields (`^FR`), graphics (`^GF`, `^GC`, `^GD`,
  `^GE`), stored formats (`^DF`, `^XF`), changed prefixes (`^CC`, `~CC`, `^CT`),
  2D symbols (`^BQ`, `^BX`, `^B7`), other barcodes, `~HQES` and other host queries.
- PPLB: rotated text, graphics, other barcodes and a status reply.
- Media calibration, RFID, peeler, cutter and printing the copies one by one.
