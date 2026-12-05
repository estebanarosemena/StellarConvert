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
| Home | Inicio | Início | Home | Accueil | 主页 | ホーム | Главная |
| Viewers (the section and the catalog) | Visores | Visualizadores | Visualizzatori | Visionneuses | 查看器 | ビューアー | Просмотрщики |
| a viewer | un visor | um visualizador | un visualizzatore | une visionneuse | 查看器 | ビューアー | просмотрщик |
| Viewer store | Tienda de visores | Loja de visualizadores | Negozio di visualizzatori | Boutique de visionneuses | 查看器商店 | ビューアー ストア | Магазин просмотрщиков |
| Installed (the viewers) | Instalados | Instalados | Installati | Installées | 已安装 | インストール済み | Установленные |
| Official / Community | Oficiales / Comunidad | Oficiais / Comunidade | Ufficiali / Community | Officielles / Communauté | 官方 / 社区 | 公式 / コミュニティ | Официальные / Сообщество |
| Document | Documento | Documento | Documento | Document | 文档 | ドキュメント | Документ |
| Open (what is open) | Abiertos | Abertos | Aperti | Ouverts | 已打开 | 開いているファイル | Открытые |
| Pinned | Fijados | Fixados | Fissati | Épinglés | 已固定 | ピン留め | Закреплённые |
| Places | Lugares | Locais | Luoghi | Emplacements | 位置 | 場所 | Места |
| Drives | Discos | Unidades | Unità | Disques | 驱动器 | ドライブ | Диски |
| Read / Edit | Leer / Editar | Ler / Editar | Leggi / Modifica | Lire / Modifier | 阅读 / 编辑 | 閲覧 / 編集 | Чтение / Правка |
| sheet (the page a document is on) | hoja | folha | foglio | feuille | 页面 | シート | лист |
| Focus mode | Modo enfoque | Modo foco | Modalità focus | Mode concentration | 专注模式 | 集中モード | Режим фокуса |
| Settings | Ajustes | Configurações | Impostazioni | Paramètres | 设置 | 設定 | Параметры |
| Saved / Unsaved changes | Guardado / Cambios sin guardar | Salvo / Alterações não salvas | Salvato / Modifiche non salvate | Enregistré / Modifications non enregistrées | 已保存 / 未保存的更改 | 保存済み / 未保存の変更 | Сохранено / Несохранённые изменения |
| Deep space / Star chart | Espacio profundo / Carta estelar | Espaço profundo / Carta celeste | Spazio profondo / Carta celeste | Espace profond / Carte du ciel | 深空 / 星图 | 深宇宙 / 星図 | Глубокий космос / Звёздная карта |
| Dusk / Dawn | Crepúsculo / Alba | Crepúsculo / Alvorada | Crepuscolo / Alba | Crépuscule / Aube | 黄昏 / 黎明 | 夕暮れ / 夜明け | Сумерки / Рассвет |
| Eclipse / Zenith | Eclipse / Cénit | Eclipse / Zênite | Eclissi / Zenit | Éclipse / Zénith | 日食 / 天顶 | 日食 / 天頂 | Затмение / Зенит |

Words StellarHub uses in another sense (its dictionaries are the starting point for a new key): "Up" is going up one
folder here (not upload), "Desktop" the folder (not a desktop computer), "Free" the price (not free space), "To" an
e-mail's recipient, "Read" the reading mode, "Link" a link in a document (not a network link), "Fixed" a fixed-width
font. `tools/check.mjs` fails when a language misses a key or changes its {placeholders} or tags.

## Checking

`node tools/i18n.mjs --missing` lists, per language, the sentences that have no translation yet; `node tools/i18n.mjs
--sync` puts every sentence in its area's file and drops those the interface no longer uses. `node tools/check.mjs`
fails while any is missing or changes its placeholders.
