# Bundled editor fonts

`NovaEditorCJKSC-Regular.otf` and `NovaEditorCJKJP-Regular.otf` are
uncompressed subsets of Noto Sans CJK SC Regular and JP Regular,
distributed under the SIL Open Font License 1.1 in `OFL.txt`.
The script pins the upstream revision and embeds the license in the fonts.

To regenerate after changing the catalog, use Python 3 and FontTools 4.65.0:

```sh
python -m pip install fonttools==4.65.0
python crates/nova_editor/assets/fonts/subset_fonts.py
```

The script downloads the upstream sources. It includes GB2312 for SC
and EUC-JP (including JIS X 0212) for JP, plus the Latin, punctuation,
kana, and fullwidth glyphs available in the originals and every character
used by each locale's catalog and the editor's language names.
Building or running the editor does not require Python or a network connection.
