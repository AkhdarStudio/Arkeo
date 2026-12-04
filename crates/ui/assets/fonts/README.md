# Bundled Arabic UI font

Noto Sans Arabic, copyright 2022 The Noto Project Authors, licensed under **SIL OFL 1.1**
(`OFL.txt`). The full license is also included in the application's Licenses page through
`THIRD_PARTY_LICENSES.md` and its generation template `about.hbs`.

Source: `google/fonts`, `ofl/notosansarabic/NotoSansArabic[wdth,wght].ttf`, at commit
`8b0a1d0f5983c89bc2b93f1b5fb55f9e252744b5`.

The two bundled static faces were instantiated with fontTools 4.69.1's
`fontTools.varLib.instancer.instantiateVariableFont` at `wdth=100` and `wght=400` / `600`,
with `updateFontNames=True`. Legacy and typographic family names (name IDs 1 and 16) are
`Noto Sans Arabic`; subfamilies (2 and 17) are `Regular` / `SemiBold`, so DirectWrite selects
the appropriate weight from the same family. No glyph outlines or character mappings were
changed beyond variable-axis instancing.

The font is loaded into GPUI's private font collection before opening windows. It is not
installed into Windows and requires no network access at runtime. Arabic uses it when the
Font setting is Default; other languages keep Segoe UI Variable Text. An explicit custom
font choice always takes precedence.
