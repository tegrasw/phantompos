#!/usr/bin/env python3
"""Writes the hand-made PPLB fixtures (stage 10).

The bytes follow Elgin's BPLB programming manual (rev. 3.0) and, where it
is silent, Zebra's EPL programming guide; the data is fictitious. Run from
this directory, then regenerate the JSON from the repository root:

    python3 generate.py
    UPDATE_FIXTURES=1 cargo test -p phantompos-core --test pplb

and review the diff.
"""


def lines(*commands, encoding="ascii"):
    """One command per line, each ended by CR LF."""
    return "".join(c + "\r\n" for c in commands).encode(encoding)


fx = {}
fx["empty"] = b""
fx["minimal_text"] = b'N\nA50,50,0,3,1,1,N,"Hello"\nP1\n'

# The stage 9 test labels, same geometry as the ZPL ones: frame, separator,
# Code 128 in subset B (the bars of ZPL's default ^BC) and the text origins.
fx["test_label_100x50"] = lines(
    "I8,1,001",
    "q800",
    "Q400,24",
    "N",
    "X12,12,2,788,388",
    'A24,24,0,4,2,2,N,"Etiqueta de teste"',
    'A24,84,0,3,2,1,N,"Argox da farmácia"',
    'A24,128,0,2,1,1,N,"ÁÉÍÓÚ ãõ ç ÂÊÔ à"',
    "LO24,156,752,2",
    'A24,168,0,2,1,1,N,"100 x 50 mm · 203 dpi · cp850"',
    'B200,230,0,1B,2,2,80,N,"TESTE-0001"',
    'A300,318,0,2,1,1,N,"TESTE-0001"',
    "P1",
    encoding="cp850",
)
fx["test_label_100x50.300dpi"] = lines(
    "I8,1,001",
    "q1200",
    "Q600,36",
    "N",
    "X18,18,3,1182,582",
    'A36,36,0,4,2,2,N,"Etiqueta de teste"',
    'A36,126,0,3,2,1,N,"Argox da farmácia"',
    'A36,192,0,2,1,1,N,"ÁÉÍÓÚ ãõ ç ÂÊÔ à"',
    "LO36,240,1128,3",
    'A36,258,0,2,1,1,N,"100 x 50 mm · 300 dpi · cp850"',
    'B300,330,0,1B,3,3,120,N,"TESTE-0001"',
    'A450,462,0,2,1,1,N,"TESTE-0001"',
    "P1",
    encoding="cp850",
)


def shipping_label(dpi):
    """100 x 150 mm shipping-style label at 203 or 300 dpi (8 or 12
    dots/mm), in CP860, with a box and a Code 128 with its human readable
    line. The ZPL twin has a rounded box; PPLB boxes are square."""
    k = 8 if dpi == 203 else 12

    def d(mm):  # millimetres to dots
        return round(mm * k)

    t = 2 if dpi == 203 else 3  # thin line
    return lines(
        "I8,3,351",
        f"q{d(100)}",
        f"Q{d(150)},{d(3)}",
        "N",
        f"X{d(2)},{d(2)},{t},{d(98)},{d(148)}",
        f'A{d(5)},{d(5)},0,4,2,2,N,"Etiqueta de teste"',
        f'A{d(5)},{d(16)},0,3,1,1,N,"Argox emulando PPLB"',
        f"LO{d(5)},{d(26)},{d(90)},{t}",
        f'A{d(5)},{d(30)},0,2,1,1,N,"Destinatário: João Conceição"',
        f'A{d(5)},{d(36)},0,2,1,1,N,"Rua das Acácias, 120 · São Paulo"',
        f'A{d(5)},{d(42)},0,2,1,1,N,"100 x 150 mm · {dpi} dpi · cp860"',
        f"X{d(5)},{d(52)},{d(0.5)},{d(45)},{d(72)}",
        f'A{d(9)},{d(58)},0,3,1,2,N,"LOTE 42"',
        f'B{d(15)},{d(120)},0,1B,{2 if dpi == 203 else 3},2,{d(15)},B,"TESTE-0002"',
        "P1",
        encoding="cp860",
    )


fx["test_label_100x150"] = shipping_label(203)
fx["test_label_100x150.300dpi"] = shipping_label(300)

# Error states: logged, nothing printed.
for state in ["paperOut", "coverOpen", "offline"]:
    fx[f"test_label_100x50.{state}"] = fx["test_label_100x50"]

fx["fonts_1_to_5"] = lines(
    "Q400,24",
    "N",
    'A10,10,0,1,1,1,N,"Font 1 8x12"',
    'A10,30,0,2,1,1,N,"Font 2 10x16"',
    'A10,55,0,3,1,1,N,"Font 3 12x20"',
    'A10,85,0,4,1,1,N,"Font 4 14x24"',
    'A10,120,0,5,1,1,N,"FONT 5"',
    'A10,180,0,5,1,1,N,"Font 5"',  # no lowercase in font 5: approximate
    'A10,240,0,2,3,2,N,"3x2"',
    'A10,290,0,3,1,1,R,"reverse"',
    'A200,290,0,1,30,0,N,"clamped"',  # multipliers out of range
    "P1",
)
fx["fonts_1_to_5.300dpi"] = fx["fonts_1_to_5"]
fx["code_pages"] = (
    lines('N', 'A10,10,0,2,1,1,N,"default 437: ', encoding="ascii")[:-2]
    + b"\x87\x82\x80\"\r\n"
    + b"I8,1,001\r\n"
    + 'A10,40,0,2,1,1,N,"850: ção Ã Õ"\r\n'.encode("cp850")
    + b"I8,3,351\r\n"
    + 'A10,70,0,2,1,1,N,"860: ção Ã Õ"\r\n'.encode("cp860")
    + b"I8,A,001\r\n"
    + 'A10,100,0,2,1,1,N,"1252: ção € Ã"\r\n'.encode("cp1252")
    + b"I8,2,048\r\n"  # 852: not simulated, 1252 stays
    + 'A10,130,0,2,1,1,N,"still 1252: é"\r\n'.encode("cp1252")
    + b"P1\r\n"
)
fx["quotes_and_backslash"] = lines(
    "N",
    r'A10,10,0,3,1,1,N,"He said \"hi\""',
    r'A10,40,0,3,1,1,N,"C:\\labels\\"',
    r'A10,70,0,3,1,1,N,"a, b; c"',
    r'B10,110,0,1B,2,2,50,B,"A\"B\\C"',
    "P1",
)
fx["gap_and_media"] = lines(
    "q400",
    "Q240,24",
    "N",
    'A10,10,0,3,1,1,N,"gap 3 mm"',
    "P1",
    "Q160,0",
    "N",
    'A10,10,0,3,1,1,N,"continuous"',
    "P1",
    "Q200,B24,-16",
    "N",
    'A10,10,0,3,1,1,N,"black mark"',
    "P1",
)
fx["boxes_and_lines"] = lines(
    "N",
    "X10,10,4,300,150",
    "X400,150,2,320,20",  # end before start
    "LO10,200,300,8",
    "LO50,170,8,100",
    "LW60,190,40,30",
    "LE10,300,100,10",
    "LO0,0,0,10",  # zero width: nothing
    "P1",
)
fx["reference_point"] = lines(
    "R40,20",
    "N",
    'A0,0,0,2,1,1,N,"at 40,20"',
    "X0,40,2,100,100",
    "P1",
    "R0,0",
    "N",
    'A0,0,0,2,1,1,N,"origin"',
    "P1",
)
fx["code128_types"] = lines(
    "Q600,24",
    "N",
    'B10,10,0,1,2,2,60,B,"AB1234567CD"',
    'B10,110,0,1A,2,2,60,B,"ABC123"',
    'B10,210,0,1B,2,2,60,B,"abc>123"',
    'B10,310,0,1C,2,2,60,B,"12345678"',
    'B10,410,0,1C,2,2,60,N,"123"',  # odd digits in C: invalid
    'B10,450,0,1A,2,2,60,N,"lower"',  # lowercase in A: invalid
    'B400,10,0,0,2,2,60,N,"00012345678901234"',  # UCC: option
    'B400,110,0,3,2,5,60,N,"CODE39"',  # other symbology
    'B400,210,0,1,3,9,40,N,"WIDE"',  # module 3, wide ignored
    "P1",
)
fx["print_copies"] = lines(
    "N",
    'A10,10,0,3,1,1,N,"three sets of two"',
    "P3,2",
    "P",  # same buffer again, one label
    "N",
    "P1",  # empty buffer: a blank label
)
fx["settings_and_comments"] = lines(
    "; label settings",
    "D9",
    "S3",
    "OD",
    "ZT",
    "JF",
    "JB",
    "N",
    'A10,10,0,3,1,1,N,"settings do not draw"',
    "P1",
)
fx["unsupported_and_unknown"] = (
    lines(
        "N",
        'A10,10,1,3,1,1,N,"rotated"',
        'A10,40,0,A,1,1,N,"soft font"',
        'A10,70,0,3,1,1,N,"Lot "V01',
        'B10,100,2,1,2,2,50,N,"ROT"',
        "b10,160,P,400,100,0,0,2,4,0,0,0,0,\"pdf\"",
        'GG10,10,"LOGO"',
        "LS10,10,4,100,100",
        "V00,15,N,\"Name:\"",
        "C0,6,N,+1,\"Serial:\"",
        "U",
        "^ee",
        "?",
        "Hello there",
    )
    + b"GW10,200,2,2,\n\x00\xff\n\n"  # raster: 4 bytes (two are LF), then LF
    + lines("P1")
)
fx["form_storage"] = lines(
    'FK"FORM1"',
    'FS"FORM1"',
    "N",
    'A10,10,0,3,1,1,N,"stored, not drawn"',
    "P1",
    "FE",
    "N",
    'FR"FORM1"',
    'A10,40,0,3,1,1,N,"drawn"',
    "P1",
)
fx["incomplete_line"] = b'N\nA10,10,0,3,1,1,N,"no print"\nP1'
fx["outside_label"] = lines(
    "q200",
    "Q100,16",
    "N",
    'A150,10,0,3,1,1,N,"too long text"',
    "X150,40,2,250,60",
    "LO10,90,50,20",
    'B150,60,0,1B,2,2,30,N,"OUT"',
    "P1",
)
# The examples of Elgin's manual (commands A, B, X and Z), unchanged.
fx["elgin_manual_examples"] = lines(
    "N",
    "D9",
    "S3",
    "JF",
    "ZT",
    "Q480,24",
    "q832",
    'A50,30,0,1,1,1,N,"Esta e a fonte 1"',
    'A50,70,0,2,1,1,N,"Esta e a fonte 2"',
    'A50,110,0,3,1,1,N,"Esta e a fonte 3"',
    'A50,150,0,4,1,1,N,"Esta e a fonte 4"',
    'A50,200,0,5,1,1,R,"ESTA E A FONTE 5"',
    "P1",
    "N",
    'B20,20,0,E80,3,3,80,B,"1234567"',
    'B350,20,0,1,3,5,80,B,"A0B1C2D3"',
    'B250,220,0,E30,3,5,80,B,"789123456789"',
    "P1",
    "N",
    'A50,30,0,4,1,1,R,"RETANGULO"',
    "X50,80,3,750,350",
    "P1",
)

if __name__ == "__main__":
    for name, data in fx.items():
        with open(f"{name}.prn", "wb") as f:
            f.write(data)
    print(f"wrote {len(fx)} fixtures")
