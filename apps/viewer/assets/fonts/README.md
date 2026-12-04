# Fonts

Both fonts are under the SIL Open Font License 1.1, with no reserved font name; their licences are next to them.

| File | Font | Source |
|---|---|---|
| `Inter-Variable.ttf` | Inter, by The Inter Project Authors | `ofl/inter/Inter[opsz,wght].ttf` of github.com/google/fonts |
| `GeistMono-Variable.ttf` | Geist Mono, by The Geist Project Authors | `ofl/geistmono/GeistMono[wght].ttf` of github.com/google/fonts |

They are cut down for the size of the web build (877 KB and 172 KB before, 73 KB and 27 KB after): the optical size of Inter is fixed at 14, the weight kept from 400 to 600, and the characters limited to Latin-1 and a few symbols. With fonttools:

```sh
U='U+0020-007E,U+00A0-00FF,U+0131,U+0152-0153,U+2013-2014,U+2018-201E,U+2022,U+2026,U+2032-2033,U+20AC,U+2190-2193,U+2212,U+2264-2265,U+2318'
fonttools varLib.instancer 'Inter[opsz,wght].ttf' opsz=14 wght=400:600 -o Inter-inst.ttf
pyftsubset Inter-inst.ttf --unicodes="$U" --layout-features='kern,liga,calt,tnum,case' --output-file=Inter-Variable.ttf
fonttools varLib.instancer 'GeistMono[wght].ttf' wght=400:600 -o GeistMono-inst.ttf
pyftsubset GeistMono-inst.ttf --unicodes="$U" --layout-features='kern' --output-file=GeistMono-Variable.ttf
```

Other characters fall back to egui's own fonts.
