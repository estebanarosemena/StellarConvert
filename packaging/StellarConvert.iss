; StellarConvert installer (Inno Setup 6.7 or later), built the same way as StellarHub's and StellarVisor's.
; packaging/build-installer.ps1 draws the artwork (tools/make_installer_assets.py) and calls:
;   ISCC.exe /DAppVersion=1.0.0 /DAppExeSrc=<full path of stellarconvert.exe> packaging\StellarConvert.iss
; (AppExeSrc: an absolute path, or one relative to this folder; in CI it is src-tauri\target\release\stellarconvert.exe)
;
; What it does, and nothing else: copies stellarconvert.exe (the whole app: Tauri embeds the interface in it) and the
; LICENSE to the user's own programs folder (%LOCALAPPDATA%\Programs, no administrator rights, no Windows prompt) or,
; if the user picks "for all users", to Program Files; adds a Start menu shortcut, downloads and installs the WebView2
; runtime from Microsoft only if Windows lacks it, applies the choices made on the options page (desktop shortcut, the
; "Convert with StellarConvert" entry in the right-click menu, opening it at the end) and registers a normal
; uninstaller (uninstall\unins000.exe in the install folder: src-tauri/src/update.rs looks for it, and for this AppId's
; uninstall entry, to know that a copy was installed and can update itself).
; FFmpeg is not in the installer: the app downloads it when the person asks (src-tauri/src/ffmpeg.rs).
;
; StellarConvert is a converter, not a viewer: it never becomes the app that opens a kind of file. It registers no
; ProgID, no default, no "Open with" entry and no file-type icon. What it adds instead, only if ticked on the options
; page (ticked on a first install, an upgrade keeps the previous choice), is one verb in the right-click menu:
; - under HKCU (per-user install) or HKLM (all users, 64-bit view); HKA in [Registry] is that root:
;   Software\Classes\SystemFileAssociations\.<ext>\shell\StellarConvert for every extension StellarConvert reads (the
;   catalog, src/js/catalog.js: tools/check.mjs checks that the list below is the same), and
;   Software\Classes\Directory\shell\StellarConvert for folders. SystemFileAssociations adds a verb to an extension
;   whatever app opens it, without touching its default or its Open with list.
; - each with its name in the wizard's language (MUIVerb), the program's icon and the command
;   "{app}\stellarconvert.exe" "%1". Several files selected: Explorer starts one copy per file, and each hands its file
;   to the copy already open (the single-instance plugin, src-tauri/src/main.rs), so they all land in one list.
;   MultiSelectModel=Player keeps the entry when more than 15 files are selected (the default model hides it then).
; - on Windows 11 such a verb is in the full menu (Show more options, or Shift+F10), as for every app that is not
;   packaged.
; - compound extensions are left out (tar.gz): Windows only ever looks at the last one (.gz), which StellarConvert
;   does not read on its own; .tgz is there.
; An unticked entry gets nothing, and what an earlier install wrote for it is removed. Uninstalling removes all of it;
; Explorer is told each time (ChangesAssociations).
;
; /ALLUSERS and /CURRENTUSER choose the mode from the command line (silent installs default to the current user); an
; existing all-users install is upgraded in place whichever is given (UsePreviousPrivileges).
; The wizard follows the Windows display language (English, Spanish, Portuguese, Italian, French, Chinese, Japanese or
; Russian); /LANG=spanish (english, portuguese, italian, french, chinesesimplified, japanese, russian) forces one.
; Silent installs (the app's own updates among them) keep the previous choices, or use the defaults on a first install
; (the right-click entry on, no desktop shortcut, StellarConvert is not opened at the end). They can also set them:
;   /OPTIONS=desktop,menu,run   (the ones listed are turned on, the rest off; menu is the right-click entry)

#ifndef AppVersion
  #error Pass the version: ISCC /DAppVersion=x.y.z /DAppExeSrc=<path of stellarconvert.exe> StellarConvert.iss
#endif
#ifndef AppExeSrc
  #error Pass the program: ISCC /DAppExeSrc=<path of stellarconvert.exe> /DAppVersion=x.y.z StellarConvert.iss
#endif

#define AppName "StellarConvert"
#define AppExe "stellarconvert.exe"
#define AppUrl "https://github.com/estebanarosemena/StellarConvert"
; the app's identifier (src-tauri/tauri.conf.json): its shortcuts' AppUserModelID and the folder of its data
#define AppId "com.estebanarosemena.stellarconvert"
#define A "..\build\installer-assets\"
; the right-click verb's key name, under each extension's shell key and the folders' (removed by [Code] too)
#define Verb "StellarConvert"

[Setup]
; never change AppId: Windows uses it to recognize upgrades and the uninstaller (src-tauri/src/update.rs reads its
; uninstall entry, {604BF64D-...}_is1)
AppId={{604BF64D-8B08-4046-9AC4-1075225244CF}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=Esteban Arosemena
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}/issues
AppUpdatesURL={#AppUrl}/releases
AppCopyright=Copyright (C) Esteban Arosemena. GNU GPL v3.
AppComments=A very light converter for your files.

DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
DisableDirPage=auto
; the options page is the last step: its button says Install (see CurPageChanged)
DisableReadyPage=yes
DisableWelcomePage=no
; no language dialog: the wizard always follows the Windows display language
ShowLanguageDialog=no
LanguageDetectionMethod=uilanguage
UsePreviousLanguage=no
; per-user by default (no administrator rights, no UAC, installs into %LOCALAPPDATA%\Programs): the setup offers
; "Install for me only (recommended)" or "for all users", and /ALLUSERS or /CURRENTUSER decide silently. An install
; that already exists keeps its mode, so an all-users install upgrades in place.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
UsePreviousPrivileges=yes
UsedUserAreasWarning=no
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; WebView2 needs Windows 10 1809 or later
MinVersion=10.0.17763

; dark "polar" style on the Stellar deep-space navy, title bar included, no divider lines
WizardStyle=modern dark polar hidebevels includetitlebar
WizardBackColor=#0A1122
WizardBackImageFile={#A}wizard-back-596.png,{#A}wizard-back-796.png,{#A}wizard-back-994.png,{#A}wizard-back-1272.png,{#A}wizard-back-1630.png
WizardImageFile={#A}wizard-202.png,{#A}wizard-269.png,{#A}wizard-336.png,{#A}wizard-403.png,{#A}wizard-534.png
WizardSmallImageFile={#A}wizard-small-58.png,{#A}wizard-small-77.png,{#A}wizard-small-97.png,{#A}wizard-small-116.png,{#A}wizard-small-159.png
SetupIconFile={#A}StellarConvert.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
; Inno names the uninstaller unins000.exe; keep it out of sight in its own folder (it is used from Settings > Apps, and
; src-tauri/src/update.rs looks for uninstall\unins000.exe to know this copy was installed)
UninstallFilesDir={app}\uninstall
; the right-click entries are added or removed: Explorer refreshes its menus at the end (also on uninstall)
ChangesAssociations=yes

OutputDir=..\dist
; the name src-tauri/src/update.rs downloads (setup_name): change both or none
OutputBaseFilename=StellarConvert_{#AppVersion}_x64-setup
Compression=lzma2/ultra64
SolidCompression=yes
LZMAUseSeparateProcess=yes

; StellarConvert has no "quit" command line: a running copy is closed through the Restart Manager, which lists it on
; the Preparing to Install page and asks before closing it (silent installs close it themselves). The uninstaller
; closes it too (CloseRunningApp).
CloseApplications=yes
RestartApplications=no
SetupLogging=yes
; one Setup at a time: a second one (started by hand while an update installs) says so instead of writing the same
; files and registry keys at once
SetupMutex=StellarConvertSetup,Global\StellarConvertSetup

VersionInfoVersion={#AppVersion}
VersionInfoCompany=Esteban Arosemena
VersionInfoDescription={#AppName} Setup
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}
VersionInfoCopyright=Copyright (C) Esteban Arosemena

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "portuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
; unofficial translation from the Inno Setup project (jrsoftware/issrc, tag is-6_7_3), unchanged (as in StellarHub)
Name: "chinesesimplified"; MessagesFile: "languages\ChineseSimplified.isl"
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Messages]
; no boilerplate about the buttons on the welcome and finish pages
ClickNext=
ClickFinish=
english.WelcomeLabel1=Welcome to StellarConvert
english.WelcomeLabel2=This will install [name/ver] on your PC.%n%nPictures, iPhone photos, music, videos, documents, tables, archives and subtitles, turned into the format you need: many at once, on your own computer.
english.FinishedHeadingLabel=StellarConvert is ready
english.FinishedLabelNoIcons=StellarConvert is installed.
english.FinishedLabel=StellarConvert is installed. You can open it any time from the Start menu, or right-click a file to convert it.
spanish.WelcomeLabel1=Te damos la bienvenida a StellarConvert
spanish.WelcomeLabel2=Se instalará [name/ver] en tu PC.%n%nImágenes, fotos del iPhone, música, vídeos, documentos, tablas, archivos comprimidos y subtítulos, en el formato que necesitas: muchos a la vez y en tu propio ordenador.
spanish.FinishedHeadingLabel=StellarConvert está listo
spanish.FinishedLabelNoIcons=StellarConvert ya está instalado.
spanish.FinishedLabel=StellarConvert ya está instalado. Puedes abrirlo cuando quieras desde el menú Inicio o hacer clic derecho en un archivo para convertirlo.
portuguese.WelcomeLabel1=Boas-vindas ao StellarConvert
portuguese.WelcomeLabel2=O [name/ver] será instalado no seu PC.%n%nImagens, fotos do iPhone, músicas, vídeos, documentos, planilhas, arquivos compactados e legendas no formato de que você precisa: vários de uma vez, no seu próprio computador.
portuguese.FinishedHeadingLabel=O StellarConvert está pronto
portuguese.FinishedLabelNoIcons=O StellarConvert foi instalado.
portuguese.FinishedLabel=O StellarConvert foi instalado. Você pode abri-lo quando quiser pelo menu Iniciar ou clicar com o botão direito em um arquivo para convertê-lo.
italian.WelcomeLabel1=Benvenuto in StellarConvert
italian.WelcomeLabel2=Verrà installato [name/ver] sul tuo PC.%n%nImmagini, foto dell'iPhone, musica, video, documenti, tabelle, archivi e sottotitoli nel formato che ti serve: tanti insieme, sul tuo computer.
italian.FinishedHeadingLabel=StellarConvert è pronto
italian.FinishedLabelNoIcons=StellarConvert è installato.
italian.FinishedLabel=StellarConvert è installato. Puoi aprirlo in qualsiasi momento dal menu Start o fare clic destro su un file per convertirlo.
french.WelcomeLabel1=Bienvenue dans StellarConvert
french.WelcomeLabel2=[name/ver] va être installé sur votre PC.%n%nImages, photos d'iPhone, musique, vidéos, documents, tableaux, archives et sous-titres, dans le format qu'il vous faut : plusieurs à la fois, sur votre propre ordinateur.
french.FinishedHeadingLabel=StellarConvert est prêt
french.FinishedLabelNoIcons=StellarConvert est installé.
french.FinishedLabel=StellarConvert est installé. Vous pouvez l'ouvrir à tout moment depuis le menu Démarrer, ou faire un clic droit sur un fichier pour le convertir.
chinesesimplified.WelcomeLabel1=欢迎使用 StellarConvert
chinesesimplified.WelcomeLabel2=即将在您的电脑上安装 [name/ver]。%n%n图片、iPhone 照片、音乐、视频、文档、表格、压缩包和字幕，转换成您需要的格式：一次转换多个，全部在您自己的电脑上完成。
chinesesimplified.FinishedHeadingLabel=StellarConvert 已准备就绪
chinesesimplified.FinishedLabelNoIcons=StellarConvert 已安装完成。
chinesesimplified.FinishedLabel=StellarConvert 已安装完成。您可以随时从“开始”菜单打开它，或右键单击文件进行转换。
japanese.WelcomeLabel1=StellarConvert へようこそ
japanese.WelcomeLabel2=お使いの PC に [name/ver] をインストールします。%n%n画像、iPhone の写真、音楽、動画、ドキュメント、表、アーカイブ、字幕を必要な形式に: まとめて、お使いのコンピューター上で変換します。
japanese.FinishedHeadingLabel=StellarConvert の準備ができました
japanese.FinishedLabelNoIcons=StellarConvert がインストールされました。
japanese.FinishedLabel=StellarConvert がインストールされました。スタート メニューからいつでも開けるほか、ファイルを右クリックして変換することもできます。
russian.WelcomeLabel1=Добро пожаловать в StellarConvert
russian.WelcomeLabel2=Программа установит [name/ver] на ваш компьютер.%n%nИзображения, фото с iPhone, музыка, видео, документы, таблицы, архивы и субтитры — в нужном вам формате: сразу много файлов и прямо на вашем компьютере.
russian.FinishedHeadingLabel=StellarConvert готов к работе
russian.FinishedLabelNoIcons=StellarConvert установлен.
russian.FinishedLabel=StellarConvert установлен. Открыть его можно в любой момент из меню «Пуск», а преобразовать файл — щёлкнув его правой кнопкой мыши.

[CustomMessages]
english.AppTagline=A very light converter for your files
english.InfoInstalls=Installs StellarConvert. If Windows does not have the Microsoft Edge WebView2 Runtime yet, it is downloaded from Microsoft and installed too. FFmpeg, for music and videos, is downloaded from the app only if you ask for it.
english.InfoRequires=Requires Windows 10 (version 1809) or later, 64-bit.
english.InfoFree=Free and open source under the GNU GPL v3. No ads, no account.
english.LinkGitHub=StellarConvert on GitHub
english.OptionsTitle=Choose your options
english.OptionsDesc=A few choices before StellarConvert is installed.
english.OptDesktop=Add a shortcut to the desktop
english.OptMenu=Add "Convert with StellarConvert" to the right-click menu
english.OptMenuHint=For folders and for every kind of file StellarConvert can convert. No file changes the app it opens with. On Windows 11 it is under "Show more options".
english.OptRun=Open StellarConvert when the installation finishes
english.RunWebView=Installing the Microsoft Edge WebView2 Runtime...
english.UninstRemoveData=Also remove your StellarConvert settings, and FFmpeg if StellarConvert downloaded it?%n%nChoose No to keep them for a future installation.
english.MenuConvert=Convert with StellarConvert

spanish.AppTagline=Un conversor muy ligero para tus archivos
spanish.InfoInstalls=Instala StellarConvert. Si Windows aún no tiene Microsoft Edge WebView2 Runtime, también lo descarga de Microsoft y lo instala. FFmpeg, para música y vídeos, se descarga desde la aplicación solo si lo pides.
spanish.InfoRequires=Requiere Windows 10 (versión 1809) o posterior, de 64 bits.
spanish.InfoFree=Gratis y de código abierto, con licencia GNU GPL v3. Sin anuncios ni cuentas.
spanish.LinkGitHub=StellarConvert en GitHub
spanish.OptionsTitle=Elige tus opciones
spanish.OptionsDesc=Unas pocas decisiones antes de instalar StellarConvert.
spanish.OptDesktop=Crear un acceso directo en el escritorio
spanish.OptMenu=Añadir «Convertir con StellarConvert» al menú del clic derecho
spanish.OptMenuHint=Para las carpetas y para cada tipo de archivo que StellarConvert puede convertir. Ningún archivo cambia la aplicación con la que se abre. En Windows 11 está en «Mostrar más opciones».
spanish.OptRun=Abrir StellarConvert al terminar la instalación
spanish.RunWebView=Instalando Microsoft Edge WebView2 Runtime...
spanish.UninstRemoveData=¿Eliminar también tu configuración de StellarConvert, y FFmpeg si StellarConvert lo descargó?%n%nElige No para conservarlos para una futura instalación.
spanish.MenuConvert=Convertir con StellarConvert

portuguese.AppTagline=Um conversor muito leve para os seus arquivos
portuguese.InfoInstalls=Instala o StellarConvert. Se o Windows ainda não tiver o Microsoft Edge WebView2 Runtime, ele também é baixado da Microsoft e instalado. O FFmpeg, para músicas e vídeos, é baixado pelo aplicativo somente se você pedir.
portuguese.InfoRequires=Requer o Windows 10 (versão 1809) ou posterior, de 64 bits.
portuguese.InfoFree=Gratuito e de código aberto, sob a licença GNU GPL v3. Sem anúncios e sem conta.
portuguese.LinkGitHub=StellarConvert no GitHub
portuguese.OptionsTitle=Escolha suas opções
portuguese.OptionsDesc=Algumas escolhas antes de instalar o StellarConvert.
portuguese.OptDesktop=Criar um atalho na área de trabalho
portuguese.OptMenu=Adicionar "Converter com o StellarConvert" ao menu do botão direito
portuguese.OptMenuHint=Para pastas e para cada tipo de arquivo que o StellarConvert pode converter. Nenhum arquivo muda o aplicativo com que é aberto. No Windows 11, fica em "Mostrar mais opções".
portuguese.OptRun=Abrir o StellarConvert quando a instalação terminar
portuguese.RunWebView=Instalando o Microsoft Edge WebView2 Runtime...
portuguese.UninstRemoveData=Remover também as suas configurações do StellarConvert, e o FFmpeg se o StellarConvert o baixou?%n%nEscolha Não para mantê-los para uma instalação futura.
portuguese.MenuConvert=Converter com o StellarConvert

italian.AppTagline=Un convertitore leggerissimo per i tuoi file
italian.InfoInstalls=Installa StellarConvert. Se Windows non ha ancora Microsoft Edge WebView2 Runtime, viene scaricato da Microsoft e installato. FFmpeg, per musica e video, viene scaricato dall'app solo se lo chiedi.
italian.InfoRequires=Richiede Windows 10 (versione 1809) o successivo, a 64 bit.
italian.InfoFree=Gratuito e open source, con licenza GNU GPL v3. Niente pubblicità, nessun account.
italian.LinkGitHub=StellarConvert su GitHub
italian.OptionsTitle=Scegli le tue opzioni
italian.OptionsDesc=Qualche scelta prima di installare StellarConvert.
italian.OptDesktop=Crea un collegamento sul desktop
italian.OptMenu=Aggiungi "Converti con StellarConvert" al menu del clic destro
italian.OptMenuHint=Per le cartelle e per ogni tipo di file che StellarConvert sa convertire. Nessun file cambia l'app con cui si apre. In Windows 11 si trova in "Mostra altre opzioni".
italian.OptRun=Apri StellarConvert al termine dell'installazione
italian.RunWebView=Installazione di Microsoft Edge WebView2 Runtime...
italian.UninstRemoveData=Vuoi rimuovere anche le impostazioni di StellarConvert, e FFmpeg se StellarConvert lo ha scaricato?%n%nScegli No per conservarli per una futura installazione.
italian.MenuConvert=Converti con StellarConvert

french.AppTagline=Un convertisseur très léger pour vos fichiers
french.InfoInstalls=Installe StellarConvert. Si Windows n'a pas encore Microsoft Edge WebView2 Runtime, il est aussi téléchargé depuis Microsoft et installé. FFmpeg, pour la musique et les vidéos, n'est téléchargé depuis l'application que si vous le demandez.
french.InfoRequires=Nécessite Windows 10 (version 1809) ou ultérieur, 64 bits.
french.InfoFree=Gratuit et open source, sous licence GNU GPL v3. Sans publicité, sans compte.
french.LinkGitHub=StellarConvert sur GitHub
french.OptionsTitle=Choisissez vos options
french.OptionsDesc=Quelques choix avant d'installer StellarConvert.
french.OptDesktop=Créer un raccourci sur le bureau
french.OptMenu=Ajouter « Convertir avec StellarConvert » au menu du clic droit
french.OptMenuHint=Pour les dossiers et chaque type de fichier que StellarConvert sait convertir. Aucun fichier ne change d'application d'ouverture. Sous Windows 11, il se trouve dans « Afficher d'autres options ».
french.OptRun=Ouvrir StellarConvert à la fin de l'installation
french.RunWebView=Installation de Microsoft Edge WebView2 Runtime...
french.UninstRemoveData=Supprimer également vos paramètres StellarConvert, ainsi que FFmpeg si StellarConvert l'a téléchargé ?%n%nChoisissez Non pour les conserver en vue d'une future installation.
french.MenuConvert=Convertir avec StellarConvert

chinesesimplified.AppTagline=一款非常轻巧的文件转换器
chinesesimplified.InfoInstalls=安装 StellarConvert。如果 Windows 尚未安装 Microsoft Edge WebView2 Runtime，也会从 Microsoft 下载并安装。用于音乐和视频的 FFmpeg 只会在您要求时从应用中下载。
chinesesimplified.InfoRequires=需要 64 位 Windows 10（版本 1809）或更高版本。
chinesesimplified.InfoFree=免费开源，采用 GNU GPL v3 许可证。无广告，无需账户。
chinesesimplified.LinkGitHub=GitHub 上的 StellarConvert
chinesesimplified.OptionsTitle=选择您的选项
chinesesimplified.OptionsDesc=安装 StellarConvert 之前的几个选择。
chinesesimplified.OptDesktop=创建桌面快捷方式
chinesesimplified.OptMenu=在右键菜单中添加“使用 StellarConvert 转换”
chinesesimplified.OptMenuHint=适用于文件夹以及 StellarConvert 能转换的每种文件。不会更改任何文件的打开方式。在 Windows 11 中，它位于“显示更多选项”中。
chinesesimplified.OptRun=安装完成后打开 StellarConvert
chinesesimplified.RunWebView=正在安装 Microsoft Edge WebView2 Runtime...
chinesesimplified.UninstRemoveData=是否同时删除 StellarConvert 的设置，以及 StellarConvert 下载的 FFmpeg？%n%n选择“否”可将其保留，供以后安装时使用。
chinesesimplified.MenuConvert=使用 StellarConvert 转换

japanese.AppTagline=ファイルのためのとても軽いコンバーター
japanese.InfoInstalls=StellarConvert をインストールします。Windows に Microsoft Edge WebView2 Runtime がまだない場合は、Microsoft からダウンロードしてインストールします。音楽や動画用の FFmpeg は、ご希望の場合にのみアプリからダウンロードされます。
japanese.InfoRequires=Windows 10 (バージョン 1809) 以降の 64 ビット版が必要です。
japanese.InfoFree=GNU GPL v3 ライセンスの無料のオープンソース ソフトウェアです。広告もアカウントもありません。
japanese.LinkGitHub=GitHub の StellarConvert
japanese.OptionsTitle=オプションの選択
japanese.OptionsDesc=StellarConvert をインストールする前に、いくつか選んでください。
japanese.OptDesktop=デスクトップにショートカットを作成する
japanese.OptMenu=右クリック メニューに「StellarConvert で変換」を追加する
japanese.OptMenuHint=フォルダーと、StellarConvert が変換できるすべての種類のファイルが対象です。ファイルを開くアプリは変更されません。Windows 11 では「その他のオプションを確認」の中にあります。
japanese.OptRun=インストールの完了後に StellarConvert を開く
japanese.RunWebView=Microsoft Edge WebView2 Runtime をインストールしています...
japanese.UninstRemoveData=StellarConvert の設定と、StellarConvert がダウンロードした FFmpeg も削除しますか?%n%n今後のインストールのために残す場合は「いいえ」を選んでください。
japanese.MenuConvert=StellarConvert で変換

russian.AppTagline=Очень лёгкий конвертер для ваших файлов
russian.InfoInstalls=Устанавливает StellarConvert. Если в Windows ещё нет Microsoft Edge WebView2 Runtime, он тоже будет скачан с сайта Microsoft и установлен. FFmpeg для музыки и видео скачивается из приложения, только если вы об этом попросите.
russian.InfoRequires=Требуется 64-разрядная Windows 10 (версия 1809) или новее.
russian.InfoFree=Бесплатная программа с открытым исходным кодом по лицензии GNU GPL v3. Без рекламы и учётных записей.
russian.LinkGitHub=StellarConvert на GitHub
russian.OptionsTitle=Выберите параметры
russian.OptionsDesc=Несколько настроек перед установкой StellarConvert.
russian.OptDesktop=Создать ярлык на рабочем столе
russian.OptMenu=Добавить «Конвертировать с помощью StellarConvert» в контекстное меню
russian.OptMenuHint=Для папок и для всех типов файлов, которые умеет преобразовывать StellarConvert. Программы, которыми открываются файлы, не меняются. В Windows 11 пункт находится в разделе «Показать дополнительные параметры».
russian.OptRun=Открыть StellarConvert после завершения установки
russian.RunWebView=Установка Microsoft Edge WebView2 Runtime...
russian.UninstRemoveData=Удалить также параметры StellarConvert и FFmpeg, если StellarConvert его скачал?%n%nВыберите «Нет», чтобы сохранить их для будущей установки.
russian.MenuConvert=Конвертировать с помощью StellarConvert

[Files]
Source: "{#AppExeSrc}"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
; the WebView2 bootstrapper comes straight from Microsoft, and only if Windows does not have the runtime yet
Source: "https://go.microsoft.com/fwlink/p/?LinkId=2124703"; DestDir: "{tmp}"; DestName: "MicrosoftEdgeWebview2Setup.exe"; ExternalSize: 2097152; Flags: external download ignoreversion deleteafterinstall; Check: NeedsWebView2

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "{#AppId}"; Comment: "{cm:AppTagline}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; AppUserModelID: "{#AppId}"; Comment: "{cm:AppTagline}"; Check: WantDesktopIcon

[Registry]
; ---- see the header. HKA is HKCU for a per-user install, HKLM for all users (the 64-bit view, as the install is 64-bit).
; Only the right-click entry, and only if ticked (WantMenu): no file type, no default, no "Open with".
#define Ext ""
#define Rest ""
#define AllExts ""
; one extension (the first word of Rest): the verb under SystemFileAssociations\.<ext>, its name in the wizard's
; language, the program's icon, and the command; the list for [Code] (removing the entry) grows by one
#sub ExtLines
  #define Ext Pos(" ", Rest) ? Copy(Rest, 1, Pos(" ", Rest) - 1) : Rest
  #expr AllExts = AllExts + " ." + Ext
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.{#Ext}"; Flags: uninsdeletekeyifempty; Check: WantMenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.{#Ext}\shell"; Flags: uninsdeletekeyifempty; Check: WantMenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.{#Ext}\shell\{#Verb}"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{cm:MenuConvert}"; Flags: uninsdeletekey; Check: WantMenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.{#Ext}\shell\{#Verb}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#AppExe},0"; Check: WantMenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.{#Ext}\shell\{#Verb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Check: WantMenu
Root: HKA; Subkey: "Software\Classes\SystemFileAssociations\.{#Ext}\shell\{#Verb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Check: WantMenu
#endsub
; one kind of the catalog: each of its extensions (Rest, separated by spaces)
#sub KindLines
  #for {Rest = Rest; Rest != ""; Rest = Pos(" ", Rest) ? Copy(Rest, Pos(" ", Rest) + 1, Len(Rest)) : ""} ExtLines
#endsub
; every extension StellarConvert reads, by kind, as src/js/catalog.js lists them ("ext" of each format; tools/check.mjs
; fails when they differ). Not tar.gz: see the header.
; pictures
#expr Rest = "png apng jpg jpeg jpe jfif webp gif bmp dib ico tiff tif tga qoi pnm ppm pgm pbm pam hdr heic heif hif svg"
#expr KindLines
; PDF
#expr Rest = "pdf"
#expr KindLines
; music and sound
#expr Rest = "mp3 wav wave flac m4a aac m4b ogg oga opus aiff aif aifc wma amr ac3 eac3 mka"
#expr KindLines
; videos
#expr Rest = "mp4 m4v mov qt mkv webm avi wmv asf flv 3gp 3g2 mpg mpeg m2v vob ts mts m2ts ogv"
#expr KindLines
; documents
#expr Rest = "md markdown mdown mkd html htm xhtml txt text docx"
#expr KindLines
; data and tables
#expr Rest = "csv tsv tab json jsonl ndjson yaml yml toml xml xlsx xlsm xlsb xls ods"
#expr KindLines
; archives
#expr Rest = "zip 7z tar tgz"
#expr KindLines
; subtitles
#expr Rest = "srt vtt ass ssa lrc sbv"
#expr KindLines
; folders: everything inside that StellarConvert can convert (the app looks through it)
Root: HKA; Subkey: "Software\Classes\Directory\shell\{#Verb}"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{cm:MenuConvert}"; Flags: uninsdeletekey; Check: WantMenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\{#Verb}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#AppExe},0"; Check: WantMenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\{#Verb}"; ValueType: string; ValueName: "MultiSelectModel"; ValueData: "Player"; Check: WantMenu
Root: HKA; Subkey: "Software\Classes\Directory\shell\{#Verb}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExe}"" ""%1"""; Check: WantMenu

[Run]
; (an all-users install runs elevated: the bootstrapper is checked and run from a copy in the install folder, where
; only administrators can write, never from the user's %TEMP%; see WebView2SetupTrusted)
Filename: "{code:WebView2Setup}"; Parameters: "/silent /install"; StatusMsg: "{cm:RunWebView}"; Check: NeedsWebView2 and WebView2SetupTrusted; Flags: waituntilterminated

[UninstallDelete]
; the WebView2 bootstrapper's copy of an all-users install (normally deleted at the end of Setup)
Type: filesandordirs; Name: "{app}\webview2"

[Code]
const
  WebView2Key = 'SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  WebView2Key32 = 'SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  HintColor = $C3AB9E;  { #9EABC3, the app's muted text (TColor is BGR) }
  { every extension of [Registry], with its dot, separated by spaces }
  MenuExts = '{#Trim(AllExts)}';
  MenuVerb = '{#Verb}';

var
  OptionsPage: TWizardPage;
  DesktopBox, MenuBox, RunBox: TNewCheckBox;
  WasDesktop: Boolean;

{ ---------- WebView2 ---------- }

function HasWebView2In(Root: Integer; Key: String): Boolean;
var
  V: String;
begin
  Result := RegQueryStringValue(Root, Key, 'pv', V) and (V <> '') and (V <> '0.0.0.0');
end;

{ Microsoft's documented check: the runtime's version under EdgeUpdate, per machine or per user }
function NeedsWebView2: Boolean;
begin
  Result := not (HasWebView2In(HKLM, WebView2Key32) or HasWebView2In(HKLM, WebView2Key) or
                 HasWebView2In(HKCU, WebView2Key));
end;

{ Where the WebView2 bootstrapper runs from. Setup's temporary folder is inside the user's %TEMP%, which any program
  running as the user can change: fine for a per-user install (Setup is not elevated), but an all-users install runs
  elevated, so there it is copied into the install folder (Program Files: administrators only) and checked and run
  from that copy, which is deleted at the end. }
function WebView2Setup(Param: String): String;
begin
  if IsAdminInstallMode then
    Result := ExpandConstant('{app}\webview2\MicrosoftEdgeWebview2Setup.exe')
  else
    Result := ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe');
end;

{ the downloaded bootstrapper only runs if Windows says it is signed by Microsoft. PowerShell gets only its own
  modules (an elevated PowerShell would otherwise look in the user's Documents\WindowsPowerShell\Modules first). }
function WebView2SetupTrusted: Boolean;
var
  F: String;
  Code: Integer;
begin
  F := WebView2Setup('');
  if IsAdminInstallMode then
  begin
    ForceDirectories(ExtractFileDir(F));
    DeleteFile(F);
    if not CopyFile(ExpandConstant('{tmp}\MicrosoftEdgeWebview2Setup.exe'), F, False) then
    begin
      Log('Could not copy the WebView2 bootstrapper into the install folder: not running it.');
      Result := False;
      exit;
    end;
  end;
  Result := Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -Command "$env:PSModulePath = $PSHOME + ''\Modules''; ' +
    'Import-Module ($PSHOME + ''\Modules\Microsoft.PowerShell.Security''); ' +
    '$s = Microsoft.PowerShell.Security\Get-AuthenticodeSignature -LiteralPath ''' + F + '''; ' +
    'if ($s.Status -eq ''Valid'' -and $s.SignerCertificate.Subject -match ''O=Microsoft Corporation'') { exit 0 } else { exit 1 }"',
    '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
  if not Result then
    Log('The downloaded WebView2 bootstrapper is not signed by Microsoft: not running it.');
end;

{ ---------- the right-click entry ---------- }

function ClassesRoot: Integer;
begin
  if IsAdminInstallMode then Result := HKLM else Result := HKCU;
end;

{ the Nth item (from 0) of a list separated by Sep }
function Item(const List, Sep: String; N: Integer): String;
var
  S: String;
  P: Integer;
begin
  S := List;
  while N > 0 do
  begin
    P := Pos(Sep, S);
    if P = 0 then
      S := ''
    else
      S := Copy(S, P + Length(Sep), Length(S));
    N := N - 1;
  end;
  P := Pos(Sep, S);
  if P > 0 then
    Result := Copy(S, 1, P - 1)
  else
    Result := S;
end;

{ the verb under Software\Classes\<Key>\shell, and the keys that leaves empty (Key itself only if Prune: an
  extension's key under SystemFileAssociations was made for the verb, the folders' Directory key never is) }
procedure RemoveVerb(Root: Integer; const Key: String; Prune: Boolean);
var
  K: String;
begin
  K := 'Software\Classes\' + Key;
  RegDeleteKeyIncludingSubkeys(Root, K + '\shell\' + MenuVerb);
  RegDeleteKeyIfEmpty(Root, K + '\shell');
  if Prune then
    RegDeleteKeyIfEmpty(Root, K);
end;

{ Everything [Registry] writes, removed: when the entry is unticked (what an earlier install wrote goes) and by the
  uninstaller }
procedure RemoveMenu;
var
  Root, I: Integer;
  Ext: String;
begin
  Root := ClassesRoot;
  I := 0;
  Ext := Item(MenuExts, ' ', 0);
  while Ext <> '' do
  begin
    RemoveVerb(Root, 'SystemFileAssociations\' + Ext, True);
    I := I + 1;
    Ext := Item(MenuExts, ' ', I);
  end;
  RemoveVerb(Root, 'Directory', False);
end;

{ ---------- the options page ---------- }

function AddOption(const Caption: String; Checked: Boolean; var Top: Integer; Gap: Integer): TNewCheckBox;
begin
  Result := TNewCheckBox.Create(OptionsPage);
  Result.Parent := OptionsPage.Surface;
  Result.Left := 0;
  Result.Top := Top;
  Result.Width := OptionsPage.SurfaceWidth;
  Result.Height := ScaleY(19);
  Result.Caption := Caption;
  Result.Checked := Checked;
  Top := Top + Result.Height + Gap;
end;

function AddText(const Caption: String; Left, Top, Width: Integer; Muted: Boolean): TNewStaticText;
begin
  Result := TNewStaticText.Create(OptionsPage);
  Result.Parent := OptionsPage.Surface;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.Left := Left;
  Result.Top := Top;
  Result.Width := Width;
  Result.Caption := Caption;
  if Muted then
  begin
    Result.StyleElements := Result.StyleElements - [seFont];
    Result.Font.Color := HintColor;
  end;
  Result.AdjustHeight;
end;

procedure CreateOptionsPage;
var
  Top: Integer;
  HintText: TNewStaticText;
begin
  OptionsPage := CreateCustomPage(wpSelectDir, CustomMessage('OptionsTitle'), CustomMessage('OptionsDesc'));
  Top := ScaleY(4);
  { the desktop shortcut is off by default (on again if it is there from a previous install) }
  DesktopBox := AddOption(CustomMessage('OptDesktop'), WasDesktop, Top, ScaleY(8));

  { the right-click entry: on for a first install, as it was for an upgrade; its hint below it, in the muted colour,
    under the box's text }
  MenuBox := AddOption(CustomMessage('OptMenu'), GetPreviousData('RightClick', '1') = '1', Top, ScaleY(1));
  HintText := AddText(CustomMessage('OptMenuHint'), ScaleX(20), Top, OptionsPage.SurfaceWidth - ScaleX(20), True);
  Top := Top + HintText.Height + ScaleY(10);

  { it opens at the end of a normal (not silent) install }
  RunBox := AddOption(CustomMessage('OptRun'), not WizardSilent, Top, 0);
end;

{ /OPTIONS=desktop,menu,run sets the options from the command line (silent installs) }
procedure ApplyCommandLine;
var
  Opts: String;
begin
  Opts := ExpandConstant('{param:OPTIONS|?}');
  if Opts <> '?' then
  begin
    StringChangeEx(Opts, ' ', '', True);
    Opts := ',' + Lowercase(Opts) + ',';
    DesktopBox.Checked := Pos(',desktop,', Opts) > 0;
    MenuBox.Checked := Pos(',menu,', Opts) > 0;
    RunBox.Checked := Pos(',run,', Opts) > 0;
  end;
  if MenuBox.Checked then
    Log('The right-click entry: on')
  else
    Log('The right-click entry: off');
end;

{ ---------- the welcome page: what gets installed, what it needs, where it lives ---------- }

procedure LinkClick(Sender: TObject; const Link: String; LinkType: TSysLinkType);
var
  Code: Integer;
begin
  ShellExecAsOriginalUser('open', '{#AppUrl}', '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

function AddWelcomeLine(const Text: String; Top: Integer): TNewStaticText;
begin
  Result := TNewStaticText.Create(WizardForm);
  Result.Parent := WizardForm.WelcomePage;
  Result.AutoSize := False;
  Result.WordWrap := True;
  Result.Left := WizardForm.WelcomeLabel2.Left;
  Result.Top := Top;
  Result.Width := WizardForm.WelcomeLabel2.Width;
  Result.Caption := Text;
  Result.StyleElements := Result.StyleElements - [seFont];
  Result.Font.Color := HintColor;
  Result.AdjustHeight;
end;

procedure DecorateWelcomePage;
var
  Top: Integer;
  Link: TNewLinkLabel;
begin
  { ClickNext is blank, so the text ends in empty lines: drop them before measuring }
  WizardForm.WelcomeLabel2.Caption := TrimRight(WizardForm.WelcomeLabel2.Caption);
  WizardForm.WelcomeLabel2.AdjustHeight;
  Top := WizardForm.WelcomeLabel2.Top + WizardForm.WelcomeLabel2.Height + ScaleY(18);
  Top := Top + AddWelcomeLine(CustomMessage('InfoInstalls'), Top).Height + ScaleY(8);
  Top := Top + AddWelcomeLine(CustomMessage('InfoRequires'), Top).Height + ScaleY(8);
  Top := Top + AddWelcomeLine(CustomMessage('InfoFree'), Top).Height + ScaleY(14);
  Link := TNewLinkLabel.Create(WizardForm);
  Link.Parent := WizardForm.WelcomePage;
  Link.AutoSize := False;
  Link.Left := WizardForm.WelcomeLabel2.Left;
  Link.Top := Top;
  Link.Width := WizardForm.WelcomeLabel2.Width;
  Link.Caption := '<a id="github">' + CustomMessage('LinkGitHub') + '</a>';
  Link.UseVisualStyle := HighContrastActive;
  Link.OnLinkClick := @LinkClick;
  Link.AdjustHeight;
end;

{ ---------- wizard events ---------- }

procedure InitializeWizard;
begin
  WasDesktop := FileExists(ExpandConstant('{autodesktop}\{#AppName}.lnk'));
  CreateOptionsPage;
  ApplyCommandLine;
  DecorateWelcomePage;
end;

procedure RegisterPreviousData(PreviousDataKey: Integer);
begin
  if MenuBox.Checked then
    SetPreviousData(PreviousDataKey, 'RightClick', '1')
  else
    SetPreviousData(PreviousDataKey, 'RightClick', '0');
end;

function WantDesktopIcon: Boolean;
begin
  Result := DesktopBox.Checked;
end;

{ the right-click entry is ticked: it is registered }
function WantMenu: Boolean;
begin
  Result := MenuBox.Checked;
end;

{ the ready page is skipped, so the options page is the last step before installing: say so on the button }
procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = OptionsPage.ID then
    WizardForm.NextButton.Caption := SetupMessage(msgButtonInstall);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    { an unticked entry gets nothing: what an earlier install wrote for it goes }
    if not MenuBox.Checked then
      RemoveMenu;
    if WasDesktop and not DesktopBox.Checked then
      DeleteFile(ExpandConstant('{autodesktop}\{#AppName}.lnk'));
  end
  else if CurStep = ssDone then
  begin
    if IsAdminInstallMode then
      DelTree(ExpandConstant('{app}\webview2'), True, True, True);
    { as the user who ran Setup (not elevated), once the wizard has closed }
    if RunBox.Checked then
      ExecAsOriginalUser(ExpandConstant('{app}\{#AppExe}'), '', ExpandConstant('{app}'), SW_SHOWNORMAL, ewNoWait, Code);
  end;
end;

{ ---------- uninstall ---------- }

{ StellarConvert has no "quit" command: each copy running from this folder is asked to close its window (as the close
  button does), and ended if it is still there after 8 seconds, so its program file can be removed }
procedure CloseRunningApp;
var
  Exe: String;
  Code: Integer;
begin
  Exe := ExpandConstant('{app}\{#AppExe}');
  StringChangeEx(Exe, '''', '''''', True);
  Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'),
    '-NoProfile -NonInteractive -Command "$p = @(Get-Process -Name stellarconvert -ErrorAction SilentlyContinue | ' +
    'Where-Object { $_.Path -eq ''' + Exe + ''' }); $p | ForEach-Object { [void]$_.CloseMainWindow() }; ' +
    '$p | ForEach-Object { if (-not $_.WaitForExit(8000)) { $_.Kill() } }"',
    '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Data: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    CloseRunningApp;
    RemoveMenu;
  end
  else if CurUninstallStep = usPostUninstall then
  begin
    { the app's settings live in its WebView2 profile, %LOCALAPPDATA%\<identifier>, with the FFmpeg it downloaded
      (ffmpeg\ffmpeg.exe there, src-tauri/src/ffmpeg.rs) }
    Data := ExpandConstant('{localappdata}\{#AppId}');
    if DirExists(Data) and not UninstallSilent then
      if MsgBox(CustomMessage('UninstRemoveData'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(Data, True, True, True);
        DelTree(ExpandConstant('{userappdata}\{#AppId}'), True, True, True);
      end;
  end;
end;

// /DSavePP=<file> writes the script as the preprocessor expanded it, to check the [Registry] lines it generates
#ifdef SavePP
  #expr SaveToFile(SavePP)
#endif
