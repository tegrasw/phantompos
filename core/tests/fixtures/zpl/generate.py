#!/usr/bin/env python3
"""Writes the hand-made ZPL fixtures (stage 7).

The bytes follow the Zebra ZPL programming guide; the data is fictitious.
Run from this directory, then regenerate the JSON from the repository root:

    python3 generate.py
    UPDATE_FIXTURES=1 cargo test -p phantompos-core --test zpl

and review the diff.
"""

fx = {}
fx["empty"] = b""
fx["minimal_text"] = b"^XA^FO50,50^ADN,36,20^FDHello^FS^XZ"
fx["crlf_between_commands"] = b"^XA\r\n^FO50,50\r\n^ADN,18,10\r\n^FDLine^FS\r\n^XZ\r\n"
fx["fonts_a_to_h"] = (
    b"^XA^LL400"
    b"^FO10,10^AAN^FDFont A 9x5^FS"
    b"^FO10,30^ABN^FDFONT B 11X7^FS"
    b"^FO10,50^ACN^FDFont C 18x10^FS"
    b"^FO10,80^ADN^FDFont D 18x10^FS"
    b"^FO10,110^AEN^FDFONT E 28X15^FS"
    b"^FO10,150^AFN^FDFont F 26x13^FS"
    b"^FO10,190^AGN^FDG 60x40^FS"
    b"^FO10,260^AHN^FDFONT H 21X13^FS"
    b"^XZ"
)
fx["fonts_e_h.300dpi"] = (
    b"^XA^FO10,10^AEN^FDFONT E^FS^FO10,80^AHN^FDFONT H^FS^FO10,150^ADN^FDFont D^FS^XZ"
)
fx["font_magnification"] = (
    b"^XA^LL600"
    b"^FO10,10^ADN,36,20^FD2x2^FS"           # both multiples
    b"^FO10,60^ADN,54^FD3x3 height only^FS"   # width follows height
    b"^FO10,130^ADN,,30^FD3x3 width only^FS"  # height follows width
    b"^FO10,200^ADN,30,15^FDfloor 1x1^FS"     # not multiples: lower multiple
    b"^FO10,230^ADN,36,10^FD2x1^FS"           # independent
    b"^FO10,280^AAN,200,200^FDcap^FS"         # over 10x: capped
    b"^XZ"
)
fx["change_default_font"] = (
    b"^XA^FO10,10^FDpower-on default A^FS"
    b"^CFD,36^FO10,40^FDdefault D 2x2^FS"
    b"^FO10,90^AEN^FDONE FIELD E^FS"
    b"^FO10,140^FDback to D^FS"
    b"^CFF^FO10,190^FDF keeps 36 high^FS^XZ"
)
fx["field_typeset"] = (
    b"^XA^BY2,3,50"
    b"^FT20,40^ADN,18,10^FDbaseline 40^FS"
    b"^FT^FD follows^FS"
    b"^FT20,150^BCN,,N,N^FDABC123^FS"
    b"^FT400,150^GB100,60,3^FS"
    b"^XZ"
)
fx["label_home"] = (
    b"^XA^LH30,20^FO0,0^ADN^FDat home^FS^FO10,40^GB50,50,50^FS^XZ"
    b"^XA^FO0,0^ADN^FDhome kept^FS^XZ"
)
fx["right_justified"] = (
    b"^XA^PW400^FO390,10,1^ADN^FDright^FS^FO390,40,1^GB100,20,2^FS"
    b"^FO10,70,0^ADN^FDleft^FS^XZ"
)
fx["graphic_box"] = (
    b"^XA^LL300"
    b"^FO10,10^GB300,100,4^FS"        # box
    b"^FO10,130^GB700,0,3^FS"         # horizontal line (h = t)
    b"^FO10,140^GB0,120,2^FS"         # vertical line (w = t)
    b"^FO50,150^GB100,100,100^FS"     # solid box
    b"^FO60,160^GB40,40,40,W^FS"      # white box over it
    b"^FO200,150^GB150,100,5,B,4^FS"  # rounded
    b"^FO400,150^GB^FS"               # all defaults: 1x1
    b"^XZ"
)
fx["code128_subset_b"] = (
    b"^XA^BY2,3,60"
    b"^FO20,20^BCN,,Y,N^FDTESTE-0001^FS"
    b"^FO20,140^BCN,80,N,N,N^FDTESTE-0001^FS"
    b"^FO20,260^BY3^BCN,40,Y,Y^FD>:abc^FS"
    b"^XZ"
)
fx["code128_invocation_codes"] = (
    b"^XA^BY2,3,40"
    b"^FO20,20^BCN,,N^FD>;123456>6AB^FS"      # start C, then B
    b"^FO20,80^BCN,,N^FD>;12D34^FS"           # C: non-digit first of a pair ignored
    b"^FO20,140^BCN,,N^FD>9ABC^FS"            # start A
    b"^FO20,200^BCN,,N^FDA>0B>=C^FS"          # '>' and '~' in B
    b"^FO20,260^BCN,,N^FD>;>8010012345678^FS" # FNC1
    b"^XZ"
)
fx["code128_automatic_mode"] = (
    b"^XA^BY2,3,40"
    b"^FO20,20^BCN,,Y,N,N,A^FD12345678ABC^FS"
    b"^FO20,120^BCN,,Y,N,N,A^FDAB1234567CD^FS"
    b"^FO20,220^BCN,,Y,N,N,A^FD123^FS"
    b"^XZ"
)
fx["code128_unsupported"] = (
    b"^XA^BY2"
    b"^FO20,20^BCN,,Y,N,N,U^FD0012345678^FS"
    b"^FO20,100^BCN,,Y,N,N,D^FD(00)1234^FS"
    b"^FO20,180^BCN,,Y,N,Y^FD123^FS"
    b"^FO20,260^BCN,,Y^FD^FS"
    b"^FO20,300^BCR,,Y^FDROT^FS"
    b"^XZ"
)
fx["encoding_cp850"] = (
    b"^XA^CI13^FO10,10^ADN^FD" + bytes([0x41, 0x87, 0xC6, 0x6F, 0x20, 0x82, 0x5C]) + b"^FS"
    b"^CI0^FO10,40^ADN^FD" + bytes([0x5C, 0x87]) + b"^FS^XZ"
)
fx["encoding_utf8"] = (
    "^XA^CI28^FO10,10^ADN^FDAção é ok^FS".encode("utf-8")
    + b"^FO10,40^ADN^FD" + bytes([0x41, 0xC3, 0x28, 0x42]) + b"^FS^XZ"
)
fx["encoding_cp1252"] = (
    b"^XA^CI27^FO10,10^ADN^FD" + bytes([0x80, 0xE7, 0xE3]) + b"^FS"
    b"^CI99^FO10,40^ADN^FD" + bytes([0xE7]) + b"^FS^XZ"
)
fx["field_hex"] = (
    b"^XA^FO10,10^ADN^FH^FDEquipo _5EXA macrogotas_7E^FS"
    b"^FO10,40^ADN^FDno _5E hex^FS"
    b"^FO10,70^ADN^FH\\^FDbackslash \\41\\4a^FS"
    b"^CI28^FO10,100^ADN^FH^FDutf8 _C3_A7^FS"
    b"^FO10,130^ADN^FH^FDbad _G1 and _4^FS"
    b"^XZ"
)
fx["print_quantity"] = (
    b"^XA^FO10,10^ADN^FDtwo copies^FS^PQ2^XZ^XA^FO10,10^ADN^FDbad^FS^PQ0^XZ"
)
fx["print_width_length"] = (
    b"^XA^PW400^LL240^FO10,10^ADN^FDsmall^FS^XZ"
    b"^XA^FO10,10^ADN^FDkept 400x240^FS^XZ"
    b"^XA^PW5000^LL0^FO10,10^ADN^FDcapped^FS^XZ"
)
fx["outside_label"] = (
    b"^XA^PW200^LL100^FO150,10^ADN^FDtoo long text^FS^FO10,90^GB50,50,2^FS"
    b"^FO300,300^ADN^FDgone^FS^XZ"
)
fx["outside_format"] = (
    b"^FO10,10^ADN^FDnot in a format^FS^XZ garbage^XA^FO10,10^ADN^FDinside^FS^XZ"
)
fx["unterminated_format"] = b"^XA^FO10,10^ADN^FDnever printed^FS"
fx["field_data_ends"] = (
    b"^XA^FO10,10^ADN^FDno separator^FO10,40^ADN^FDlast field^XZ"
)
fx["field_data_line_breaks"] = b"^XA^FO10,10^ADN^FDtwo\r\nlines^FS^XZ"
fx["settings_and_comments"] = (
    b"^XA^FXlabel for tests^FS^MD10^PR4~SD15^MNY^PON^PMN^LRN^MTD^MMT^JMA^FWN"
    b"^FO10,10^ADN^FDok^FS^XZ"
)
fx["unknown_and_unsupported"] = (
    b"^XA^QQ123^FO10,10^GFA,8,8,1,FFFFFFFFFFFFFFFF^FS"
    b"^FO10,40^BQN,2,4^FDQA,hello^FS"
    b"^FO10,100^A0N,30,30^FDscalable^FS"
    b"^FO10,150^ADR^FDrotated^FS"
    b"^FWR^FO10,200^ADN^FDexplicit N^FS^FO10,250^FDdefault R^FS"
    b"^XZ"
)
fx["host_status"] = b"~HS"
# ~HS in every state; a label in between is printed only in the normal state.
status_stream = b"~HS^XA^LL240^FO10,10^ADN^FDin a format^FS~HS^XZ~HS"
fx["host_status_states"] = status_stream
fx["host_status_states.offline"] = status_stream
fx["host_status_states.paperOut"] = status_stream
fx["host_status_states.coverOpen"] = status_stream
fx["host_status_states.coverOpen+offline+paperOut"] = status_stream
fx["two_labels"] = b"^XA^FO10,10^ADN^FDfirst^FS^XZ^XA^FO10,10^ADN^FDsecond^FS^XZ"
fx["test_label_100x50"] = (
    "^XA^CI28^PW800^LL400^LH0,0"
    "^FO12,12^GB776,376,2^FS"
    "^FO24,24^AFN,52,26^FDEtiqueta de teste^FS"
    "^FO24,84^ADN,36,20^FDZebra da farmácia^FS"
    "^FO24,128^ADN,18,10^FDÁÉÍÓÚ ãõ ç ÂÊÔ à^FS"
    "^FO24,156^GB752,0,2^FS"
    "^FO24,168^ADN,18,10^FD100 x 50 mm · 203 dpi · utf8^FS"
    "^BY2,3,80^FO200,230^BCN,,N,N^FDTESTE-0001^FS"
    "^FO300,318^ADN,18,10^FDTESTE-0001^FS"
    "^PQ1^XZ"
).encode("utf-8")
fx["test_label_100x50.300dpi"] = (
    "^XA^CI28^PW1200^LL600^LH0,0"
    "^FO18,18^GB1164,564,3^FS"
    "^FO36,36^AFN,78,39^FDEtiqueta de teste^FS"
    "^FO36,126^ADN,54,30^FDZebra da farmácia^FS"
    "^FO36,192^ADN,36,20^FDÁÉÍÓÚ ãõ ç ÂÊÔ à^FS"
    "^FO36,240^GB1128,0,3^FS"
    "^FO36,258^ADN,36,20^FD100 x 50 mm · 300 dpi · utf8^FS"
    "^BY3,3,120^FO300,330^BCN,,N,N^FDTESTE-0001^FS"
    "^FO450,462^ADN,36,20^FDTESTE-0001^FS"
    "^PQ1^XZ"
).encode("utf-8")


def shipping_label(dpi):
    """100 x 150 mm shipping-style label, the same layout at 203 or 300 dpi
    (8 or 12 dots/mm), in CP850 with a rounded box and a Code 128 with its
    interpretation line (in the field's ^A font)."""
    k = 8 if dpi == 203 else 12

    def d(mm):  # millimetres to dots
        return round(mm * k)

    m = 1 if dpi == 203 else 2  # font magnification step
    big = "^AFN,{},{}".format(26 * (m + 1), 13 * (m + 1))
    mid = "^ADN,{},{}".format(18 * (m + 1), 10 * (m + 1))
    small = "^ADN,{},{}".format(18 * m, 10 * m)
    return (
        f"^XA^CI13^PW{d(100)}^LL{d(150)}^LH0,0"
        f"^FO{d(2)},{d(2)}^GB{d(96)},{d(146)},{d(0.25) or 2}^FS"
        f"^FO{d(5)},{d(5)}{big}^FDEtiqueta de teste^FS"
        f"^FO{d(5)},{d(16)}{mid}^FDArgox emulando ZPL^FS"
        f"^FO{d(5)},{d(26)}^GB{d(90)},0,{d(0.25) or 2}^FS"
        f"^FO{d(5)},{d(30)}{small}^FDDestinatário: João Conceição^FS"
        f"^FO{d(5)},{d(36)}{small}^FDRua das Acácias, 120 · São Paulo^FS"
        f"^FO{d(5)},{d(42)}{small}^FD100 x 150 mm · {dpi} dpi · cp850^FS"
        f"^FO{d(5)},{d(52)}^GB{d(40)},{d(20)},{d(0.5)},B,3^FS"
        f"^FO{d(9)},{d(58)}{mid}^FDLOTE 42^FS"
        f"^BY{2 if dpi == 203 else 3},3,{d(15)}^FO{d(15)},{d(120)}{small}^BCN,,Y,N^FDTESTE-0002^FS"
        "^PQ1^XZ"
    ).encode("cp850")


fx["test_label_100x150"] = shipping_label(203)
fx["test_label_100x150.300dpi"] = shipping_label(300)

if __name__ == "__main__":
    for name, data in fx.items():
        with open(f"{name}.zpl", "wb") as f:
            f.write(data)
    print(f"wrote {len(fx)} fixtures")
