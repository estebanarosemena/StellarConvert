# Translations

StellarConvert is written in English and translated into Spanish (`es`), Portuguese – Brazil (`pt`), Italian (`it`),
French (`fr`), Simplified Chinese (`zh`), Japanese (`ja`) and Russian (`ru`): the same languages as StellarHub, with
the same rules.

## How it works

- Each language has one JSON file per area: `src/i18n/<lang>/<area>.json`, a flat object
  `{ "English text": "translation" }`. Areas: `common` (core, the bridge to the app, the window), `shell` (the page
  itself: the top bar, the left panel, the palette, drag and drop), `convert` (the interface, `js/app.js`: the list, the
  right panel, Formats, History, menus, toasts, the engine's notes), `formats` (the catalog's format names that are
  words, like "Text" or "Matroska audio") and `settings` (`js/settings.js` and the updates, `js/update.js`). The list is `AREAS` in `js/i18n.js`. The same key may appear in
  several areas; all files of a language are merged, so keep a repeated key's translation identical.
- **Interface (JavaScript):** `R.t('Open a file')`, `R.t('{n} of {total}', { n, total })`. `js/i18n.js` loads the
  dictionaries before any other script, so `R.t` also works in top-level constants.
- **Static HTML:** `<b data-t>Settings</b>` translates its text; `data-t-attr="title aria-label placeholder"`
  translates those attributes (their English value is the key).
- Unknown text comes back in English, so a missing entry never breaks anything.
- The language is the `sc.lang` setting: `auto` (the system's language) or a code, chosen in Settings > Language.
  Changing it reloads the window.

## Rules for wrapping

- Wrap every sentence the user can read: labels, buttons, tooltips (`title`), `aria-label`, placeholders, toasts,
  empty states, errors, explanations, catalog names and descriptions.
- One key per complete sentence or label. Never build a sentence from translated fragments ("Found " + n + " files"):
  use placeholders, so word order can change: `R.t('Found {n} files', { n })`.
- Plurals: choose between two keys in the code (`n === 1 ? R.t('{n} file', { n }) : R.t('{n} files', { n })`).
- Keep HTML out of keys when possible (`<b>${R.t('Name')}</b>`). If a sentence has inline markup in the middle, the key
  may contain simple tags (`<b>`, `<i>`, `<br>`), and the translation must keep exactly the same tags.
- Do not translate: StellarConvert, StellarVisor, StellarHub, Stellar, FFmpeg, Windows, Linux and other product names (Markdown, Word, PDF,
  EPUB, SQLite, JSON, YAML, TOML, XML, CSV, ZIP, STL, OBJ, WebView2), file names and extensions, paths, units (KB, MB,
  GB, %, px), keyboard keys (Ctrl, Alt, Esc, Enter…), technical identifiers and values the code compares.
- Never translate a string the code later compares: compare a data attribute or state instead.
- Numbers and dates: `R.num(n, digits)` and `toLocaleString(R.i18n.locale)`, never a fixed locale.
- Placeholders inside a translation keep exactly the same `{names}`.
- Translations are inserted as HTML in many places: do not introduce `<`, `>` or `&` that the English key lacks.

## Tone

| | Address | Style |
|---|---|---|
| es | tú | Spain Spanish, natural and short, like Windows 11 in Spanish but warmer |
| pt | você | Brazilian Portuguese |
| it | tu | |
| fr | vous | |
| zh | 你 | Simplified Chinese, concise; no spaces between Chinese characters, a space between Chinese and Latin text/numbers is fine |
| ja | (no pronoun; polite form) | Japanese like Windows 11 in Japanese: です/ます in sentences, short noun phrases for labels and buttons; 、 and 。; a space between Japanese and Latin text/numbers |
| ru | вы | Russian like Windows 11 in Russian: short and human; infinitive or imperative for buttons; counts as «Файлов: {n}»; «ё» where it belongs |

Short labels stay short (buttons, tabs, chips must fit). Sentence case as in English (no Title Case).

## Glossary

| English | es | pt | it | fr | zh | ja | ru |
|---|---|---|---|---|---|---|---|
| Convert | Convertir | Converter | Converti | Convertir | 转换 | 変換 | Конвертировать |
| Formats | Formatos | Formatos | Formati | Formats | 格式 | 形式 | Форматы |
| History | Historial | Histórico | Cronologia | Historique | 历史记录 | 履歴 | История |
| Pictures | Imágenes | Imagens | Immagini | Images | 图片 | ピクチャ | Изображения |
| Sound | Sonido | Som | Suono | Son | 声音 | サウンド | Звук |
| Video | Vídeo | Vídeo | Video | Vidéo | 视频 | 動画 | Видео |
| Documents | Documentos | Documentos | Documenti | Documents | 文档 | ドキュメント | Документы |
| Tables and data | Tablas y datos | Tabelas e dados | Tabelle e dati | Tableaux et données | 表格和数据 | 表とデータ | Таблицы и данные |
| Archives | Comprimidos | Arquivos compactados | Archivi compressi | Archives | 压缩包 | アーカイブ | Архивы |
| Subtitles | Subtítulos | Legendas | Sottotitoli | Sous-titres | 字幕 | 字幕 | Субтитры |
| Pack into an archive | Comprimir en un archivo | Compactar em um arquivo | Comprimi in un archivio | Compresser dans une archive | 打包为压缩包 | アーカイブにまとめる | Упаковать в архив |
| New files go | Los archivos nuevos van | Os novos arquivos vão | I nuovi file vanno | Les nouveaux fichiers vont | 新文件保存到 | 新しいファイルの保存先 | Новые файлы сохраняются |
| Next to the originals | Junto a los originales | Ao lado dos originais | Accanto agli originali | À côté des originaux | 原文件旁边 | 元のファイルと同じ場所 | Рядом с оригиналами |
| In a folder | En una carpeta | Em uma pasta | In una cartella | Dans un dossier | 指定文件夹 | 指定したフォルダー | В папке |
| Convert to | Convertir a | Converter para | Converti in | Convertir en | 转换为 | 変換先 | Конвертировать в |
| Settings | Ajustes | Configurações | Impostazioni | Paramètres | 设置 | 設定 | Параметры |
| Deep space / Star chart | Espacio profundo / Carta estelar | Espaço profundo / Carta celeste | Spazio profondo / Carta celeste | Espace profond / Carte du ciel | 深空 / 星图 | 深宇宙 / 星図 | Глубокий космос / Звёздная карта |
| Dusk / Dawn | Crepúsculo / Alba | Crepúsculo / Alvorada | Crepuscolo / Alba | Crépuscule / Aube | 黄昏 / 黎明 | 夕暮れ / 夜明け | Сумерки / Рассвет |
| Eclipse / Zenith | Eclipse / Cénit | Eclipse / Zênite | Eclissi / Zenit | Éclipse / Zénith | 日食 / 天顶 | 日食 / 天頂 | Затмение / Зенит |

Words to watch: "Convert" is the verb (the section and the button); "Sound" is the kind of file (audio); "Pack into
an archive" is compressing files into a ZIP, 7z or TAR; "Combined" and "Archive" become file names. `tools/check.mjs` fails when a language misses a key or changes its {placeholders} or tags.

## Checking

`node tools/i18n.mjs --missing` lists, per language, the sentences that have no translation yet; `node tools/i18n.mjs
--sync` puts every sentence in its area's file and drops those the interface no longer uses. `node tools/check.mjs`
fails while any is missing or changes its placeholders.
