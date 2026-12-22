use std::{
    env, fmt, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, PartialEq, Serialize)]
pub enum Locale {
    #[default]
    En,
    Es,
    Pt,
    Fr,
    De,
    Zh,
    Ja,
}

impl Locale {
    pub const ALL: [Self; 7] = [
        Self::En,
        Self::Es,
        Self::Pt,
        Self::Fr,
        Self::De,
        Self::Zh,
        Self::Ja,
    ];

    pub fn code(&self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
            Self::Pt => "pt",
            Self::Fr => "fr",
            Self::De => "de",
            Self::Zh => "zh",
            Self::Ja => "ja",
        }
    }

    pub fn native_name(&self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Es => "Español",
            Self::Pt => "Português",
            Self::Fr => "Français",
            Self::De => "Deutsch",
            Self::Zh => "简体中文",
            Self::Ja => "日本語",
        }
    }
}

macro_rules! catalog {
    ($($key:ident => ($en:literal, $es:literal, $pt:literal, $fr:literal, $de:literal, $zh:literal, $ja:literal $(,)?)),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub enum TextKey {
            $($key),+
        }

        impl TextKey {
            pub const ALL: &'static [Self] = &[$(Self::$key),+];
        }

        pub fn lookup(locale: Locale, key: TextKey) -> Option<&'static str> {
            Some(match key {
                $(TextKey::$key => match locale {
                    Locale::En => $en,
                    Locale::Es => $es,
                    Locale::Pt => $pt,
                    Locale::Fr => $fr,
                    Locale::De => $de,
                    Locale::Zh => $zh,
                    Locale::Ja => $ja,
                }),+
            })
        }
    };
}

pub fn tr(locale: Locale, key: TextKey) -> &'static str {
    lookup(locale, key)
        .or_else(|| lookup(Locale::En, key))
        .expect("English catalog covers all text keys")
}

#[derive(Clone, Debug)]
pub enum UiMessage {
    Raw(String),
    Catalog(TextKey, Vec<Self>),
    Context(TextKey, Box<Self>),
}

impl UiMessage {
    pub fn new(key: TextKey, args: impl Into<Vec<String>>) -> Self {
        Self::Catalog(key, args.into().into_iter().map(Self::Raw).collect())
    }

    pub fn with_messages(key: TextKey, args: impl Into<Vec<Self>>) -> Self {
        Self::Catalog(key, args.into())
    }

    pub fn with_context(self, key: TextKey) -> Self {
        Self::Context(key, Box::new(self))
    }

    pub fn render(&self, locale: Locale) -> String {
        match self {
            Self::Raw(text) => text.clone(),
            Self::Context(key, detail) => {
                format!("{}: {}", tr(locale, *key), detail.render(locale))
            }
            Self::Catalog(key, args) => {
                let template = tr(locale, *key);
                let mut rendered = String::with_capacity(template.len());
                let mut rest = template;
                while let Some((before, placeholder)) = rest.split_once('{') {
                    rendered.push_str(before);
                    let (index, after) = placeholder.split_once('}').expect("closed placeholder");
                    let index: usize = index.parse().expect("numeric placeholder");
                    rendered.push_str(&args[index].render(locale));
                    rest = after;
                }
                rendered.push_str(rest);
                rendered
            }
        }
    }
}

impl From<String> for UiMessage {
    fn from(text: String) -> Self {
        Self::Raw(text)
    }
}

impl fmt::Display for UiMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render(Locale::En))
    }
}

catalog! {
    // English, Spanish, Portuguese, French, German, Simplified Chinese, Japanese.
    MenuFile => ("File", "Archivo", "Arquivo", "Fichier", "Datei", "文件", "ファイル"),
    MenuEdit => ("Edit", "Editar", "Editar", "Édition", "Bearbeiten", "编辑", "編集"),
    MenuView => ("View", "Vista", "Exibir", "Affichage", "Ansicht", "视图", "表示"),
    MenuLanguage => ("Language", "Idioma", "Idioma", "Langue", "Sprache", "语言", "言語"),
    MenuProjectManager => ("Project Manager…", "Gestor de proyectos…", "Gerenciador de projetos…", "Gestionnaire de projets…", "Projektverwaltung…", "项目管理器…", "プロジェクトマネージャー…"),
    MenuNewProject => ("New Project…", "Nuevo proyecto…", "Novo projeto…", "Nouveau projet…", "Neues Projekt…", "新建项目…", "プロジェクトを新規作成…"),
    MenuOpenProject => ("Open Project…", "Abrir proyecto…", "Abrir projeto…", "Ouvrir un projet…", "Projekt öffnen…", "打开项目…", "プロジェクトを開く…"),
    New => ("New", "Nuevo", "Novo", "Nouveau", "Neu", "新建", "新規作成"),
    OpenDialog => ("Open…", "Abrir…", "Abrir…", "Ouvrir…", "Öffnen…", "打开…", "開く…"),
    Open => ("Open", "Abrir", "Abrir", "Ouvrir", "Öffnen", "打开", "開く"),
    Save => ("Save", "Guardar", "Salvar", "Enregistrer", "Speichern", "保存", "保存"),
    SaveAs => ("Save As…", "Guardar como…", "Salvar como…", "Enregistrer sous…", "Speichern unter…", "另存为…", "名前を付けて保存…"),
    Quit => ("Quit", "Salir", "Sair", "Quitter", "Beenden", "退出", "終了"),
    Undo => ("Undo", "Deshacer", "Desfazer", "Annuler", "Rückgängig", "撤销", "元に戻す"),
    Redo => ("Redo", "Rehacer", "Refazer", "Rétablir", "Wiederholen", "重做", "やり直す"),
    ResetLayout => ("Reset Layout", "Restablecer diseño", "Redefinir layout", "Réinitialiser la disposition", "Layout zurücksetzen", "重置布局", "レイアウトをリセット"),
    Hierarchy => ("Hierarchy", "Jerarquía", "Hierarquia", "Hiérarchie", "Hierarchie", "层级", "ヒエラルキー"),
    Inspector => ("Inspector", "Inspector", "Inspetor", "Inspecteur", "Inspektor", "检查器", "インスペクター"),
    Viewport => ("Scene Viewport", "Vista de escena", "Vista da cena", "Vue de la scène", "Szenenansicht", "场景视口", "シーンビュー"),
    DisplayPreview => ("Display Preview", "Visualización", "Prévia de tela", "Aperçu d’écran", "Bildschirmvorschau", "屏幕预览", "画面プレビュー"),
    DisplayDesktop169 => ("Desktop · 16:9", "Computadora · 16:9", "Computador · 16:9", "Ordinateur · 16:9", "Desktop · 16:9", "电脑 · 16:9", "デスクトップ · 16:9"),
    DisplayDesktop1610 => ("Desktop · 16:10", "Computadora · 16:10", "Computador · 16:10", "Ordinateur · 16:10", "Desktop · 16:10", "电脑 · 16:10", "デスクトップ · 16:10"),
    DisplayDesktop43 => ("Desktop · 4:3", "Computadora · 4:3", "Computador · 4:3", "Ordinateur · 4:3", "Desktop · 4:3", "电脑 · 4:3", "デスクトップ · 4:3"),
    DisplayPhone169 => ("Phone · 16:9", "Celular · 16:9", "Celular · 16:9", "Téléphone · 16:9", "Smartphone · 16:9", "手机 · 16:9", "スマートフォン · 16:9"),
    DisplayPhone1959 => ("Phone · 19.5:9", "Celular · 19,5:9", "Celular · 19,5:9", "Téléphone · 19,5:9", "Smartphone · 19,5:9", "手机 · 19.5:9", "スマートフォン · 19.5:9"),
    DisplayTablet => ("Tablet · 4:3", "Tableta · 4:3", "Tablet · 4:3", "Tablette · 4:3", "Tablet · 4:3", "平板电脑 · 4:3", "タブレット · 4:3"),
    DisplayCustom => ("Project resolution", "Resolución del proyecto", "Resolução do projeto", "Résolution du projet", "Projektauflösung", "项目分辨率", "プロジェクトの解像度"),
    DisplayLandscape => ("Landscape", "Horizontal", "Horizontal", "Paysage", "Querformat", "横屏", "横向き"),
    DisplayPortrait => ("Portrait", "Vertical", "Vertical", "Portrait", "Hochformat", "竖屏", "縦向き"),
    DisplaySafeArea => ("Safe area", "Área segura", "Área segura", "Zone sûre", "Sicherer Bereich", "安全区域", "セーフエリア"),
    DisplaySafeAreaHelp => ("Approximate 5% margin on each side, not a device-specific inset.", "Margen aproximado del 5 % en cada lado; no corresponde a un dispositivo concreto.", "Margem aproximada de 5% em cada lado; não representa um dispositivo específico.", "Marge indicative de 5 % de chaque côté, non spécifique à un appareil.", "Ungefähr 5 % Rand auf jeder Seite; nicht gerätespezifisch.", "每边预留约 5% 的边距，不代表特定设备的安全区域。", "各辺に約 5% の余白を表示します。特定の端末のセーフエリアではありません。"),
    DisplayApplyProject => ("Use for project", "Usar en el proyecto", "Usar no projeto", "Appliquer au projet", "Für Projekt übernehmen", "应用到项目", "プロジェクトに適用"),
    DisplayProjectApplied => ("Project display saved", "Pantalla del proyecto guardada", "Tela do projeto salva", "Affichage du projet enregistré", "Projektanzeige gespeichert", "已保存项目的显示设置", "プロジェクトの画面設定を保存しました"),
    DisplayNeedsProject => ("Open a project to save display settings.", "Abre un proyecto para guardar los ajustes de pantalla.", "Abra um projeto para salvar os ajustes de tela.", "Ouvrez un projet pour enregistrer les paramètres d’affichage.", "Öffne ein Projekt, um die Anzeigeeinstellungen zu speichern.", "请打开项目以保存显示设置。", "画面設定を保存するには、プロジェクトを開いてください。"),
    Console => ("Console", "Consola", "Console", "Console", "Konsole", "控制台", "コンソール"),
    AssetBrowser => ("Asset Browser", "Explorador de recursos", "Navegador de recursos", "Explorateur de ressources", "Ressourcenbrowser", "资源浏览器", "アセットブラウザー"),
    VisualScript => ("Visual Script", "Script visual", "Script visual", "Script visuel", "Visuelles Skript", "可视化脚本", "ビジュアルスクリプト"),
    UnsavedScene => ("Unsaved scene", "Escena sin guardar", "Cena não salva", "Scène non enregistrée", "Ungespeicherte Szene", "未保存的场景", "未保存のシーン"),
    Dismiss => ("Dismiss", "Ocultar", "Dispensar", "Masquer", "Ausblenden", "关闭提示", "閉じる"),
    Cancel => ("Cancel", "Cancelar", "Cancelar", "Annuler", "Abbrechen", "取消", "キャンセル"),
    Browse => ("Browse…", "Examinar…", "Procurar…", "Parcourir…", "Durchsuchen…", "浏览…", "参照…"),
    Discard => ("Discard", "Descartar", "Descartar", "Ignorer", "Verwerfen", "放弃", "破棄"),
    Overwrite => ("Overwrite", "Sobrescribir", "Sobrescrever", "Écraser", "Überschreiben", "覆盖", "上書き"),
    DiscardAndOpen => ("Discard and Open", "Descartar y abrir", "Descartar e abrir", "Ignorer et ouvrir", "Verwerfen und öffnen", "放弃并打开", "破棄して開く"),
    DiscardAndCreate => ("Discard and Create", "Descartar y crear", "Descartar e criar", "Ignorer et créer", "Verwerfen und erstellen", "放弃并创建", "破棄して作成"),
    QuitEditor => ("Quit NOVA Editor?", "¿Salir de NOVA Editor?", "Sair do NOVA Editor?", "Quitter NOVA Editor ?", "NOVA Editor beenden?", "退出 NOVA Editor？", "NOVA Editor を終了しますか？"),
    ApplyPanelDraftsBeforeQuit => ("Cancel and apply your Mechanics or 3D Levels drafts before saving and quitting.", "Cancela y aplica los borradores de Mecánicas o Niveles 3D antes de guardar y salir.", "Cancele e aplique os rascunhos de Mecânicas ou Níveis 3D antes de salvar e sair.", "Annulez et appliquez les brouillons des onglets Mécaniques ou Niveaux 3D avant d’enregistrer et de quitter.", "Brich ab und übernimm die Entwürfe in Mechaniken oder 3D-Level, bevor du speicherst und beendest.", "请取消退出，先应用玩法机制或 3D 关卡中的修改，再保存并退出。", "終了をキャンセルし、メカニクスまたは 3D レベルの編集中の変更を適用してから保存し、終了してください。"),
    SaveBeforeQuit => (
        "Save changes to the current scene before quitting?",
        "¿Guardar los cambios de la escena actual antes de salir?",
        "Salvar as alterações na cena atual antes de sair?",
        "Enregistrer les modifications de la scène actuelle avant de quitter ?",
        "Änderungen an der aktuellen Szene vor dem Beenden speichern?",
        "退出前保存当前场景的更改吗？",
        "終了する前に現在のシーンの変更を保存しますか？",
    ),
    NewScene => ("New Scene", "Nueva escena", "Nova cena", "Nouvelle scène", "Neue Szene", "新建场景", "シーンを新規作成"),
    OpenScene => ("Open Scene", "Abrir escena", "Abrir cena", "Ouvrir une scène", "Szene öffnen", "打开场景", "シーンを開く"),
    SaveScene => ("Save Scene", "Guardar escena", "Salvar cena", "Enregistrer la scène", "Szene speichern", "保存场景", "シーンを保存"),
    ScenePath => (
        "Path to a .ron scene (absolute or relative to the working directory)",
        "Ruta de la escena .ron (absoluta o relativa al directorio de trabajo)",
        "Caminho da cena .ron (absoluto ou relativo ao diretório de trabalho)",
        "Chemin d’une scène .ron (absolu ou relatif au répertoire de travail)",
        "Pfad zu einer .ron-Szene (absolut oder relativ zum Arbeitsverzeichnis)",
        ".ron 场景路径 (绝对路径或相对于工作目录的路径)",
        ".ron シーンのパス (絶対パスまたは作業ディレクトリからの相対パス)",
    ),
    DiscardSceneWarning => (
        "Unsaved scene changes will be discarded.",
        "Se descartarán los cambios no guardados de la escena.",
        "As alterações não salvas da cena serão descartadas.",
        "Les modifications non enregistrées de la scène seront perdues.",
        "Ungespeicherte Änderungen an der Szene gehen verloren.",
        "未保存的场景更改将被放弃。",
        "シーンの未保存の変更は破棄されます。",
    ),
    ExportDesktop => ("Export Desktop Bundle", "Exportar paquete de escritorio", "Exportar pacote para desktop", "Exporter le paquet bureau", "Desktop-Paket exportieren", "导出桌面应用包", "デスクトップ用パッケージをエクスポート"),
    ExportAndroid => ("Export Android Project", "Exportar proyecto de Android", "Exportar projeto Android", "Exporter le projet Android", "Android-Projekt exportieren", "导出 Android 项目", "Android プロジェクトをエクスポート"),
    ExportWasm => ("Export WebAssembly Bundle", "Exportar paquete WebAssembly", "Exportar pacote WebAssembly", "Exporter le paquet WebAssembly", "WebAssembly-Paket exportieren", "导出 WebAssembly 包", "WebAssembly パッケージをエクスポート"),
    ExportBusy => (
        "Another export is running.",
        "Hay otra exportación en curso.",
        "Há outra exportação em andamento.",
        "Une autre exportation est en cours.",
        "Ein anderer Export läuft bereits.",
        "另一个导出任务正在运行。",
        "別のエクスポートが進行中です。",
    ),
    AndroidConfig => ("Android config (.ron)", "Configuración de Android (.ron)", "Configuração do Android (.ron)", "Configuration Android (.ron)", "Android-Konfiguration (.ron)", "Android 配置 (.ron)", "Android 設定 (.ron)"),
    OutputDirectory => ("New output directory", "Nuevo directorio de salida", "Novo diretório de saída", "Nouveau répertoire de sortie", "Neues Ausgabeverzeichnis", "新建输出目录", "新しい出力フォルダー"),
    BrowseExportParent => ("Choose parent folder…", "Elegir carpeta contenedora…", "Escolher pasta pai…", "Choisir le dossier parent…", "Übergeordneten Ordner wählen…", "选择上级文件夹…", "親フォルダーを選択…"),
    Export => ("Export", "Exportar", "Exportar", "Exporter", "Exportieren", "导出", "エクスポート"),
    ExportWorkerEnded => (
        "worker ended unexpectedly.",
        "el proceso de exportación terminó de forma inesperada.",
        "o processo de exportação foi encerrado inesperadamente.",
        "le processus d’exportation s’est terminé de manière inattendue.",
        "Der Exportprozess wurde unerwartet beendet.",
        "导出任务意外结束。",
        "エクスポート処理が予期せず終了しました。",
    ),
    Stop => ("Stop", "Detener", "Parar", "Arrêter", "Stopp", "停止", "停止"),
    Play => ("▶ Play", "▶ Reproducir", "▶ Executar", "▶ Lancer", "▶ Starten", "▶ 运行", "▶ 再生"),
    WaitForExport => (
        "Wait for the export to finish.",
        "Espera a que termine la exportación.",
        "Aguarde o término da exportação.",
        "Attendez la fin de l’exportation.",
        "Warten Sie, bis der Export abgeschlossen ist.",
        "请等待导出完成。",
        "エクスポートが完了するまでお待ちください。",
    ),
    ResetView => ("Reset View", "Restablecer vista", "Redefinir vista", "Réinitialiser la vue", "Ansicht zurücksetzen", "重置视图", "ビューをリセット"),
    SnapToGrid => ("Snap to grid", "Ajustar a la cuadrícula", "Ajustar à grade", "Aligner sur la grille", "Am Raster ausrichten", "吸附到网格", "グリッドにスナップ"),
    ViewportHelp => (
        "Click to select · Drag selection to move · Middle/right drag or Space + drag to pan · Scroll to zoom",
        "Clic para seleccionar · Arrastra la selección para moverla · Arrastra con el botón central, derecho o con Espacio para desplazar la vista · Rueda para ajustar el zoom",
        "Clique para selecionar · Arraste a seleção para mover · Arraste com o botão do meio, direito ou com Espaço para deslocar a vista · Role para ajustar o zoom",
        "Cliquez pour sélectionner · Faites glisser la sélection pour la déplacer · Faites glisser avec le bouton central, droit ou avec Espace pour déplacer la vue · Molette pour zoomer",
        "Klicken zum Auswählen · Auswahl ziehen zum Verschieben · Mit mittlerer, rechter Maustaste oder Leertaste die Ansicht ziehen · Mausrad zum Zoomen",
        "单击选择 · 拖动选中项以移动 · 中键/右键拖动或空格 + 拖动以平移 · 滚动滚轮以缩放",
        "クリックで選択 · 選択項目をドラッグして移動 · 中／右ボタンまたは Space + ドラッグでパン · スクロールでズーム",
    ),
    AddRoot => ("+ Root", "+ Raíz", "+ Raiz", "+ Racine", "+ Wurzel", "+ 根实体", "+ ルート"),
    AddChild => ("+ Child", "+ Hijo", "+ Filho", "+ Enfant", "+ Kind", "+ 子实体", "+ 子エンティティ"),
    NoEntities => (
        "This scene has no entities.",
        "Esta escena no tiene entidades.",
        "Esta cena não tem entidades.",
        "Cette scène ne contient aucune entité.",
        "Diese Szene enthält keine Entitäten.",
        "此场景没有实体。",
        "このシーンにはエンティティがありません。",
    ),
    Root => ("Root", "Raíz", "Raiz", "Racine", "Wurzel", "根目录", "ルート"),
    Rename => ("Rename", "Renombrar", "Renomear", "Renommer", "Umbenennen", "重命名", "名前を変更"),
    Delete => ("Delete", "Eliminar", "Excluir", "Supprimer", "Löschen", "删除", "削除"),
    DeleteEntityHelp => (
        "Delete this entity and its descendants",
        "Eliminar esta entidad y sus descendientes",
        "Excluir esta entidade e seus descendentes",
        "Supprimer cette entité et ses descendants",
        "Diese Entität und ihre Nachkommen löschen",
        "删除此实体及其所有后代",
        "このエンティティとその子孫を削除",
    ),
    Apply => ("Apply", "Aplicar", "Aplicar", "Appliquer", "Anwenden", "应用", "適用"),
    Revert => ("Revert", "Revertir", "Reverter", "Rétablir", "Zurücksetzen", "还原", "元に戻す"),
    InspectEmpty => (
        "Select an entity to inspect it.",
        "Selecciona una entidad para inspeccionarla.",
        "Selecione uma entidade para inspecioná-la.",
        "Sélectionnez une entité pour l’inspecter.",
        "Wählen Sie eine Entität aus, um sie zu inspizieren.",
        "选择要检查的实体。",
        "確認するエンティティを選択してください。",
    ),
    Entity => ("Entity", "Entidad", "Entidade", "Entité", "Entität", "实体", "エンティティ"),
    Name => ("Name", "Nombre", "Nome", "Nom", "Name", "名称", "名前"),
    Script => ("Script", "Script", "Script", "Script", "Skript", "脚本", "スクリプト"),
    ScriptPath => ("Script path", "Ruta del script", "Caminho do script", "Chemin du script", "Skriptpfad", "脚本路径", "スクリプトのパス"),
    SpriteAnimation => ("SpriteAnimation", "Animación de sprite", "Animação de sprite", "Animation de sprite", "Sprite-Animation", "精灵动画", "スプライトアニメーション"),
    Transform2d => ("Transform 2D", "Transformación 2D", "Transformação 2D", "Transformation 2D", "2D-Transformation", "2D 变换", "2D トランスフォーム"),
    Position => ("Position", "Posición", "Posição", "Position", "Position", "位置", "位置"),
    Rotation => ("Rotation", "Rotación", "Rotação", "Rotation", "Drehung", "旋转", "回転"),
    Scale => ("Scale", "Escala", "Escala", "Échelle", "Skalierung", "缩放", "スケール"),
    Sprite => ("Sprite", "Sprite", "Sprite", "Sprite", "Sprite", "精灵", "スプライト"),
    Size => ("Size", "Tamaño", "Tamanho", "Taille", "Größe", "尺寸", "サイズ"),
    Tint => ("Tint", "Tinte", "Tonalidade", "Teinte", "Farbton", "着色", "色合い"),
    Opacity => ("Opacity", "Opacidad", "Opacidade", "Opacité", "Deckkraft", "不透明度", "不透明度"),
    AssetId => ("Asset ID", "ID del recurso", "ID do recurso", "ID de ressource", "Ressourcen-ID", "资源 ID", "アセット ID"),
    LegacyPath => ("Legacy path", "Ruta antigua", "Caminho antigo", "Ancien chemin", "Alter Pfad", "旧版路径", "旧形式のパス"),
    Camera2d => ("Camera2D", "Cámara 2D", "Câmera 2D", "Caméra 2D", "2D-Kamera", "2D 相机", "2D カメラ"),
    Zoom => ("Zoom", "Zoom", "Zoom", "Zoom", "Zoom", "缩放", "ズーム"),
    RigidBody => ("RigidBody", "Cuerpo rígido", "Corpo rígido", "Corps rigide", "Starrkörper", "刚体", "剛体"),
    Dynamic => ("Dynamic", "Dinámico", "Dinâmico", "Dynamique", "Dynamisch", "动态", "動的"),
    Velocity => ("Velocity", "Velocidad", "Velocidade", "Vitesse", "Geschwindigkeit", "速度", "速度"),
    Collider => ("Collider", "Colisionador", "Colisor", "Collisionneur", "Kollisionskörper", "碰撞体", "コライダー"),
    Circle => ("Circle", "Círculo", "Círculo", "Cercle", "Kreis", "圆形", "円"),
    Box => ("Box", "Caja", "Caixa", "Boîte", "Rechteck", "矩形", "矩形"),
    Width => ("Width", "Anchura", "Largura", "Largeur", "Breite", "宽度", "幅"),
    Height => ("Height", "Altura", "Altura", "Hauteur", "Höhe", "高度", "高さ"),
    Radius => ("Radius", "Radio", "Raio", "Rayon", "Radius", "半径", "半径"),
    IsTrigger => ("Is Trigger", "Es un activador", "É um gatilho", "Est un déclencheur", "Ist ein Auslöser", "用作触发器", "トリガーにする"),
    Health => ("Health", "Salud", "Saúde", "Santé", "Gesundheit", "生命值", "体力"),
    Max => ("Max", "Máx.", "Máx.", "Max.", "Max.", "最大值", "最大値"),
    Current => ("Current", "Actual", "Atual", "Actuel", "Aktuell", "当前值", "現在値"),
    Invulnerability => ("Invulnerability (s)", "Invulnerabilidad (s)", "Invulnerabilidade (s)", "Invulnérabilité (s)", "Unverwundbarkeit (s)", "无敌时间 (秒)", "無敵時間 (秒)"),
    Damage => ("Damage", "Daño", "Dano", "Dégâts", "Schaden", "伤害", "ダメージ"),
    Amount => ("Amount", "Cantidad", "Quantidade", "Quantité", "Menge", "数值", "量"),
    Knockback => ("Knockback", "Rechazo", "Recuo", "Repoussement", "Rückstoß", "击退", "ノックバック"),
    AudioSource => ("AudioSource", "Fuente de audio", "Fonte de áudio", "Source audio", "Audioquelle", "音源", "音源"),
    ClipAssetId => ("Clip Asset ID", "ID del recurso de audio", "ID do recurso de áudio", "ID de ressource audio", "Audioclip-Ressourcen-ID", "音频片段资源 ID", "オーディオクリップのアセット ID"),
    Volume => ("Volume", "Volumen", "Volume", "Volume", "Lautstärke", "音量", "音量"),
    Looping => ("Looping", "En bucle", "Em loop", "En boucle", "Wiederholen", "循环", "ループ"),
    Autoplay => ("Autoplay", "Reproducción automática", "Reprodução automática", "Lecture automatique", "Automatische Wiedergabe", "自动播放", "自動再生"),
    FrameLayout => ("Frame layout", "Distribución de fotogramas", "Disposição dos quadros", "Disposition des images", "Anordnung der Einzelbilder", "帧布局", "フレームのレイアウト"),
    GridFrame => ("Grid frame (px)", "Fotograma de cuadrícula (px)", "Quadro da grade (px)", "Image de grille (px)", "Rasterbild (px)", "网格帧 (px)", "グリッド上のフレーム (px)"),
    Columns => ("Columns", "Columnas", "Colunas", "Colonnes", "Spalten", "列数", "列数"),
    Rows => ("Rows", "Filas", "Linhas", "Lignes", "Zeilen", "行数", "行数"),
    ExplicitFrameRectangles => (
        "Explicit frame rectangles",
        "Rectángulos de fotograma explícitos",
        "Retângulos de quadro explícitos",
        "Rectangles d’image explicites",
        "Explizite Bildrechtecke",
        "手动指定帧矩形",
        "フレームの矩形を個別に指定",
    ),
    InitialClip => ("Initial clip", "Clip inicial", "Clipe inicial", "Clip initial", "Startclip", "起始片段", "初期クリップ"),
    Clip => ("Clip", "Clip", "Clipe", "Clip", "Clip", "片段", "クリップ"),
    FrameIndices => (
        "Frame indices (0-based)",
        "Índices de fotograma (desde 0)",
        "Índices dos quadros (a partir de 0)",
        "Indices des images (à partir de 0)",
        "Bildindizes (ab 0)",
        "帧索引 (从 0 开始)",
        "フレームのインデックス (0 始まり)",
    ),
    RemoveFrame => ("Remove frame", "Quitar fotograma", "Remover quadro", "Retirer l’image", "Einzelbild entfernen", "移除帧", "フレームを削除"),
    AddFrame => ("Add frame", "Añadir fotograma", "Adicionar quadro", "Ajouter une image", "Einzelbild hinzufügen", "添加帧", "フレームを追加"),
    RemoveClip => ("Remove clip", "Quitar clip", "Remover clipe", "Retirer le clip", "Clip entfernen", "移除片段", "クリップを削除"),
    AddClip => ("Add clip", "Añadir clip", "Adicionar clipe", "Ajouter un clip", "Clip hinzufügen", "添加片段", "クリップを追加"),
    NewClipName => ("New clip name", "Nombre del nuevo clip", "Nome do novo clipe", "Nom du nouveau clip", "Name des neuen Clips", "新片段名称", "新しいクリップの名前"),
    AllLevels => ("All levels", "Todos los niveles", "Todos os níveis", "Tous les niveaux", "Alle Stufen", "所有级别", "すべてのレベル"),
    DebugAndAbove => ("Debug and above", "Depuración y superiores", "Depuração e superiores", "Débogage et niveaux supérieurs", "Debug und höher", "调试及以上", "デバッグ以上"),
    InfoAndAbove => ("Info and above", "Información y superiores", "Informações e superiores", "Infos et niveaux supérieurs", "Info und höher", "信息及以上", "情報以上"),
    WarningsAndErrors => ("Warnings and errors", "Advertencias y errores", "Avisos e erros", "Avertissements et erreurs", "Warnungen und Fehler", "警告和错误", "警告とエラー"),
    ErrorsOnly => ("Errors only", "Solo errores", "Somente erros", "Erreurs uniquement", "Nur Fehler", "仅错误", "エラーのみ"),
    Clear => ("Clear", "Limpiar", "Limpar", "Effacer", "Leeren", "清空", "クリア"),
    NoLogs => (
        "No log entries match the current filter.",
        "Ninguna entrada del registro coincide con el filtro actual.",
        "Nenhuma entrada de log corresponde ao filtro atual.",
        "Aucune entrée du journal ne correspond au filtre actuel.",
        "Keine Protokolleinträge entsprechen dem aktuellen Filter.",
        "没有符合当前筛选条件的日志。",
        "現在のフィルターに一致するログはありません。",
    ),
    ImportAssets => ("Import Assets", "Importar recursos", "Importar recursos", "Importer des ressources", "Ressourcen importieren", "导入资源", "アセットをインポート"),
    ImportAssetFile => ("Import Asset File…", "Importar archivo de recurso…", "Importar arquivo de recurso…", "Importer un fichier de ressource…", "Ressourcendatei importieren…", "导入资源文件…", "アセットファイルをインポート…"),
    Refresh => ("Refresh", "Actualizar", "Atualizar", "Actualiser", "Aktualisieren", "刷新", "更新"),
    NoAssets => (
        "No imported PNG or audio assets.",
        "No hay recursos PNG ni de audio importados.",
        "Nenhum recurso PNG ou de áudio importado.",
        "Aucune ressource PNG ou audio importée.",
        "Keine importierten PNG- oder Audioressourcen.",
        "没有已导入的 PNG 或音频资源。",
        "インポートされた PNG またはオーディオアセットはありません。",
    ),
    AssignSprite => ("Assign to Sprite", "Asignar al sprite", "Atribuir ao sprite", "Affecter au sprite", "Sprite zuweisen", "分配给精灵", "スプライトに割り当て"),
    SelectSprite => (
        "Select an entity with a Sprite.",
        "Selecciona una entidad con un sprite.",
        "Selecione uma entidade com um sprite.",
        "Sélectionnez une entité avec un sprite.",
        "Wählen Sie eine Entität mit einem Sprite aus.",
        "请选择带有精灵组件的实体。",
        "スプライトを持つエンティティを選択してください。",
    ),
    AssignAudio => ("Assign to AudioSource", "Asignar a la fuente de audio", "Atribuir à fonte de áudio", "Affecter à la source audio", "Audioquelle zuweisen", "分配给音源", "音源に割り当て"),
    SelectAudio => (
        "Select an entity with an AudioSource.",
        "Selecciona una entidad con una fuente de audio.",
        "Selecione uma entidade com uma fonte de áudio.",
        "Sélectionnez une entité avec une source audio.",
        "Wählen Sie eine Entität mit einer Audioquelle aus.",
        "请选择带有音源组件的实体。",
        "音源を持つエンティティを選択してください。",
    ),
    FinishInspectorEdits => (
        "Apply or revert the Inspector edits first.",
        "Aplica o revierte primero los cambios del Inspector.",
        "Aplique ou reverta primeiro as alterações do Inspetor.",
        "Appliquez ou annulez d’abord les modifications dans l’inspecteur.",
        "Änderungen im Inspektor zuerst anwenden oder zurücksetzen.",
        "请先应用或撤销检查器中的更改。",
        "先にインスペクターの変更を適用するか、元に戻してください。",
    ),
    Project => ("Project", "Proyecto", "Projeto", "Projet", "Projekt", "项目", "プロジェクト"),
    NoProjectStatus => ("Project: None", "Proyecto: ninguno", "Projeto: nenhum", "Projet : aucun", "Projekt: keines", "项目：无", "プロジェクト：なし"),
    ProjectManager => ("Project Manager", "Gestor de proyectos", "Gerenciador de projetos", "Gestionnaire de projets", "Projektverwaltung", "项目管理器", "プロジェクトマネージャー"),
    DiscardToSwitchProject => (
        "Discard unsaved scene changes before switching projects?",
        "¿Descartar los cambios no guardados de la escena antes de cambiar de proyecto?",
        "Descartar as alterações não salvas da cena antes de trocar de projeto?",
        "Ignorer les modifications non enregistrées avant de changer de projet ?",
        "Ungespeicherte Szenenänderungen vor dem Projektwechsel verwerfen?",
        "切换项目之前放弃未保存的场景更改吗？",
        "プロジェクトを切り替える前に、シーンの未保存の変更を破棄しますか？",
    ),
    DiscardChanges => ("Discard Changes", "Descartar cambios", "Descartar alterações", "Ignorer les modifications", "Änderungen verwerfen", "放弃更改", "変更を破棄"),
    EntryScene => ("Entry scene", "Escena inicial", "Cena inicial", "Scène de démarrage", "Startszene", "入口场景", "開始シーン"),
    ActiveProject => ("Active Project", "Proyecto activo", "Projeto ativo", "Projet actif", "Aktives Projekt", "当前项目", "現在のプロジェクト"),
    NoActiveProject => ("No active project", "No hay un proyecto activo", "Nenhum projeto ativo", "Aucun projet actif", "Kein aktives Projekt", "没有打开的项目", "プロジェクトが開かれていません"),
    NewProject => ("New Project", "Nuevo proyecto", "Novo projeto", "Nouveau projet", "Neues Projekt", "新建项目", "プロジェクトを新規作成"),
    ProjectName => ("Project Name", "Nombre del proyecto", "Nome do projeto", "Nom du projet", "Projektname", "项目名称", "プロジェクト名"),
    Directory => ("Directory", "Directorio", "Diretório", "Répertoire", "Verzeichnis", "目录", "フォルダー"),
    CreateProject => ("Create Project", "Crear proyecto", "Criar projeto", "Créer un projet", "Projekt erstellen", "创建项目", "プロジェクトを作成"),
    OpenProject => ("Open Project", "Abrir proyecto", "Abrir projeto", "Ouvrir un projet", "Projekt öffnen", "打开项目", "プロジェクトを開く"),
    ProjectPath => (
        "Project directory or project.ron",
        "Directorio del proyecto o project.ron",
        "Diretório do projeto ou project.ron",
        "Répertoire du projet ou project.ron",
        "Projektverzeichnis oder project.ron",
        "项目目录或 project.ron",
        "プロジェクトフォルダーまたは project.ron",
    ),
    RecentProjects => ("Recent Projects", "Proyectos recientes", "Projetos recentes", "Projets récents", "Zuletzt geöffnete Projekte", "最近的项目", "最近のプロジェクト"),
    NoRecentProjects => ("No recent projects", "No hay proyectos recientes", "Nenhum projeto recente", "Aucun projet récent", "Keine zuletzt geöffneten Projekte", "没有最近打开的项目", "最近開いたプロジェクトはありません"),
    Remove => ("Remove", "Quitar", "Remover", "Retirer", "Entfernen", "移除", "削除"),
    Missing => ("(missing)", "(no encontrado)", "(ausente)", "(introuvable)", "(fehlt)", "(缺失)", "(見つかりません)"),
    Close => ("Close", "Cerrar", "Fechar", "Fermer", "Schließen", "关闭", "閉じる"),
    AddNode => ("Add Node", "Añadir nodo", "Adicionar nó", "Ajouter un nœud", "Knoten hinzufügen", "添加节点", "ノードを追加"),
    RemoveNode => ("Remove Node", "Quitar nodo", "Remover nó", "Retirer le nœud", "Knoten entfernen", "移除节点", "ノードを削除"),
    UntitledGraph => ("Untitled graph", "Grafo sin título", "Grafo sem título", "Graphe sans titre", "Unbenannter Graph", "未命名的节点图", "無題のグラフ"),
    ConnectInputHelp => (
        "Select an input of the same type · Esc cancels",
        "Selecciona una entrada del mismo tipo · Esc para cancelar",
        "Selecione uma entrada do mesmo tipo · Esc cancela",
        "Sélectionnez une entrée du même type · Échap pour annuler",
        "Eingang desselben Typs wählen · Esc zum Abbrechen",
        "选择同类型的输入端口 · 按 Esc 取消",
        "同じ型の入力ポートを選択 · Esc でキャンセル",
    ),
    GraphControls => (
        "Click output, then input · Right-click wire to disconnect · Middle-drag to pan",
        "Haz clic en la salida y luego en la entrada · Clic derecho en el enlace para desconectar · Arrastra con el botón central para desplazar la vista",
        "Clique na saída e depois na entrada · Clique com o botão direito na conexão para desconectar · Arraste com o botão do meio para deslocar a vista",
        "Cliquez sur la sortie puis sur l’entrée · Clic droit sur le lien pour le déconnecter · Faites glisser avec le bouton central pour déplacer la vue",
        "Ausgang, dann Eingang anklicken · Verbindung per Rechtsklick trennen · Mit mittlerer Maustaste die Ansicht ziehen",
        "先单击输出端口，再单击输入端口 · 右键单击连线以断开 · 按住中键拖动以平移",
        "出力ポート、入力ポートの順にクリック · 接続線を右クリックして切断 · 中ボタンでドラッグしてパン",
    ),
    SelectNode => (
        "Select a node to edit its parameters",
        "Selecciona un nodo para editar sus parámetros",
        "Selecione um nó para editar seus parâmetros",
        "Sélectionnez un nœud pour modifier ses paramètres",
        "Knoten auswählen, um seine Parameter zu bearbeiten",
        "选择节点以编辑其参数",
        "ノードを選択してパラメーターを編集",
    ),
    Value => ("Value", "Valor", "Valor", "Valeur", "Wert", "值", "値"),
    Negative => ("Negative", "Negativo", "Negativo", "Négatif", "Negativ", "负向", "負方向"),
    Positive => ("Positive", "Positivo", "Positivo", "Positif", "Positiv", "正向", "正方向"),
    Action => ("Action", "Acción", "Ação", "Action", "Aktion", "动作", "アクション"),
    Message => ("Message", "Mensaje", "Mensagem", "Message", "Nachricht", "消息", "メッセージ"),
    RhaiPreview => ("Rhai Preview", "Vista previa de Rhai", "Prévia do Rhai", "Aperçu Rhai", "Rhai-Vorschau", "Rhai 预览", "Rhai プレビュー"),
    Validation => ("Validation", "Validación", "Validação", "Validation", "Validierung", "验证", "検証"),
    Compilation => ("Compilation", "Compilación", "Compilação", "Compilation", "Kompilierung", "编译", "コンパイル"),
    ExportRhai => ("Export Compiled .rhai", "Exportar .rhai compilado", "Exportar .rhai compilado", "Exporter le .rhai compilé", "Kompiliertes .rhai exportieren", "导出编译后的 .rhai", "コンパイル済みの .rhai をエクスポート"),
    GraphEmpty => (
        "Add a node to start your graph",
        "Añade un nodo para comenzar el grafo",
        "Adicione um nó para iniciar o grafo",
        "Ajoutez un nœud pour commencer le graphe",
        "Knoten hinzufügen, um den Graphen zu beginnen",
        "添加节点以开始构建节点图",
        "ノードを追加してグラフの作成を開始",
    ),
    PortOutput => ("output", "salida", "saída", "sortie", "Ausgang", "输出", "出力"),
    PortInput => ("input", "entrada", "entrada", "entrée", "Eingang", "输入", "入力"),
    DisconnectPort => (
        "right-click to disconnect this port",
        "clic derecho para desconectar este puerto",
        "clique com o botão direito para desconectar esta porta",
        "clic droit pour déconnecter ce port",
        "Rechtsklick zum Trennen dieses Anschlusses",
        "右键单击以断开此端口的连接",
        "右クリックでこのポートの接続を解除",
    ),
    NewVisualScript => ("New Visual Script", "Nuevo script visual", "Novo script visual", "Nouveau script visuel", "Neues visuelles Skript", "新建可视化脚本", "ビジュアルスクリプトを新規作成"),
    OpenVisualScript => ("Open Visual Script", "Abrir script visual", "Abrir script visual", "Ouvrir un script visuel", "Visuelles Skript öffnen", "打开可视化脚本", "ビジュアルスクリプトを開く"),
    SaveVisualScript => ("Save Visual Script", "Guardar script visual", "Salvar script visual", "Enregistrer le script visuel", "Visuelles Skript speichern", "保存可视化脚本", "ビジュアルスクリプトを保存"),
    DiscardGraphAndQuit => ("Discard Graph and Quit", "Descartar grafo y salir", "Descartar grafo e sair", "Ignorer le graphe et quitter", "Graph verwerfen und beenden", "放弃节点图并退出", "グラフを破棄して終了"),
    FilePath => (
        "File path (absolute or relative to the working directory)",
        "Ruta del archivo (absoluta o relativa al directorio de trabajo)",
        "Caminho do arquivo (absoluto ou relativo ao diretório de trabalho)",
        "Chemin du fichier (absolu ou relatif au répertoire de travail)",
        "Dateipfad (absolut oder relativ zum Arbeitsverzeichnis)",
        "文件路径 (绝对路径或相对于工作目录的路径)",
        "ファイルのパス (絶対パスまたは作業ディレクトリからの相対パス)",
    ),
    DiscardGraphWarning => (
        "Unsaved graph changes will be discarded.",
        "Se descartarán los cambios no guardados del grafo.",
        "As alterações não salvas do grafo serão descartadas.",
        "Les modifications non enregistrées du graphe seront perdues.",
        "Ungespeicherte Änderungen am Graphen gehen verloren.",
        "未保存的节点图更改将被放弃。",
        "グラフの未保存の変更は破棄されます。",
    ),
    CancelToSaveGraph => (
        "Cancel to return to the Visual Script tab and save.",
        "Cancela para volver a la pestaña Script visual y guardar.",
        "Cancele para voltar à aba Script visual e salvar.",
        "Annulez pour revenir à l’onglet Script visuel et enregistrer.",
        "Brechen Sie ab, um zum Tab „Visuelles Skript“ zurückzukehren und zu speichern.",
        "取消可返回可视化脚本标签页并保存。",
        "保存するにはキャンセルしてビジュアルスクリプトタブに戻ってください。",
    ),
    NodeOnStart => ("OnStart", "Al iniciar", "Ao iniciar", "Au démarrage", "Beim Start", "开始时", "開始時"),
    NodeOnUpdate => ("OnUpdate", "Al actualizar", "Ao atualizar", "À la mise à jour", "Beim Aktualisieren", "更新时", "更新時"),
    NodeNumber => ("Number", "Número", "Número", "Nombre", "Zahl", "数字", "数値"),
    NodeGetAxis => ("GetAxis", "Obtener eje", "Obter eixo", "Lire l’axe", "Achse lesen", "获取轴值", "軸の値を取得"),
    NodeIsActionPressed => ("IsActionPressed", "Acción pulsada", "Ação pressionada", "Action maintenue", "Aktion gedrückt", "输入动作是否按下", "アクションが押されている"),
    NodeIsActionJustPressed => ("IsActionJustPressed", "Acción recién pulsada", "Ação recém-pressionada", "Action tout juste pressée", "Aktion neu gedrückt", "输入动作是否刚按下", "アクションが押された瞬間"),
    NodeAdd => ("Add", "Sumar", "Somar", "Additionner", "Addieren", "加法", "加算"),
    NodeMul => ("Mul", "Multiplicar", "Multiplicar", "Multiplier", "Multiplizieren", "乘法", "乗算"),
    NodeCompare => ("Compare", "Comparar", "Comparar", "Comparer", "Vergleichen", "比较", "比較"),
    NodeBranch => ("Branch", "Bifurcar", "Ramificar", "Brancher", "Verzweigen", "分支", "分岐"),
    NodeTranslate => ("Translate", "Desplazar", "Deslocar", "Déplacer", "Verschieben", "平移", "移動"),
    NodeRotate => ("Rotate", "Rotar", "Girar", "Pivoter", "Drehen", "旋转", "回転"),
    NodeSetPosition => ("SetPosition", "Fijar posición", "Definir posição", "Définir la position", "Position setzen", "设置位置", "位置を設定"),
    NodeLog => ("Log", "Registrar", "Registrar", "Journaliser", "Protokollieren", "记录日志", "ログ出力"),
    NodePlayAnimation => ("PlayAnimation", "Reproducir animación", "Reproduzir animação", "Lancer l’animation", "Animation abspielen", "播放动画", "アニメーションを再生"),
    NodeStopAnimation => ("StopAnimation", "Detener animación", "Parar animação", "Arrêter l’animation", "Animation stoppen", "停止动画", "アニメーションを停止"),
    NodeTriggerAnimationEvent => ("TriggerAnimationEvent", "Activar evento de animación", "Disparar evento de animação", "Déclencher un événement d’animation", "Animationsereignis auslösen", "触发动画事件", "アニメーションイベントを発火"),
    AnimationStudio => ("Animation Studio", "Estudio de animación", "Estúdio de animação", "Studio d’animation", "Animationsstudio", "动画工作室", "アニメーションスタジオ"),
    Mechanics => ("Mechanics", "Mecánicas", "Mecânicas", "Mécaniques", "Mechaniken", "玩法机制", "メカニクス"),
    MechanicsHelp => ("Create reusable mechanics, then attach them below or in the Inspector.", "Crea mecánicas reutilizables y asígnalas aquí o en el Inspector.", "Crie mecânicas reutilizáveis e atribua-as aqui ou no Inspetor.", "Créez des mécaniques réutilisables, puis attachez-les ici ou dans l’inspecteur.", "Erstelle wiederverwendbare Mechaniken und weise sie hier oder im Inspektor zu.", "创建可复用的玩法机制，然后在下方或检查器中绑定。", "再利用可能なメカニクスを作成し、下の欄またはインスペクターから割り当てます。"),
    MechanicStorage => ("Store in", "Guardar en", "Guardar em", "Stocker dans", "Speichern in", "保存位置", "保存先"),
    MechanicApplyBeforeSwitch => ("Apply or cancel changes before switching storage.", "Aplica o cancela los cambios antes de cambiar dónde se guardan.", "Aplique ou cancele as alterações antes de mudar o local de armazenamento.", "Appliquez ou annulez les modifications avant de changer d’emplacement.", "Übernimm oder verwirf die Änderungen, bevor du den Speicherort wechselst.", "切换保存位置前，请先应用或取消更改。", "保存先を切り替える前に、変更を適用するかキャンセルしてください。"),
    MechanicScene => ("Scene", "Escena", "Cena", "Scène", "Szene", "场景", "シーン"),
    MechanicProjectUnavailable => ("Open a NOVA editor project to edit shared mechanics.", "Abre un proyecto del editor NOVA para editar mecánicas compartidas.", "Abra um projeto do editor NOVA para editar mecânicas compartilhadas.", "Ouvrez un projet de l’éditeur NOVA pour modifier les mécaniques partagées.", "Öffne ein NOVA-Editorprojekt, um gemeinsame Mechaniken zu bearbeiten.", "打开 NOVA Editor 项目以编辑共享玩法机制。", "共有メカニクスを編集するには NOVA Editor のプロジェクトを開いてください。"),
    MechanicProjectHelp => ("Shared by all scenes. Save to update project.ron. Changes may affect assignments in other scenes.", "Compartidas entre escenas. Guarda para actualizar project.ron. Los cambios pueden afectar a las asignaciones de otras escenas.", "Compartilhadas entre cenas. Salve para atualizar project.ron. As alterações podem afetar atribuições em outras cenas.", "Partagées entre les scènes. Enregistrez pour mettre à jour project.ron. Les modifications peuvent affecter les affectations des autres scènes.", "Für alle Szenen verfügbar. Speichern aktualisiert project.ron. Änderungen können Zuweisungen in anderen Szenen beeinflussen.", "所有场景共享。保存时更新 project.ron。更改可能影响其他场景中的绑定。", "すべてのシーンで共有されます。保存すると project.ron が更新されます。変更は他のシーンの割り当てにも影響することがあります。"),
    MechanicManifestChanged => ("Project mechanics changed on disk. Reopen the project before saving.", "Las mecánicas del proyecto cambiaron en disco. Vuelve a abrir el proyecto antes de guardar.", "As mecânicas do projeto mudaram no disco. Reabra o projeto antes de salvar.", "Les mécaniques du projet ont changé sur le disque. Rouvrez le projet avant d’enregistrer.", "Die Projektmechaniken wurden auf dem Datenträger geändert. Öffne das Projekt vor dem Speichern erneut.", "磁盘上的项目玩法机制已更改。请重新打开项目后再保存。", "ディスク上のプロジェクトのメカニクスが変更されました。保存する前にプロジェクトを開き直してください。"),
    SaveProjectMechanicsBeforeSaveAs => ("Save the current scene or undo the project mechanics changes before using Save As.", "Guarda la escena actual o deshaz los cambios en las mecánicas del proyecto antes de usar Guardar como.", "Salve a cena atual ou desfaça as alterações nas mecânicas do projeto antes de usar Salvar como.", "Enregistrez la scène actuelle ou annulez les modifications des mécaniques du projet avant d’utiliser Enregistrer sous.", "Speichere die aktuelle Szene oder mache Änderungen an Projektmechaniken rückgängig, bevor du Speichern unter verwendest.", "使用另存为之前，请保存当前场景或撤销对项目玩法机制的更改。", "名前を付けて保存する前に、現在のシーンを保存するか、プロジェクトのメカニクスへの変更を元に戻してください。"),
    MechanicProjectDeleteHelp => ("Delete the shared definition. Only this scene’s assignments are removed automatically.", "Elimina la definición compartida. Solo se quitan automáticamente las asignaciones de esta escena.", "Exclui a definição compartilhada. Só as atribuições desta cena são removidas automaticamente.", "Supprime la définition partagée. Seules les affectations de cette scène sont retirées automatiquement.", "Löscht die gemeinsame Definition. Nur Zuweisungen dieser Szene werden automatisch entfernt.", "删除共享定义。仅自动移除当前场景中的绑定。", "共有定義を削除します。自動的に解除されるのはこのシーン内の割り当てのみです。"),
    MechanicNew => ("New mechanic", "Nueva mecánica", "Nova mecânica", "Nouvelle mécanique", "Neue Mechanik", "新建玩法机制", "メカニクスを新規作成"),
    MechanicSelect => ("Select a mechanic", "Seleccionar mecánica", "Selecionar mecânica", "Sélectionner une mécanique", "Mechanik auswählen", "选择玩法机制", "メカニクスを選択"),
    MechanicTemplates => ("Starter templates", "Plantillas iniciales", "Modelos iniciais", "Modèles de départ", "Startvorlagen", "入门模板", "スターターテンプレート"),
    MechanicCharacter => ("Character / Player", "Personaje / Jugador", "Personagem / Jogador", "Personnage / Joueur", "Figur / Spieler", "角色 / 玩家", "キャラクター / プレイヤー"),
    MechanicNpc => ("NPC / AI", "PNJ / IA", "PNJ / IA", "PNJ / IA", "NSC / KI", "NPC / AI", "NPC / AI"),
    MechanicWorld => ("Scene / World", "Escena / Mundo", "Cena / Mundo", "Scène / Monde", "Szene / Welt", "场景 / 世界", "シーン / ワールド"),
    MechanicId => ("ID", "ID", "ID", "ID", "ID", "ID", "ID"),
    Description => ("Description", "Descripción", "Descrição", "Description", "Beschreibung", "描述", "説明"),
    Duplicate => ("Duplicate", "Duplicar", "Duplicar", "Dupliquer", "Duplizieren", "复制", "複製"),
    MechanicParameters => ("Parameters", "Parámetros", "Parâmetros", "Paramètres", "Parameter", "参数", "パラメーター"),
    MechanicDefault => ("Default value", "Valor predeterminado", "Valor padrão", "Valeur par défaut", "Standardwert", "默认值", "既定値"),
    MechanicFloat => ("Decimal", "Decimal", "Decimal", "Décimal", "Dezimalzahl", "小数", "小数"),
    MechanicInt => ("Integer", "Entero", "Inteiro", "Entier", "Ganzzahl", "整数", "整数"),
    MechanicBool => ("Boolean", "Booleano", "Booleano", "Booléen", "Wahrheitswert", "布尔值", "真偽値"),
    MechanicString => ("Text", "Texto", "Texto", "Texte", "Text", "文本", "テキスト"),
    MechanicAddParameter => ("Add parameter", "Añadir parámetro", "Adicionar parâmetro", "Ajouter un paramètre", "Parameter hinzufügen", "添加参数", "パラメーターを追加"),
    MechanicRhai => ("Rhai code", "Código Rhai", "Código Rhai", "Code Rhai", "Rhai-Code", "Rhai 代码", "Rhai コード"),
    MechanicImport => ("Import .rhai", "Importar .rhai", "Importar .rhai", "Importer un .rhai", ".rhai importieren", "导入 .rhai", ".rhai をインポート"),
    MechanicInline => ("Copy to inline editor", "Copiar al editor integrado", "Copiar para o editor integrado", "Copier dans l’éditeur intégré", "In den integrierten Editor kopieren", "复制到内置编辑器", "組み込みエディターにコピー"),
    MechanicValidation => ("Validation console", "Consola de validación", "Console de validação", "Console de validation", "Validierungskonsole", "验证控制台", "検証コンソール"),
    MechanicValid => ("Script is valid.", "El script es válido.", "O script é válido.", "Le script est valide.", "Das Skript ist gültig.", "脚本有效。", "スクリプトは有効です。"),
    MechanicError => ("Error", "Error", "Erro", "Erreur", "Fehler", "错误", "エラー"),
    MechanicEditFailed => ("Could not update mechanics: {0}", "No se pudieron actualizar las mecánicas: {0}", "Não foi possível atualizar as mecânicas: {0}", "Impossible de mettre à jour les mécaniques : {0}", "Mechaniken konnten nicht aktualisiert werden: {0}", "无法更新玩法机制: {0}", "メカニクスを更新できませんでした: {0}"),
    MechanicWarning => ("Warning", "Aviso", "Aviso", "Avertissement", "Warnung", "警告", "警告"),
    MechanicDuplicateId => ("That mechanic ID is already in use.", "Ese ID de mecánica ya está en uso.", "Esse ID de mecânica já está em uso.", "Cet identifiant de mécanique est déjà utilisé.", "Diese Mechanik-ID wird bereits verwendet.", "该玩法机制 ID 已被使用。", "このメカニクス ID はすでに使用されています。"),
    MechanicMissingFile => ("Could not read the referenced Rhai file.", "No se pudo leer el archivo Rhai indicado.", "Não foi possível ler o arquivo Rhai indicado.", "Impossible de lire le fichier Rhai indiqué.", "Die verknüpfte Rhai-Datei konnte nicht gelesen werden.", "无法读取引用的 Rhai 文件。", "参照先の Rhai ファイルを読み込めませんでした。"),
    MechanicDeleteHelp => ("Delete the scene definition and detach its instances in this scene.", "Elimina la definición y desvincula sus instancias en esta escena.", "Exclui a definição e desvincula suas instâncias nesta cena.", "Supprime la définition et détache ses instances dans cette scène.", "Löscht die Definition und entfernt ihre Zuweisungen in dieser Szene.", "删除场景定义，并解除该定义在当前场景中的所有绑定。", "シーンの定義を削除し、このシーン内のインスタンスの割り当てを解除します。"),
    MechanicAssignments => ("Assignments", "Asignaciones", "Atribuições", "Affectations", "Zuweisungen", "已绑定的玩法机制", "割り当て"),
    MechanicInspectorPending => ("Apply or discard Inspector edits first.", "Aplica o descarta primero los cambios del Inspector.", "Aplique ou descarte primeiro as alterações do Inspetor.", "Appliquez ou annulez d’abord les modifications de l’inspecteur.", "Wende zuerst die Änderungen im Inspektor an oder verwirf sie.", "请先应用或放弃检查器中的更改。", "先にインスペクターの変更を適用するか破棄してください。"),
    MechanicAttach => ("Attach mechanic", "Asignar mecánica", "Atribuir mecânica", "Attacher une mécanique", "Mechanik zuweisen", "绑定玩法机制", "メカニクスを割り当て"),
    MechanicDetach => ("Detach", "Desvincular", "Desvincular", "Détacher", "Zuweisung entfernen", "解除绑定", "割り当てを解除"),
    MechanicEnabled => ("Enabled", "Activada", "Ativada", "Activée", "Aktiv", "启用", "有効"),
    MechanicOverride => ("Override", "Personalizar", "Substituir", "Personnaliser", "Überschreiben", "覆盖值", "上書き"),
    MechanicUnknown => ("Definition not found.", "No se encontró la definición.", "Definição não encontrada.", "Définition introuvable.", "Definition nicht gefunden.", "找不到定义。", "定義が見つかりません。"),
    MechanicNoneAvailable => ("No compatible mechanics available.", "No hay mecánicas compatibles disponibles.", "Não há mecânicas compatíveis disponíveis.", "Aucune mécanique compatible disponible.", "Keine kompatiblen Mechaniken verfügbar.", "没有兼容的玩法机制。", "互換性のあるメカニクスはありません。"),
    TemplateDash => ("Player dash ability", "Habilidad de impulso del jugador", "Habilidade de arrancada do jogador", "Ruée du joueur", "Sprintfähigkeit des Spielers", "玩家冲刺能力", "プレイヤーのダッシュ能力"),
    TemplatePatrol => ("NPC patrol", "Patrulla de PNJ", "Patrulha de PNJ", "Patrouille de PNJ", "NSC-Patrouille", "NPC 巡逻", "NPC の巡回"),
    TemplateChase => ("NPC chase", "Persecución de PNJ", "Perseguição de PNJ", "Poursuite de PNJ", "NSC-Verfolgung", "NPC 追逐", "NPC の追跡"),
    TemplateGuard => ("NPC guard", "Guardia de PNJ", "Guarda de PNJ", "Garde de PNJ", "NSC-Wache", "NPC 守卫", "NPC の警備"),
    TemplateRule => ("Global rule", "Regla global", "Regra global", "Règle globale", "Globale Regel", "全局规则", "グローバルルール"),
    TemplateWeather => ("Weather", "Clima", "Clima", "Météo", "Wetter", "天气", "天候"),
    TemplateEvent => ("World event", "Evento del mundo", "Evento do mundo", "Événement du monde", "Weltereignis", "世界事件", "ワールドイベント"),
    Level3d => ("3D Levels", "Niveles 3D", "Níveis 3D", "Niveaux 3D", "3D-Level", "3D 关卡", "3D レベル"),
    Level3dHelp => ("Add a 3D level without changing the scene’s 2D entities.", "Añade un nivel 3D sin modificar las entidades 2D de la escena.", "Adicione um nível 3D sem alterar as entidades 2D da cena.", "Ajoutez un niveau 3D sans modifier les entités 2D de la scène.", "Füge ein 3D-Level hinzu, ohne die 2D-Entitäten der Szene zu ändern.", "添加 3D 关卡，不影响场景中的 2D 实体。", "シーンの 2D エンティティを変更せずに 3D レベルを追加します。"),
    LevelEnable => ("Create 3D level", "Crear nivel 3D", "Criar nível 3D", "Créer un niveau 3D", "3D-Level erstellen", "创建 3D 关卡", "3D レベルを作成"),
    LevelDisable => ("Disable 3D level", "Desactivar nivel 3D", "Desativar nível 3D", "Désactiver le niveau 3D", "3D-Level deaktivieren", "禁用 3D 关卡", "3D レベルを無効化"),
    LevelDisableHelp => ("Remove the 3D level from this scene. Undo restores it.", "Quita el nivel 3D de la escena. Deshacer lo restaura.", "Remove o nível 3D da cena. Desfazer o restaura.", "Retire le niveau 3D de la scène. L’annulation le restaure.", "Entfernt das 3D-Level aus der Szene. Rückgängig stellt es wieder her.", "从此场景中移除 3D 关卡。可以撤销以恢复。", "このシーンから 3D レベルを削除します。「元に戻す」で復元できます。"),
    LevelInvalid => ("Invalid 3D settings", "Ajustes 3D no válidos", "Configurações 3D inválidas", "Réglages 3D invalides", "Ungültige 3D-Einstellungen", "3D 设置无效", "無効な 3D 設定"),
    LevelEditFailed => ("Could not update the 3D level: {0}", "No se pudo actualizar el nivel 3D: {0}", "Não foi possível atualizar o nível 3D: {0}", "Impossible de mettre à jour le niveau 3D : {0}", "3D-Level konnte nicht aktualisiert werden: {0}", "无法更新 3D 关卡: {0}", "3D レベルを更新できませんでした: {0}"),
    LevelTerrain => ("Ground and terrain", "Suelo y terreno", "Solo e terreno", "Sol et terrain", "Boden und Gelände", "地面与地形", "地面と地形"),
    LevelElevation => ("Elevation", "Elevación", "Elevação", "Élévation", "Höhe", "高程", "標高"),
    LevelGridSpacing => ("Grid spacing", "Espaciado de la cuadrícula", "Espaçamento da grade", "Pas de la grille", "Rasterabstand", "网格间距", "グリッド間隔"),
    LevelGridColor => ("Grid color", "Color de la cuadrícula", "Cor da grade", "Couleur de la grille", "Rasterfarbe", "网格颜色", "グリッドの色"),
    LevelLighting => ("Sky and lighting", "Cielo e iluminación", "Céu e iluminação", "Ciel et éclairage", "Himmel und Beleuchtung", "天空与光照", "空と照明"),
    SkyDay => ("Day", "Día", "Dia", "Jour", "Tag", "白天", "昼"),
    SkySunset => ("Sunset", "Atardecer", "Pôr do sol", "Coucher de soleil", "Sonnenuntergang", "日落", "夕暮れ"),
    SkyNight => ("Night", "Noche", "Noite", "Nuit", "Nacht", "夜晚", "夜"),
    SkyOvercast => ("Overcast", "Nublado", "Nublado", "Couvert", "Bewölkt", "阴天", "曇り"),
    SkyCustom => ("Custom", "Personalizado", "Personalizado", "Personnalisé", "Benutzerdefiniert", "自定义", "カスタム"),
    SkyColor => ("Sky color", "Color del cielo", "Cor do céu", "Couleur du ciel", "Himmelsfarbe", "天空颜色", "空の色"),
    SunAngle => ("Sun angle (°)", "Ángulo solar (°)", "Ângulo solar (°)", "Angle du soleil (°)", "Sonnenwinkel (°)", "太阳角度 (°)", "太陽の角度 (°)"),
    SunAzimuth => ("Azimuth", "Acimut", "Azimute", "Azimut", "Azimut", "方位角", "方位角"),
    SunAltitude => ("Altitude", "Altura", "Altitude", "Élévation", "Höhenwinkel", "高度角", "仰角"),
    SunColor => ("Sun color", "Color del sol", "Cor do sol", "Couleur du soleil", "Sonnenfarbe", "太阳光颜色", "太陽光の色"),
    SunIntensity => ("Sun intensity", "Intensidad solar", "Intensidade solar", "Intensité du soleil", "Sonnenintensität", "太阳光强度", "太陽光の強さ"),
    AmbientColor => ("Ambient color", "Color ambiental", "Cor ambiente", "Couleur ambiante", "Umgebungsfarbe", "环境光颜色", "環境光の色"),
    AmbientIntensity => ("Ambient brightness", "Brillo ambiental", "Brilho ambiente", "Luminosité ambiante", "Umgebungshelligkeit", "环境光亮度", "環境光の明るさ"),
    LevelFog => ("Distance fog", "Niebla a distancia", "Neblina à distância", "Brouillard de distance", "Entfernungsnebel", "距离雾", "距離フォグ"),
    LevelFogColor => ("Fog color", "Color de la niebla", "Cor da neblina", "Couleur du brouillard", "Nebelfarbe", "雾颜色", "フォグの色"),
    FogStart => ("Fog start", "Inicio de la niebla", "Início da neblina", "Début du brouillard", "Nebelbeginn", "雾起始距离", "フォグの開始距離"),
    FogEnd => ("Fog end", "Fin de la niebla", "Fim da neblina", "Fin du brouillard", "Nebelende", "雾结束距离", "フォグの終了距離"),
    LevelCamera => ("3D camera", "Cámara 3D", "Câmera 3D", "Caméra 3D", "3D-Kamera", "3D 相机", "3D カメラ"),
    CameraPerspective => ("Perspective", "Perspectiva", "Perspectiva", "Perspective", "Perspektive", "透视", "透視投影"),
    CameraIsometric => ("Isometric", "Isométrica", "Isométrica", "Isométrique", "Isometrisch", "等轴测", "等角投影"),
    CameraThirdPerson => ("Third person", "Tercera persona", "Terceira pessoa", "Troisième personne", "Dritte Person", "第三人称", "三人称視点"),
    CameraTopDown => ("Top-down", "Vista cenital", "Vista de cima", "Vue de dessus", "Draufsicht", "俯视", "見下ろし"),
    CameraLookAt => ("Look-at point", "Punto de mira", "Ponto de mira", "Point visé", "Blickziel", "注视点", "注視点"),
    CameraFov => ("Field of view (°)", "Campo de visión (°)", "Campo de visão (°)", "Champ de vision (°)", "Sichtfeld (°)", "视野角 (°)", "視野角 (°)"),
    LevelObjects => ("3D objects", "Objetos 3D", "Objetos 3D", "Objets 3D", "3D-Objekte", "3D 物体", "3D オブジェクト"),
    LevelAddObject => ("Add object", "Añadir objeto", "Adicionar objeto", "Ajouter un objet", "Objekt hinzufügen", "添加物体", "オブジェクトを追加"),
    ModelImportProp => ("Import 3D object", "Importar objeto 3D", "Importar objeto 3D", "Importer un objet 3D", "3D-Objekt importieren", "导入 3D 物体", "3D オブジェクトをインポート"),
    ModelImportCharacter => ("Import character model", "Importar modelo de personaje", "Importar modelo de personagem", "Importer un modèle de personnage", "Charaktermodell importieren", "导入角色模型", "キャラクターモデルをインポート"),
    ModelImportHelp => ("GLB, glTF or OBJ. Files are copied into the project.", "GLB, glTF u OBJ. Los archivos se copian al proyecto.", "GLB, glTF ou OBJ. Os arquivos são copiados para o projeto.", "GLB, glTF ou OBJ. Les fichiers sont copiés dans le projet.", "GLB, glTF oder OBJ. Dateien werden ins Projekt kopiert.", "支持 GLB、glTF 或 OBJ。文件将复制到项目中。", "GLB、glTF、OBJ に対応しています。ファイルはプロジェクトにコピーされます。"),
    ModelImportFailed => ("Could not load 3D model: {0}", "No se pudo cargar el modelo 3D: {0}", "Não foi possível carregar o modelo 3D: {0}", "Impossible de charger le modèle 3D : {0}", "3D-Modell konnte nicht geladen werden: {0}", "无法加载 3D 模型: {0}", "3D モデルを読み込めませんでした: {0}"),
    Character3d => ("3D character", "Personaje 3D", "Personagem 3D", "Personnage 3D", "3D-Charakter", "3D 角色", "3D キャラクター"),
    CharacterLibrary3d => ("3D character library", "Biblioteca de personajes 3D", "Biblioteca de personagens 3D", "Bibliothèque de personnages 3D", "3D-Charakterbibliothek", "3D 角色库", "3D キャラクターライブラリー"),
    CharacterNewTemplate3d => ("New 3D template", "Nueva plantilla 3D", "Novo modelo 3D", "Nouveau modèle 3D", "Neue 3D-Vorlage", "新建 3D 模板", "3D テンプレートを新規作成"),
    CharacterSaveTemplate3d => ("Save current as template", "Guardar personaje como plantilla", "Salvar personagem como modelo", "Enregistrer le personnage comme modèle", "Charakter als Vorlage speichern", "将当前角色保存为模板", "現在のキャラクターをテンプレートとして保存"),
    CharacterEditTemplate3d => ("Edit template", "Editar plantilla", "Editar modelo", "Modifier le modèle", "Vorlage bearbeiten", "编辑模板", "テンプレートを編集"),
    CharacterImportLibrary3d => ("Import templates from another level", "Importar plantillas de otro nivel", "Importar modelos de outro nível", "Importer les modèles d’un autre niveau", "Vorlagen aus einem anderen Level importieren", "从其他关卡导入模板", "別のレベルからテンプレートをインポート"),
    CharacterImportLibraryFailed3d => ("Could not read the 3D character library: {0}", "No se pudo leer la biblioteca de personajes 3D: {0}", "Não foi possível ler a biblioteca de personagens 3D: {0}", "Impossible de lire la bibliothèque de personnages 3D : {0}", "3D-Charakterbibliothek konnte nicht gelesen werden: {0}", "无法读取 3D 角色库: {0}", "3D キャラクターライブラリーを読み込めませんでした: {0}"),
    CharacterImportLibraryProject3d => ("Choose a level from the same project to reuse its models and clips.", "Elige un nivel del mismo proyecto para reutilizar sus modelos y clips.", "Escolha um nível do mesmo projeto para reutilizar seus modelos e clipes.", "Choisissez un niveau du même projet pour réutiliser ses modèles et ses clips.", "Wähle ein Level aus demselben Projekt, um seine Modelle und Clips wiederzuverwenden.", "选择同一项目中的关卡以复用其模型和动画片段。", "同じプロジェクト内のレベルを選び、モデルとクリップを再利用します。"),
    CharacterPlace3d => ("Place in level", "Colocar en el nivel", "Colocar no nível", "Placer dans le niveau", "Im Level platzieren", "放入关卡", "レベルに配置"),
    CharacterPlacements3d => ("Characters in this level", "Personajes en este nivel", "Personagens neste nível", "Personnages dans ce niveau", "Charaktere in diesem Level", "当前关卡中的角色", "このレベルのキャラクター"),
    CharacterPlayer3d => ("Player", "Jugador", "Jogador", "Joueur", "Spielfigur", "玩家", "プレイヤー"),
    CharacterNpc3d => ("NPC", "PNJ", "NPC", "PNJ", "NSC", "NPC", "NPC"),
    CharacterAddPlayer3d => ("Add player mannequin", "Añadir maniquí de jugador", "Adicionar manequim de jogador", "Ajouter un mannequin joueur", "Spielfigur als Modellpuppe hinzufügen", "添加玩家人偶", "プレイヤー用マネキンを追加"),
    CharacterMannequin3d => ("Built-in mannequin", "Maniquí integrado", "Manequim integrado", "Mannequin intégré", "Integrierte Modellpuppe", "内置人偶", "組み込みマネキン"),
    CharacterImportAnimation3d => ("Import custom animation (.glb/.gltf)", "Importar animación propia (.glb/.gltf)", "Importar animação própria (.glb/.gltf)", "Importer une animation personnalisée (.glb/.gltf)", "Eigene Animation importieren (.glb/.gltf)", "导入自定义动画 (.glb/.gltf)", "カスタムアニメーションをインポート (.glb/.gltf)"),
    CharacterImportAnimationFailed3d => ("Could not load 3D animation: {0}", "No se pudo cargar la animación 3D: {0}", "Não foi possível carregar a animação 3D: {0}", "Impossible de charger l’animation 3D : {0}", "3D-Animation konnte nicht geladen werden: {0}", "无法加载 3D 动画: {0}", "3D アニメーションを読み込めませんでした: {0}"),
    CharacterAnimationCompatibility3d => ("Imported clips need the same node names and hierarchy as the character model.", "Los clips importados requieren los mismos nombres de nodo y la misma jerarquía que el modelo del personaje.", "Os clipes importados precisam dos mesmos nomes de nós e da mesma hierarquia do modelo do personagem.", "Les clips importés nécessitent les mêmes noms de nœuds et la même hiérarchie que le modèle du personnage.", "Importierte Clips benötigen dieselben Knotennamen und dieselbe Hierarchie wie das Charaktermodell.", "导入片段的节点名称和层级结构必须与角色模型一致。", "インポートするクリップのノード名と階層は、キャラクターモデルと一致している必要があります。"),
    CharacterPreset3d => ("Preset: {0}", "Predeterminada: {0}", "Predefinição: {0}", "Préréglage : {0}", "Vorgabe: {0}", "预设: {0}", "プリセット: {0}"),
    CharacterEmbedded3d => ("Embedded: {0}", "Integrado: {0}", "Incorporado: {0}", "Intégré : {0}", "Eingebettet: {0}", "内嵌: {0}", "埋め込み: {0}"),
    CharacterExternal3d => ("Imported: {0}", "Importado: {0}", "Importado: {0}", "Importé : {0}", "Importiert: {0}", "已导入: {0}", "インポート済み: {0}"),
    CharacterPreviewAnimation3d => ("Preview", "Previsualizar", "Pré-visualizar", "Prévisualiser", "Vorschau", "预览", "プレビュー"),
    PresetIdle3d => ("Idle", "Reposo", "Em repouso", "Au repos", "Leerlauf", "待机", "待機"),
    PresetWalk3d => ("Walk", "Caminar", "Andar", "Marcher", "Gehen", "行走", "歩く"),
    PresetRun3d => ("Run", "Correr", "Correr", "Courir", "Laufen", "奔跑", "走る"),
    PresetJump3d => ("Jump", "Saltar", "Pular", "Sauter", "Springen", "跳跃", "ジャンプ"),
    PresetAttack3d => ("Attack", "Atacar", "Atacar", "Attaquer", "Angreifen", "攻击", "攻撃"),
    PresetInteract3d => ("Interact", "Interactuar", "Interagir", "Interagir", "Interagieren", "交互", "インタラクト"),
    PresetWave3d => ("Wave", "Saludar", "Acenar", "Faire signe", "Winken", "挥手", "手を振る"),
    Character3dEmpty => ("Import a character model to configure it here.", "Importa un modelo de personaje para configurarlo aquí.", "Importe um modelo de personagem para configurá-lo aqui.", "Importez un modèle de personnage pour le configurer ici.", "Importiere ein Charaktermodell, um es hier einzustellen.", "导入角色模型后即可在此配置。", "ここで設定するには、キャラクターモデルをインポートしてください。"),
    CharacterMoveSpeed => ("Movement speed", "Velocidad de movimiento", "Velocidade de movimento", "Vitesse de déplacement", "Bewegungstempo", "移动速度", "移動速度"),
    CharacterPreviewHelp => ("Drag to orbit · Scroll to zoom", "Arrastra para orbitar · Rueda para acercar", "Arraste para orbitar · Role para ampliar", "Glissez pour orbiter · Molette pour zoomer", "Ziehen zum Drehen · Scrollen zum Zoomen", "拖动以环绕旋转 · 滚动滚轮以缩放", "ドラッグで視点を回転 · スクロールでズーム"),
    CharacterObjStatic => ("Presets work on every model. Custom clips need a compatible GLB or glTF model.", "Las animaciones predeterminadas funcionan con todos los modelos. Los clips propios requieren un modelo GLB o glTF compatible.", "As predefinições funcionam em todos os modelos. Clipes próprios requerem um modelo GLB ou glTF compatível.", "Les préréglages fonctionnent avec tous les modèles. Les clips personnalisés nécessitent un modèle GLB ou glTF compatible.", "Vorgaben funktionieren mit jedem Modell. Eigene Clips benötigen ein kompatibles GLB- oder glTF-Modell.", "预设适用于所有模型。自定义片段需要兼容的 GLB 或 glTF 模型。", "プリセットはすべてのモデルで使用できます。カスタムクリップには互換性のある GLB または glTF モデルが必要です。"),
    CharacterNoClips => ("This model has no animation clips.", "Este modelo no contiene clips de animación.", "Este modelo não contém clipes de animação.", "Ce modèle ne contient aucun clip d’animation.", "Dieses Modell enthält keine Animationsclips.", "此模型没有动画片段。", "このモデルにアニメーションクリップはありません。"),
    CharacterActionClips => ("Animations by action", "Animaciones por acción", "Animações por ação", "Animations par action", "Animationen pro Aktion", "各动作的动画", "アクション別アニメーション"),
    CharacterWalk => ("Action: Walk", "Acción: Al caminar", "Ação: Ao caminhar", "Action : Marcher", "Aktion: Beim Gehen", "动作: 行走", "アクション: 歩く"),
    CharacterNoClip => ("No clip", "Sin clip", "Sem clipe", "Aucun clip", "Kein Clip", "无片段", "クリップなし"),
    CharacterUnnamedClip => ("Clip {0} (unnamed)", "Clip {0} (sin nombre)", "Clipe {0} (sem nome)", "Clip {0} (sans nom)", "Clip {0} (ohne Namen)", "片段 {0} (未命名)", "クリップ {0} (名前なし)"),
    CharacterMissingClip => ("Clip {0} (missing)", "Clip {0} (no disponible)", "Clipe {0} (ausente)", "Clip {0} (manquant)", "Clip {0} (fehlt)", "片段 {0} (缺失)", "クリップ {0} (見つかりません)"),
    CharacterClipSpeed => ("Playback speed", "Velocidad del clip", "Velocidade de reprodução", "Vitesse de lecture", "Wiedergabetempo", "播放速度", "再生速度"),
    LevelSelectObject => ("Select an object", "Seleccionar objeto", "Selecionar objeto", "Sélectionner un objet", "Objekt auswählen", "选择物体", "オブジェクトを選択"),
    LevelCollision => ("Collision", "Colisión", "Colisão", "Collision", "Kollision", "碰撞", "コリジョン"),
    LevelColor => ("Base color", "Color base", "Cor base", "Couleur de base", "Grundfarbe", "基础颜色", "ベースカラー"),
    LevelMetallic => ("Metallic", "Metalizado", "Metálico", "Métallique", "Metallisch", "金属度", "金属度"),
    LevelRoughness => ("Roughness", "Rugosidad", "Rugosidade", "Rugosité", "Rauheit", "粗糙度", "粗さ"),
    LevelEmissive => ("Emissive color", "Color de emisión", "Cor emissiva", "Couleur d’émission", "Emissionsfarbe", "自发光颜色", "発光色"),
    LevelPreviewHelp => ("Drag to orbit · Right drag to pan · Scroll to zoom · Click to select", "Arrastra para orbitar · Botón derecho para desplazar · Rueda para acercar · Clic para seleccionar", "Arraste para orbitar · Arraste com o botão direito para mover · Role para ampliar · Clique para selecionar", "Glissez pour orbiter · Clic droit et glissez pour déplacer · Molette pour zoomer · Cliquez pour sélectionner", "Ziehen zum Drehen · Rechts ziehen zum Verschieben · Scrollen zum Zoomen · Klicken zum Auswählen", "拖动以环绕旋转 · 按住右键拖动以平移 · 滚动滚轮以缩放 · 单击选择", "ドラッグで視点を回転 · 右ボタンでドラッグしてパン · スクロールでズーム · クリックで選択"),
    ShapeCube => ("Cube", "Cubo", "Cubo", "Cube", "Würfel", "立方体", "立方体"),
    ShapeSphere => ("Sphere", "Esfera", "Esfera", "Sphère", "Kugel", "球体", "球"),
    ShapeCylinder => ("Cylinder", "Cilindro", "Cilindro", "Cylindre", "Zylinder", "圆柱体", "円柱"),
    ShapePlane => ("Plane", "Plano", "Plano", "Plan", "Ebene", "平面", "平面"),
    ShapeCapsule => ("Capsule", "Cápsula", "Cápsula", "Capsule", "Kapsel", "胶囊体", "カプセル"),
    ShapePrism => ("Prism", "Prisma", "Prisma", "Prisme", "Prisma", "棱柱", "角柱"),
    AnimTargetEntity => ("Selected entity", "Entidad seleccionada", "Entidade selecionada", "Entité sélectionnée", "Ausgewählte Entität", "选中的实体", "選択中のエンティティ"),
    AnimTargetCharacter => ("Character template", "Plantilla de personaje", "Modelo de personagem", "Modèle de personnage", "Charaktervorlage", "角色模板", "キャラクターテンプレート"),
    AnimNoTarget => ("Select an entity or character to edit animations.", "Selecciona una entidad o personaje para editar animaciones.", "Selecione uma entidade ou personagem para editar animações.", "Sélectionnez une entité ou un personnage pour éditer les animations.", "Wähle eine Entität oder einen Charakter, um Animationen zu bearbeiten.", "选择实体或角色以编辑动画。", "アニメーションを編集するエンティティまたはキャラクターを選択してください。"),
    AnimLivePreview => ("Live preview", "Vista previa en vivo", "Prévia ao vivo", "Aperçu en direct", "Live-Vorschau", "实时预览", "リアルタイムプレビュー"),
    AnimPause => ("Pause", "Pausar", "Pausar", "Pause", "Pause", "暂停", "一時停止"),
    AnimStepPrev => ("Prev", "Ant.", "Ant.", "Préc.", "Zurück", "上一帧", "前のフレーム"),
    AnimStepNext => ("Next", "Sig.", "Próx.", "Suiv.", "Weiter", "下一帧", "次のフレーム"),
    AnimImportSection => ("Import external animation", "Importar animación externa", "Importar animação externa", "Importer une animation externe", "Externe Animation importieren", "导入外部动画", "外部アニメーションをインポート"),
    AnimImportSpriteSheet => ("Import sprite sheet (PNG)", "Importar hoja de sprites (PNG)", "Importar folha de sprites (PNG)", "Importer une feuille de sprites (PNG)", "Spritesheet importieren (PNG)", "导入精灵图集 (PNG)", "スプライトシートをインポート (PNG)"),
    AnimImportFramePngs => ("Import frame PNGs...", "Importar fotogramas PNG...", "Importar quadros PNG...", "Importer des images PNG...", "PNG-Einzelbilder importieren...", "导入 PNG 帧...", "PNG フレームをインポート..."),
    AnimImportGif => ("Import animated GIF...", "Importar GIF animado...", "Importar GIF animado...", "Importer un GIF animé...", "Animiertes GIF importieren...", "导入 GIF 动画...", "アニメーション GIF をインポート..."),
    AnimCreateSection => ("Create animation in editor", "Crear animación en el editor", "Criar animação no editor", "Créer une animation dans l’éditeur", "Animation im Editor erstellen", "在编辑器中创建动画", "エディターでアニメーションを作成"),
    AnimCanvasSize => ("Frame size", "Tamaño de cuadro", "Tamanho do quadro", "Taille d’image", "Bildgröße", "帧尺寸", "フレームのサイズ"),
    AnimName => ("Animation name", "Nombre de animación", "Nome da animação", "Nom de l’animation", "Animationsname", "动画名称", "アニメーション名"),
    AnimToolPencil => ("Pencil", "Lápiz", "Lápis", "Crayon", "Stift", "铅笔", "鉛筆"),
    AnimToolEraser => ("Eraser", "Borrador", "Borracha", "Gomme", "Radierer", "橡皮擦", "消しゴム"),
    AnimToolFill => ("Fill", "Rellenar", "Preencher", "Remplir", "Füllen", "填充", "塗りつぶし"),
    AnimClearFrame => ("Clear", "Limpiar", "Limpar", "Effacer", "Leeren", "清空", "クリア"),
    AnimDuplicateFrame => ("Duplicate", "Duplicar", "Duplicar", "Dupliquer", "Duplizieren", "复制", "複製"),
    AnimSaveAndAttach => ("Save & attach animation", "Guardar y asignar animación", "Salvar e anexar animação", "Enregistrer et attacher l’animation", "Speichern & Animation zuweisen", "保存并绑定动画", "アニメーションを保存して割り当て"),
    AnimFillFrames => ("Fill 0..N", "Rellenar 0..N", "Preencher 0..N", "Remplir 0..N", "0..N füllen", "填充 0..N", "0..N を埋める"),
    AnimTriggersSection => ("Moment & action triggers", "Disparadores por momento y acción", "Gatilhos de momento e ação", "Déclencheurs de moment et d’action", "Moment- & Aktionsauslöser", "事件与动作触发器", "イベントとアクションのトリガー"),
    AnimAddTrigger => ("Add trigger", "Agregar disparador", "Adicionar gatilho", "Ajouter un déclencheur", "Auslöser hinzufügen", "添加触发器", "トリガーを追加"),
    AnimRemoveTrigger => ("Remove", "Quitar", "Remover", "Supprimer", "Entfernen", "移除", "削除"),
    AnimTriggerCondition => ("When", "Cuándo", "Quando", "Quand", "Wann", "触发条件", "発動条件"),
    AnimTriggerClip => ("Play clip", "Reproducir clip", "Reproduzir clipe", "Lire le clip", "Clip abspielen", "播放片段", "再生するクリップ"),
    AnimTriggerReturnTo => ("Then return to", "Luego volver a", "Depois voltar para", "Puis revenir à", "Danach zurück zu", "随后返回", "再生後に戻るクリップ"),
    AnimTriggerReturnNone => ("Stay on clip", "Mantener clip", "Manter clipe", "Rester sur le clip", "Auf Clip bleiben", "停留在当前片段", "現在のクリップを維持"),
    AnimTriggerPriority => ("Priority", "Prioridad", "Prioridade", "Priorité", "Priorität", "优先级", "優先度"),
    AnimCondOnStart => ("Moment: On Start", "Momento: Al iniciar", "Momento: Ao iniciar", "Moment : Au démarrage", "Moment: Beim Start", "事件: 开始时", "イベント: 開始時"),
    AnimCondOnTimer => ("Moment: On Timer", "Momento: Por temporizador", "Momento: Por temporizador", "Moment : Minuteur", "Moment: Nach Timer", "事件: 计时器触发时", "イベント: タイマー作動時"),
    AnimCondOnTriggerEnter => ("Moment: On Trigger Enter", "Momento: Al entrar en zona", "Momento: Ao entrar no gatilho", "Moment : Entrée de zone", "Moment: Bei Trigger-Eintritt", "事件: 进入触发区时", "イベント: トリガーに入ったとき"),
    AnimCondOnCollisionEnter => ("Moment: On Collision", "Momento: Al colisionar", "Momento: Ao colidir", "Moment : Collision", "Moment: Bei Kollision", "事件: 碰撞时", "イベント: 衝突時"),
    AnimCondOnIdle => ("Action: On Idle", "Acción: En reposo", "Ação: Parado", "Action : Inactif", "Aktion: Im Leerlauf", "动作: 待机时", "アクション: 待機時"),
    AnimCondOnMove => ("Action: On Move", "Acción: Al moverse", "Ação: Ao mover", "Action : En mouvement", "Aktion: Bei Bewegung", "动作: 移动时", "アクション: 移動時"),
    AnimCondOnInteract => ("Action: On Interact", "Acción: Al interactuar", "Ação: Ao interagir", "Action : Interagir", "Aktion: Bei Interaktion", "动作: 交互时", "アクション: インタラクト時"),
    AnimCondOnAttack => ("Action: On Attack", "Acción: Al atacar", "Ação: Ao atacar", "Action : Attaquer", "Aktion: Bei Angriff", "动作: 攻击时", "アクション: 攻撃時"),
    AnimCondOnInputAction => ("Action: Input Action", "Acción: Entrada de tecla", "Ação: Ação de entrada", "Action : Entrée clavier", "Aktion: Eingabeaktion", "动作: 输入动作", "アクション: 入力アクション"),
    AnimCondOnCustomEvent => ("Action: Script Event", "Acción: Evento de script", "Ação: Evento de script", "Action : Événement script", "Aktion: Skript-Ereignis", "动作: 脚本事件", "アクション: スクリプトイベント"),
    AnimIntervalSecs => ("Interval (s)", "Intervalo (s)", "Intervalo (s)", "Intervalle (s)", "Intervall (s)", "间隔 (秒)", "間隔 (秒)"),
    AnimRepeating => ("Repeating", "Repetir", "Repetir", "Répéter", "Wiederholen", "重复", "繰り返す"),
    AnimOtherEntityFilter => ("Other entity (optional)", "Otra entidad (opcional)", "Outra entidade (opcional)", "Autre entité (optionnel)", "Andere Entität (optional)", "另一实体 (可选)", "相手のエンティティ (任意)"),
    AnimInputActionName => ("Action name", "Nombre de acción", "Nome da ação", "Nom de l’action", "Aktionsname", "动作名称", "アクション名"),
    AnimJustPressed => ("Just pressed", "Al pulsar", "Ao pressionar", "À l’appui", "Beim Drücken", "仅在按下瞬间", "押した瞬間のみ"),
    AnimCustomEventName => ("Event name", "Nombre del evento", "Nome do evento", "Nom de l’événement", "Ereignisname", "事件名称", "イベント名"),
    AnimImportedLog => ("Imported animation for {0}.", "Animación importada para {0}.", "Animação importada para {0}.", "Animation importée pour {0}.", "Animation für {0} importiert.", "已为 {0} 导入动画。", "{0} のアニメーションをインポートしました。"),
    AnimSavedLog => ("Saved and attached animation '{0}'.", "Animación '{0}' guardada y asignada.", "Animação '{0}' salva e anexada.", "Animation « {0} » enregistrée et attachée.", "Animation „{0}“ gespeichert und zugewiesen.", "已保存并绑定动画 '{0}'。", "アニメーション '{0}' を保存して割り当てました。"),
    NodePlayAudio => ("PlayAudio", "Reproducir audio", "Reproduzir áudio", "Lire l’audio", "Audio abspielen", "播放音频", "オーディオを再生"),
    NodeStopAudio => ("StopAudio", "Detener audio", "Parar áudio", "Arrêter l’audio", "Audio stoppen", "停止音频", "オーディオを停止"),
    NodeSetAudioVolume => ("SetAudioVolume", "Ajustar volumen", "Ajustar volume", "Régler le volume", "Lautstärke einstellen", "设置音量", "音量を設定"),
    NodeBool => ("Boolean", "Booleano", "Booleano", "Booléen", "Wahrheitswert", "布尔值", "真偽値"),
    NodeShowDialogue => ("Show dialogue", "Mostrar diálogo", "Mostrar diálogo", "Afficher le dialogue", "Dialog anzeigen", "显示对话", "会話を表示"),
    NodeShowChoices => ("Show choices", "Mostrar opciones", "Mostrar escolhas", "Afficher les choix", "Auswahl anzeigen", "显示选项", "選択肢を表示"),
    NodeSetSwitch => ("Set switch", "Cambiar interruptor", "Definir interruptor", "Définir l’interrupteur", "Schalter setzen", "设置开关", "スイッチを設定"),
    NodeGetSwitch => ("Get switch", "Leer interruptor", "Ler interruptor", "Lire l’interrupteur", "Schalter lesen", "获取开关", "スイッチを取得"),
    NodeSetVar => ("Set variable", "Asignar variable", "Definir variável", "Définir la variable", "Variable setzen", "设置变量", "変数を設定"),
    NodeGetVar => ("Get variable", "Leer variable", "Ler variável", "Lire la variable", "Variable lesen", "获取变量", "変数を取得"),
    NodeGiveItem => ("Give item", "Dar objeto", "Dar item", "Donner un objet", "Gegenstand geben", "给予道具", "アイテムを渡す"),
    NodeRemoveItem => ("Remove item", "Quitar objeto", "Remover item", "Retirer un objet", "Gegenstand entfernen", "移除道具", "アイテムを取り除く"),
    NodeHealParty => ("Heal party", "Curar grupo", "Curar grupo", "Soigner le groupe", "Gruppe heilen", "恢复队伍", "パーティーを回復"),
    NodeTransferMap => ("Transfer map", "Cambiar de mapa", "Mudar de mapa", "Changer de carte", "Karte wechseln", "切换地图", "マップを移動"),
    NodeStartBattle => ("Start battle", "Iniciar combate", "Iniciar batalha", "Lancer le combat", "Kampf starten", "开始战斗", "戦闘を開始"),
    NodeSaveGame => ("Save game", "Guardar partida", "Salvar jogo", "Sauvegarder la partie", "Spiel speichern", "保存游戏", "ゲームを保存"),
    NodeLoadGame => ("Load game", "Cargar partida", "Carregar jogo", "Charger la partie", "Spiel laden", "载入游戏", "ゲームをロード"),
    PortFlow => ("Flow", "Flujo", "Fluxo", "Flux", "Ablauf", "流程", "フロー"),
    PortBool => ("Bool", "Booleano", "Booleano", "Booléen", "Boolesch", "布尔值", "真偽値"),
    PortOutputShort => ("out", "salida", "saída", "sortie", "aus", "输出", "出力"),
    PortInputShort => ("in", "entrada", "entrada", "entrée", "ein", "输入", "入力"),
    PortVolume => ("volume", "volumen", "volume", "volume", "Lautstärke", "音量", "音量"),
    PortValue => ("value", "valor", "valor", "valeur", "Wert", "值", "値"),
    PortCondition => ("condition", "condición", "condição", "condition", "Bedingung", "条件", "条件"),
    PortRadians => ("radians", "radianes", "radianos", "radians", "Bogenmaß", "弧度", "ラジアン"),
    PortTrue => ("true", "verdadero", "verdadeiro", "vrai", "wahr", "真", "真"),
    PortFalse => ("false", "falso", "falso", "faux", "falsch", "假", "偽"),
    TilemapEditor => ("Tilemap Editor", "Editor de mapas", "Editor de mapas", "Éditeur de carte", "Karten-Editor", "瓦片地图编辑器", "タイルマップエディター"),
    RpgDatabase => ("RPG Database", "Base de datos RPG", "Banco de dados RPG", "Base de données RPG", "RPG-Datenbank", "RPG 数据库", "RPG データベース"),
    ToolbarNewProject => ("New Project", "Nuevo proyecto", "Novo projeto", "Nouveau projet", "Neues Projekt", "新建项目", "プロジェクトを新規作成"),
    ToolbarOpenProject => ("Open Project", "Abrir proyecto", "Abrir projeto", "Ouvrir un projet", "Projekt öffnen", "打开项目", "プロジェクトを開く"),
    ToolbarMode => ("Mode", "Modo", "Modo", "Mode", "Modus", "模式", "モード"),
    ModeMap => ("Map", "Mapa", "Mapa", "Carte", "Karte", "地图", "マップ"),
    ModeEntity => ("Entity", "Entidad", "Entidade", "Entité", "Entität", "实体", "エンティティ"),
    ModeEvent => ("Event", "Evento", "Evento", "Événement", "Ereignis", "事件", "イベント"),
    ToolbarLayer => ("Layer", "Capa", "Camada", "Calque", "Ebene", "图层", "レイヤー"),
    LayerGround => ("Ground", "Suelo", "Chão", "Sol", "Boden", "地面", "地面"),
    LayerDecoration => ("Decoration", "Decoración", "Decoração", "Décoration", "Dekoration", "装饰", "装飾"),
    LayerCollision => ("Collision", "Colisión", "Colisão", "Collision", "Kollision", "碰撞", "コリジョン"),
    LayerOverhead => ("Overhead", "Superior", "Superior", "Premier plan", "Überkopf", "上层", "頭上"),
    ToolbarBrush => ("Brush", "Pincel", "Pincel", "Pinceau", "Pinsel", "画笔", "ブラシ"),
    ToolPencil => ("Pencil", "Lápiz", "Lápis", "Crayon", "Stift", "铅笔", "鉛筆"),
    ToolRectangle => ("Rectangle", "Rectángulo", "Retângulo", "Rectangle", "Rechteck", "矩形", "矩形"),
    ToolFloodFill => ("Flood Fill", "Relleno", "Preencher", "Remplissage", "Füllen", "区域填充", "塗りつぶし"),
    ToolEraser => ("Eraser", "Borrador", "Borracha", "Gomme", "Radierer", "橡皮擦", "消しゴム"),
    ToggleGrid => ("Grid", "Cuadrícula", "Grade", "Grille", "Raster", "网格", "グリッド"),
    ZoomOut => ("Zoom Out", "Alejar", "Diminuir zoom", "Dézoomer", "Verkleinern", "缩小", "縮小"),
    ZoomIn => ("Zoom In", "Acercar", "Aumentar zoom", "Zoomer", "Vergrößern", "放大", "拡大"),
    ZoomReset => ("Reset Zoom", "Restablecer zoom", "Redefinir zoom", "Réinitialiser le zoom", "Zoom zurücksetzen", "重置缩放", "ズームをリセット"),
    TilePalette => ("Tile Palette", "Paleta de tiles", "Paleta de tiles", "Palette de tuiles", "Kachelpalette", "瓦片面板", "タイルパレット"),
    MapLayers => ("Layers", "Capas", "Camadas", "Calques", "Ebenen", "图层", "レイヤー"),
    MapSize => ("Map Size", "Tamaño del mapa", "Tamanho do mapa", "Taille de la carte", "Kartengröße", "地图大小", "マップサイズ"),
    MapWidth => ("Width", "Ancho", "Largura", "Largeur", "Breite", "宽度", "幅"),
    MapHeight => ("Height", "Alto", "Altura", "Hauteur", "Höhe", "高度", "高さ"),
    MapSizePresets => ("Size presets", "Tamaños predefinidos", "Tamanhos predefinidos", "Tailles prédéfinies", "Größenvorgaben", "尺寸预设", "サイズのプリセット"),
    MapSingleScreen => ("Single Screen", "Una pantalla", "Uma tela", "Un écran", "Ein Bildschirm", "单屏", "1 画面"),
    MapWideCorridor => ("Wide Corridor", "Pasillo horizontal", "Corredor horizontal", "Couloir horizontal", "Waagerechter Korridor", "横向走廊", "横長の通路"),
    MapTallHall => ("Tall Hall", "Pasillo vertical", "Corredor vertical", "Couloir vertical", "Senkrechter Korridor", "纵向走廊", "縦長の通路"),
    MapLargeArea => ("Large Area", "Zona grande", "Área grande", "Grande zone", "Großes Gebiet", "大型区域", "広いエリア"),
    MapHugeWorld => ("Huge World", "Mundo enorme", "Mundo enorme", "Monde immense", "Riesige Welt", "巨型世界", "広大なワールド"),
    MapScreens => ("screens", "pantallas", "telas", "écrans", "Bildschirme", "屏", "画面"),
    MapFit => ("Fit Map", "Encuadrar mapa", "Enquadrar mapa", "Cadrer la carte", "Karte einpassen", "适应视图", "マップ全体を表示"),
    MapPan => ("Pan map", "Desplazar mapa", "Deslocar mapa", "Déplacer la carte", "Karte verschieben", "平移地图", "マップをパン"),
    MapMinimap => ("Minimap · Click or drag to navigate", "Minimapa · Haz clic o arrastra para navegar", "Minimapa · Clique ou arraste para navegar", "Minicarte · Cliquez ou faites glisser pour naviguer", "Minikarte · Klicken oder ziehen zum Navigieren", "小地图 · 单击或拖动以导航", "ミニマップ · クリックまたはドラッグで移動"),
    MapCameraFrame => ("Show playable frame", "Mostrar encuadre de juego", "Mostrar quadro de jogo", "Afficher le cadre de jeu", "Spielbereich anzeigen", "显示游戏画面范围", "プレイ画面の枠を表示"),
    MapFollowPlayer => ("Follow player", "Seguir al jugador", "Seguir o jogador", "Suivre le joueur", "Spieler folgen", "跟随玩家", "プレイヤーを追従"),
    MapClampCamera => ("Keep camera within map", "Limitar cámara al mapa", "Limitar câmera ao mapa", "Limiter la caméra à la carte", "Kamera auf Karte begrenzen", "将相机限制在地图内", "カメラをマップ内に制限"),
    MapViewportWidth => ("Screen width (px)", "Ancho de pantalla (px)", "Largura da tela (px)", "Largeur de l’écran (px)", "Bildschirmbreite (px)", "屏幕宽度 (px)", "画面の幅 (px)"),
    MapViewportHeight => ("Screen height (px)", "Alto de pantalla (px)", "Altura da tela (px)", "Hauteur de l’écran (px)", "Bildschirmhöhe (px)", "屏幕高度 (px)", "画面の高さ (px)"),
    CameraFollowTarget => ("Follow entity (name)", "Seguir entidad (nombre)", "Seguir entidade (nome)", "Suivre l’entité (nom)", "Entität folgen (Name)", "跟随实体 (名称)", "追従するエンティティ (名前)"),
    CameraSmoothing => ("Follow speed", "Velocidad de seguimiento", "Velocidade de acompanhamento", "Vitesse de suivi", "Folgegeschwindigkeit", "跟随速度", "追従速度"),
    CameraDeadzoneX => ("Dead zone X", "Zona muerta X", "Zona morta X", "Zone morte X", "Totzone X", "X 轴死区", "デッドゾーン X"),
    CameraDeadzoneY => ("Dead zone Y", "Zona muerta Y", "Zona morta Y", "Zone morte Y", "Totzone Y", "Y 轴死区", "デッドゾーン Y"),
    MapTileSize => ("Tile Size", "Tamaño de tile", "Tamanho do tile", "Taille de tuile", "Kachelgröße", "瓦片大小", "タイルサイズ"),
    MapClearLayer => ("Clear Layer", "Limpiar capa", "Limpar camada", "Effacer le calque", "Ebene leeren", "清空图层", "レイヤーをクリア"),
    MapSave => ("Save Map", "Guardar mapa", "Salvar mapa", "Enregistrer la carte", "Karte speichern", "保存地图", "マップを保存"),
    MapReload => ("Reload Map", "Recargar mapa", "Recarregar mapa", "Recharger la carte", "Karte neu laden", "重新加载地图", "マップを再読み込み"),
    MapHelp => (
        "Left click/drag to paint · Middle/right drag or Space + drag to pan · Scroll to zoom",
        "Clic o arrastre izquierdo para pintar · Arrastra con el botón central, derecho o con Espacio para desplazar · Rueda para ajustar el zoom",
        "Clique ou arraste com o botão esquerdo para pintar · Arraste com o botão do meio, direito ou com Espaço para deslocar · Roda para ajustar o zoom",
        "Clic ou glisser gauche pour peindre · Glisser avec le bouton central, droit ou avec Espace pour déplacer · Molette pour zoomer",
        "Linksklick oder Ziehen zum Malen · Mit mittlerer, rechter Maustaste oder Leertaste die Ansicht ziehen · Mausrad zum Zoomen",
        "单击或按住左键拖动以绘制 · 中键/右键拖动或空格 + 拖动以平移 · 滚动滚轮以缩放",
        "左クリック／ドラッグで描画 · 中／右ボタンまたは Space + ドラッグでパン · スクロールでズーム",
    ),
    MapCollisionTag => ("Solid", "Sólido", "Sólido", "Solide", "Fest", "不可穿越", "通行不可"),
    MapLayerVisible => ("Visible", "Visible", "Visível", "Visible", "Sichtbar", "可见", "表示"),
    TileGrass => ("Grass", "Hierba", "Grama", "Herbe", "Gras", "草地", "草地"),
    TileWater => ("Water", "Agua", "Água", "Eau", "Wasser", "水面", "水"),
    TilePath => ("Path", "Camino", "Caminho", "Chemin", "Pfad", "小路", "小道"),
    TileStoneWall => ("Stone Wall", "Muro de piedra", "Muro de pedra", "Mur de pierre", "Steinmauer", "石墙", "石壁"),
    TileTree => ("Tree", "Árbol", "Árvore", "Arbre", "Baum", "树", "木"),
    TileWoodFloor => ("Wood Floor", "Suelo de madera", "Piso de madeira", "Parquet", "Holzboden", "木地板", "木の床"),
    TileRoof => ("Roof", "Tejado", "Telhado", "Toit", "Dach", "屋顶", "屋根"),
    TileDoor => ("Door", "Puerta", "Porta", "Porte", "Tür", "门", "ドア"),
    TileChest => ("Chest", "Cofre", "Baú", "Coffre", "Truhe", "宝箱", "宝箱"),
    TileHazard => ("Hazard", "Trampa", "Perigo", "Piège", "Gefahr", "危险地形", "危険地形"),
    TileBridge => ("Bridge", "Puente", "Ponte", "Pont", "Brücke", "桥", "橋"),
    TileFlowers => ("Flowers", "Flores", "Flores", "Fleurs", "Blumen", "花", "花"),
    DbActors => ("Actors", "Personajes", "Personagens", "Acteurs", "Charaktere", "角色", "キャラクター"),
    DbClasses => ("Classes", "Clases", "Classes", "Classes", "Klassen", "职业", "職業"),
    DbSkills => ("Skills", "Habilidades", "Habilidades", "Compétences", "Fähigkeiten", "技能", "スキル"),
    DbItems => ("Items", "Objetos", "Itens", "Objets", "Gegenstände", "道具", "アイテム"),
    DbEnemies => ("Enemies", "Enemigos", "Inimigos", "Ennemis", "Gegner", "敌人", "敵"),
    DbQuests => ("Quests", "Misiones", "Missões", "Quêtes", "Quests", "任务", "クエスト"),
    DbSwitchesVars => ("Switches & Variables", "Interruptores y variables", "Interruptores e variáveis", "Interrupteurs et variables", "Schalter & Variablen", "开关和变量", "スイッチと変数"),
    DbDialogues => ("Dialogues", "Diálogos", "Diálogos", "Dialogues", "Dialoge", "对话", "会話"),
    DbAdd => ("+ Add", "+ Añadir", "+ Adicionar", "+ Ajouter", "+ Hinzufügen", "+ 添加", "+ 追加"),
    DbDuplicate => ("Duplicate", "Duplicar", "Duplicar", "Dupliquer", "Duplizieren", "复制", "複製"),
    DbSave => ("Save Database", "Guardar base de datos", "Salvar banco de dados", "Enregistrer la base", "Datenbank speichern", "保存数据库", "データベースを保存"),
    DbReload => ("Reload", "Recargar", "Recarregar", "Recharger", "Neu laden", "重新加载", "再読み込み"),
    DbSearch => ("Filter…", "Filtrar…", "Filtrar…", "Filtrer…", "Filtern…", "筛选…", "絞り込み…"),
    DbEmpty => (
        "No entries yet. Click + Add to create one.",
        "Aún no hay entradas. Pulsa + Añadir para crear una.",
        "Nenhuma entrada ainda. Clique em + Adicionar para criar uma.",
        "Aucune entrée pour l’instant. Cliquez sur + Ajouter pour en créer une.",
        "Noch keine Einträge. Klicken Sie auf + Hinzufügen, um einen zu erstellen.",
        "尚无条目。单击 + 添加以创建条目。",
        "項目がありません。+ 追加をクリックして作成してください。",
    ),
    DbSelectEntry => (
        "Select an entry to edit it.",
        "Selecciona una entrada para editarla.",
        "Selecione uma entrada para editá-la.",
        "Sélectionnez une entrée pour la modifier.",
        "Wählen Sie einen Eintrag zum Bearbeiten aus.",
        "选择要编辑的条目。",
        "編集する項目を選択してください。",
    ),
    DbSavedNotice => ("Saved", "Guardado", "Salvo", "Enregistré", "Gespeichert", "已保存", "保存済み"),
    DbUnsavedNotice => ("Unsaved changes", "Cambios sin guardar", "Alterações não salvas", "Modifications non enregistrées", "Ungespeicherte Änderungen", "未保存的更改", "未保存の変更"),
    DbDeleteReferenced => ("Cannot delete: referenced by", "No se puede eliminar: lo referencia", "Não é possível excluir: referenciado por", "Suppression impossible : référencé par", "Löschen nicht möglich: referenziert von", "无法删除，引用方为", "削除できません。参照元"),
    DbEnemyTroops => ("Enemy troops", "Grupos de enemigos", "Grupos de inimigos", "Groupes d’ennemis", "Gegnergruppen", "敌方队伍", "敵グループ"),
    DbDialogueNodes => ("Dialogue nodes", "Nodos de diálogo", "Nós de diálogo", "Nœuds de dialogue", "Dialogknoten", "对话节点", "会話ノード"),
    DbId => ("ID", "ID", "ID", "ID", "ID", "ID", "ID"),
    DbClassId => ("Class ID", "ID de clase", "ID da classe", "ID de classe", "Klassen-ID", "职业 ID", "職業 ID"),
    DbLevel => ("Level", "Nivel", "Nível", "Niveau", "Stufe", "等级", "レベル"),
    DbMaxHp => ("Max HP", "PV máx.", "HP máx.", "PV max", "Max. TP", "最大 HP", "最大 HP"),
    DbMaxMp => ("Max MP", "PM máx.", "MP máx.", "PM max", "Max. MP", "最大 MP", "最大 MP"),
    DbAttack => ("Attack", "Ataque", "Ataque", "Attaque", "Angriff", "攻击力", "攻撃力"),
    DbDefense => ("Defense", "Defensa", "Defesa", "Défense", "Verteidigung", "防御力", "防御力"),
    DbSpeed => ("Speed", "Velocidad", "Velocidade", "Vitesse", "Tempo", "速度", "素早さ"),
    DbSpritePath => ("Sprite Path", "Ruta del sprite", "Caminho do sprite", "Chemin du sprite", "Sprite-Pfad", "精灵路径", "スプライトのパス"),
    DbNotes => ("Notes", "Notas", "Notas", "Notes", "Notizen", "备注", "メモ"),
    DbDescription => ("Description", "Descripción", "Descrição", "Description", "Beschreibung", "描述", "説明"),
    DbHpGrowth => ("HP Growth", "Crec. PV", "Cresc. HP", "Croiss. PV", "TP-Wachstum", "HP 成长", "HP 成長"),
    DbMpGrowth => ("MP Growth", "Crec. PM", "Cresc. MP", "Croiss. PM", "MP-Wachstum", "MP 成长", "MP 成長"),
    DbAtkGrowth => ("ATK Growth", "Crec. ATQ", "Cresc. ATQ", "Croiss. ATQ", "ANG-Wachstum", "攻击力成长", "攻撃力成長"),
    DbDefGrowth => ("DEF Growth", "Crec. DEF", "Cresc. DEF", "Croiss. DEF", "VER-Wachstum", "防御力成长", "防御力成長"),
    DbSpdGrowth => ("SPD Growth", "Crec. VEL", "Cresc. VEL", "Croiss. VIT", "TMP-Wachstum", "速度成长", "素早さ成長"),
    DbMpCost => ("MP Cost", "Coste PM", "Custo MP", "Coût PM", "MP-Kosten", "MP 消耗", "消費 MP"),
    DbPower => ("Power", "Potencia", "Poder", "Puissance", "Stärke", "威力", "威力"),
    DbElement => ("Element", "Elemento", "Elemento", "Élément", "Element", "属性", "属性"),
    DbTargetScope => ("Target", "Objetivo", "Alvo", "Cible", "Ziel", "目标", "対象"),
    DbCategory => ("Category", "Categoría", "Categoria", "Catégorie", "Kategorie", "类别", "カテゴリ"),
    DbPrice => ("Price", "Precio", "Preço", "Prix", "Preis", "价格", "価格"),
    DbConsumable => ("Consumable", "Consumible", "Consumível", "Consommable", "Verbrauchbar", "消耗品", "消耗品"),
    DbEffectValue => ("Effect Value", "Valor de efecto", "Valor do efeito", "Valeur d’effet", "Effektwert", "效果值", "効果値"),
    DbExpReward => ("EXP Reward", "Recompensa EXP", "Recompensa EXP", "Récompense EXP", "EP-Belohnung", "经验值奖励", "獲得経験値"),
    DbGoldReward => ("Gold Reward", "Recompensa oro", "Recompensa ouro", "Récompense or", "Gold-Belohnung", "金币奖励", "獲得ゴールド"),
    DbTitle => ("Title", "Título", "Título", "Titre", "Titel", "标题", "タイトル"),
    DbGiver => ("Quest Giver", "Quien la otorga", "Doador da missão", "Donneur de quête", "Auftraggeber", "任务发布者", "依頼主"),
    DbObjective => ("Objective", "Objetivo", "Objetivo", "Objectif", "Ziel", "任务目标", "目標"),
    DbRequiredSwitch => ("Required Switch", "Interruptor requerido", "Interruptor necessário", "Interrupteur requis", "Benötigter Schalter", "所需开关", "必要なスイッチ"),
    DbSwitches => ("Switches", "Interruptores", "Interruptores", "Interrupteurs", "Schalter", "开关", "スイッチ"),
    DbVariables => ("Variables", "Variables", "Variáveis", "Variables", "Variablen", "变量", "変数"),
    DbInitialValue => ("Initial Value", "Valor inicial", "Valor inicial", "Valeur initiale", "Anfangswert", "初始值", "初期値"),
    DbSpeaker => ("Speaker", "Hablante", "Falante", "Interlocuteur", "Sprecher", "说话者", "話者"),
    DbLines => ("Dialogue Lines", "Líneas de diálogo", "Linhas de diálogo", "Lignes de dialogue", "Dialogzeilen", "对话台词", "セリフ"),
    DbAddLine => ("+ Line", "+ Línea", "+ Linha", "+ Ligne", "+ Zeile", "+ 台词", "+ セリフ"),
    DbChoices => ("Choices", "Opciones", "Escolhas", "Choix", "Auswahlmöglichkeiten", "选项", "選択肢"),
    DbAddChoice => ("+ Choice", "+ Opción", "+ Escolha", "+ Choix", "+ Option", "+ 选项", "+ 選択肢"),
    DbChoiceText => ("Choice Text", "Texto de opción", "Texto da escolha", "Texte du choix", "Optionstext", "选项文本", "選択肢のテキスト"),
    DbNextDialogue => ("Next Dialogue ID", "ID del siguiente diálogo", "ID do próximo diálogo", "ID du dialogue suivant", "Nächste Dialog-ID", "下一段对话 ID", "次の会話 ID"),
    AddAudioFirst => ("Add an AudioSource first.", "Añade primero una fuente de audio.", "Adicione uma fonte de áudio primeiro.", "Ajoutez d’abord une source audio.", "Fügen Sie zuerst eine Audioquelle hinzu.", "请先添加音源组件。", "先に音源を追加してください。"),
    AddSpriteFirst => ("Add a Sprite first.", "Añade primero un sprite.", "Adicione um sprite primeiro.", "Ajoutez d’abord un sprite.", "Fügen Sie zuerst ein Sprite hinzu.", "请先添加精灵组件。", "先にスプライトを追加してください。"),
    AssetIndexFailed => ("Could not index assets in {0}: {1}", "No se pudieron indexar los recursos en {0}: {1}", "Não foi possível indexar os recursos em {0}: {1}", "Impossible d’indexer les ressources dans {0} : {1}", "Ressourcen in {0} konnten nicht indiziert werden: {1}", "无法对 {0} 中的资源建立索引: {1}", "{0} のアセットをインデックス化できませんでした: {1}"),
    InvalidAssetSource => ("Choose a PNG or supported audio file: {0}", "Elige un archivo PNG o de audio compatible: {0}", "Escolha um arquivo PNG ou de áudio compatível: {0}", "Choisissez un fichier PNG ou audio pris en charge : {0}", "Wählen Sie eine PNG- oder unterstützte Audiodatei: {0}", "请选择 PNG 或受支持的音频文件: {0}", "PNG または対応するオーディオファイルを選択してください: {0}"),
    BlankProjectName => ("Project name cannot be blank.", "El nombre del proyecto no puede estar vacío.", "O nome do projeto não pode ficar em branco.", "Le nom du projet ne peut pas être vide.", "Der Projektname darf nicht leer sein.", "项目名称不能为空。", "プロジェクト名は空にできません。"),
    CaptureRuntimeStderrFailed => ("Could not capture nova_runtime stderr.", "No se pudo capturar la salida de error de nova_runtime.", "Não foi possível capturar a saída de erro do nova_runtime.", "Impossible de capturer la sortie d’erreur de nova_runtime.", "Die Fehlerausgabe von nova_runtime konnte nicht erfasst werden.", "无法捕获 nova_runtime 的标准错误输出。", "nova_runtime の標準エラー出力を取得できませんでした。"),
    CaptureRuntimeStdoutFailed => ("Could not capture nova_runtime stdout.", "No se pudo capturar la salida estándar de nova_runtime.", "Não foi possível capturar a saída padrão do nova_runtime.", "Impossible de capturer la sortie standard de nova_runtime.", "Die Standardausgabe von nova_runtime konnte nicht erfasst werden.", "无法捕获 nova_runtime 的标准输出。", "nova_runtime の標準出力を取得できませんでした。"),
    ConnectNodeToSelf => ("Cannot connect a node to itself", "No se puede conectar un nodo consigo mismo", "Não é possível conectar um nó a si mesmo", "Impossible de relier un nœud à lui-même", "Ein Knoten kann nicht mit sich selbst verbunden werden", "节点不能连接到自身", "ノードを自身に接続することはできません"),
    CouldNotCheckPath => ("Could not check {0}: {1}", "No se pudo comprobar {0}: {1}", "Não foi possível verificar {0}: {1}", "Impossible de vérifier {0} : {1}", "{0} konnte nicht geprüft werden: {1}", "无法检查 {0}: {1}", "{0} を確認できませんでした: {1}"),
    CouldNotCreatePath => ("Could not create {0}: {1}", "No se pudo crear {0}: {1}", "Não foi possível criar {0}: {1}", "Impossible de créer {0} : {1}", "{0} konnte nicht erstellt werden: {1}", "无法创建 {0}: {1}", "{0} を作成できませんでした: {1}"),
    CouldNotDeletePath => ("Could not delete {0}: {1}", "No se pudo eliminar {0}: {1}", "Não foi possível excluir {0}: {1}", "Impossible de supprimer {0} : {1}", "{0} konnte nicht gelöscht werden: {1}", "无法删除 {0}: {1}", "{0} を削除できませんでした: {1}"),
    CouldNotLoadPath => ("Could not load {0}: {1}", "No se pudo cargar {0}: {1}", "Não foi possível carregar {0}: {1}", "Impossible de charger {0} : {1}", "{0} konnte nicht geladen werden: {1}", "无法加载 {0}: {1}", "{0} を読み込めませんでした: {1}"),
    CouldNotOpenPath => ("Could not open {0}: {1}", "No se pudo abrir {0}: {1}", "Não foi possível abrir {0}: {1}", "Impossible d’ouvrir {0} : {1}", "{0} konnte nicht geöffnet werden: {1}", "无法打开 {0}: {1}", "{0} を開けませんでした: {1}"),
    CouldNotReadPath => ("Could not read {0}: {1}", "No se pudo leer {0}: {1}", "Não foi possível ler {0}: {1}", "Impossible de lire {0} : {1}", "{0} konnte nicht gelesen werden: {1}", "无法读取 {0}: {1}", "{0} を読み取れませんでした: {1}"),
    CouldNotResolvePath => ("Could not resolve {0}: {1}", "No se pudo resolver la ruta {0}: {1}", "Não foi possível resolver o caminho {0}: {1}", "Impossible de résoudre le chemin {0} : {1}", "Der Pfad {0} konnte nicht aufgelöst werden: {1}", "无法解析 {0}: {1}", "{0} を解決できませんでした: {1}"),
    CouldNotSavePath => ("Could not save {0}: {1}", "No se pudo guardar {0}: {1}", "Não foi possível salvar {0}: {1}", "Impossible d’enregistrer {0} : {1}", "{0} konnte nicht gespeichert werden: {1}", "无法保存 {0}: {1}", "{0} を保存できませんでした: {1}"),
    CouldNotWritePath => ("Could not write {0}: {1}", "No se pudo escribir en {0}: {1}", "Não foi possível gravar em {0}: {1}", "Impossible d’écrire dans {0} : {1}", "In {0} konnte nicht geschrieben werden: {1}", "无法写入 {0}: {1}", "{0} に書き込めませんでした: {1}"),
    DisconnectOccupiedPort => ("Disconnect the existing wire from the occupied port first", "Desconecta primero el cable del puerto ocupado", "Desconecte primeiro o fio da porta ocupada", "Déconnectez d’abord le fil du port occupé", "Trennen Sie zuerst die Verbindung am belegten Anschluss", "请先断开该端口上已有的连线", "先にこのポートの既存の接続を解除してください"),
    EnterProjectDirectory => ("Enter a directory for the project.", "Introduce una carpeta para el proyecto.", "Informe uma pasta para o projeto.", "Saisissez un dossier pour le projet.", "Geben Sie einen Ordner für das Projekt ein.", "请指定项目目录。", "プロジェクトフォルダーを指定してください。"),
    EnterProjectPath => ("Enter a project directory or project.ron path.", "Introduce la carpeta del proyecto o la ruta a project.ron.", "Informe a pasta do projeto ou o caminho para project.ron.", "Saisissez le dossier du projet ou le chemin vers project.ron.", "Geben Sie den Projektordner oder den Pfad zu project.ron ein.", "请输入项目目录或 project.ron 的路径。", "プロジェクトフォルダーまたは project.ron のパスを入力してください。"),
    EntrySceneNotFound => ("Entry scene not found: {0}", "No se encontró la escena inicial: {0}", "Cena inicial não encontrada: {0}", "Scène de démarrage introuvable : {0}", "Startszene nicht gefunden: {0}", "找不到入口场景: {0}", "開始シーンが見つかりません: {0}"),
    EntrySceneOutsideScenes => ("Entry scene must stay under scenes/: {0}", "La escena inicial debe estar dentro de scenes/: {0}", "A cena inicial deve ficar dentro de scenes/: {0}", "La scène de démarrage doit rester dans scenes/ : {0}", "Die Startszene muss unter scenes/ liegen: {0}", "入口场景必须位于 scenes/ 目录下: {0}", "開始シーンは scenes/ の下に配置してください: {0}"),
    ExportProjectMissing => ("No project.ron found. Save the scene under a project’s scenes/ directory.", "No se encontró project.ron. Guarda la escena en la carpeta scenes/ de un proyecto.", "O arquivo project.ron não foi encontrado. Salve a cena na pasta scenes/ de um projeto.", "Fichier project.ron introuvable. Enregistrez la scène dans le dossier scenes/ d’un projet.", "project.ron wurde nicht gefunden. Speichern Sie die Szene im Ordner scenes/ eines Projekts.", "找不到 project.ron。请将场景保存到项目的 scenes/ 目录下。", "project.ron が見つかりません。シーンをプロジェクトの scenes/ ディレクトリに保存してください。"),
    ExportSceneChanged => ("The scene changed on disk. Reopen or save it before exporting.", "La escena cambió en el disco. Vuelve a abrirla o guárdala antes de exportar.", "A cena foi alterada no disco. Reabra ou salve a cena antes de exportar.", "La scène a changé sur le disque. Rouvrez-la ou enregistrez-la avant l’exportation.", "Die Szene wurde auf dem Datenträger geändert. Öffnen oder speichern Sie sie vor dem Export erneut.", "磁盘上的场景已更改。请重新打开或保存后再导出。", "ディスク上のシーンが変更されました。エクスポートする前に、シーンを開き直すか保存してください。"),
    ExportScenePath => ("{0} must be a .ron scene under {1}/scenes/.", "{0} debe ser una escena .ron dentro de {1}/scenes/.", "{0} deve ser uma cena .ron em {1}/scenes/.", "{0} doit être une scène .ron dans {1}/scenes/.", "{0} muss eine .ron-Szene unter {1}/scenes/ sein.", "{0} 必须是 {1}/scenes/ 下的 .ron 场景文件。", "{0} は {1}/scenes/ 以下の .ron シーンファイルである必要があります。"),
    ExportStarted => ("Starting export to {0}", "Iniciando la exportación a {0}", "Iniciando a exportação para {0}", "Début de l’exportation vers {0}", "Export nach {0} wird gestartet", "正在开始导出到 {0}", "{0} へのエクスポートを開始します"),
    ExporterExited => ("nova_export exited with {0}: {1}", "nova_export terminó con {0}: {1}", "nova_export foi encerrado com {0}: {1}", "nova_export s’est arrêté avec le statut {0} : {1}", "nova_export wurde mit Status {0} beendet: {1}", "nova_export 已退出，退出状态为 {0}: {1}", "nova_export が終了ステータス {0} で終了しました: {1}"),
    GraphFileExtension => ("Expected a file name ending in {0}", "Se esperaba un nombre de archivo que terminara en {0}", "Esperava-se um nome de arquivo terminado em {0}", "Le nom du fichier doit se terminer par {0}", "Der Dateiname muss auf {0} enden", "文件名必须以 {0} 结尾", "ファイル名の末尾は {0} にしてください"),
    GraphDuplicateNode => ("duplicate node ID {0}", "ID de nodo duplicado: {0}", "ID de nó duplicado: {0}", "Identifiant de nœud en double : {0}", "Doppelte Knoten-ID {0}", "节点 ID 重复: {0}", "ノード ID が重複しています: {0}"),
    GraphDuplicateEvent => ("nodes {0} and {1} define the same event", "los nodos {0} y {1} definen el mismo evento", "os nós {0} e {1} definem o mesmo evento", "les nœuds {0} et {1} définissent le même événement", "die Knoten {0} und {1} definieren dasselbe Ereignis", "节点 {0} 和 {1} 定义了同一事件", "ノード {0} と {1} が同じイベントを定義しています"),
    GraphNonFiniteNumber => ("node {0} has a non-finite numeric literal", "el nodo {0} contiene un literal numérico no finito", "o nó {0} contém um literal numérico não finito", "le nœud {0} contient un littéral numérique non fini", "Knoten {0} enthält ein nicht endliches Zahlenliteral", "节点 {0} 的数值字面量不是有限值", "ノード {0} の数値リテラルが有限値ではありません"),
    GraphInvalidRpgFields => ("node {0} has invalid RPG fields", "el nodo {0} contiene campos RPG no válidos", "o nó {0} contém campos de RPG inválidos", "le nœud {0} contient des champs RPG non valides", "Knoten {0} enthält ungültige RPG-Felder", "节点 {0} 包含无效的 RPG 字段", "ノード {0} の RPG フィールドが無効です"),
    GraphMissingNode => ("connection references missing node {0}", "la conexión hace referencia al nodo inexistente {0}", "a conexão faz referência ao nó inexistente {0}", "la connexion référence le nœud manquant {0}", "die Verbindung verweist auf den fehlenden Knoten {0}", "连线引用了不存在的节点 {0}", "接続先のノード {0} が見つかりません"),
    GraphTypeMismatch => ("cannot connect {0} ({1}) to {2} ({3})", "no se puede conectar {0} ({1}) a {2} ({3})", "não é possível conectar {0} ({1}) a {2} ({3})", "impossible de relier {0} ({1}) à {2} ({3})", "{0} ({1}) kann nicht mit {2} ({3}) verbunden werden", "无法将 {0} ({1}) 连接到 {2} ({3})", "{0} ({1}) から {2} ({3}) に接続できません"),
    GraphMultipleDataInputs => ("multiple connections to data input {0}", "varias conexiones a la entrada de datos {0}", "várias conexões com a entrada de dados {0}", "plusieurs connexions vers l’entrée de données {0}", "mehrere Verbindungen zum Dateneingang {0}", "数据输入 {0} 有多条连线", "データ入力 {0} に複数の接続があります"),
    GraphMultipleFlowOutputs => ("multiple connections from flow output {0}", "varias conexiones desde la salida de flujo {0}", "várias conexões a partir da saída de fluxo {0}", "plusieurs connexions depuis la sortie de flux {0}", "mehrere Verbindungen vom Ablaufausgang {0}", "流程输出 {0} 有多条连线", "フロー出力 {0} から複数の接続があります"),
    GraphMissingDataInput => ("unconnected data input {0}", "entrada de datos sin conectar {0}", "entrada de dados não conectada {0}", "entrée de données non connectée {0}", "nicht verbundener Dateneingang {0}", "数据输入 {0} 未连接", "データ入力 {0} が未接続です"),
    GraphCycle => ("graph contains a cycle", "el grafo contiene un ciclo", "o grafo contém um ciclo", "le graphe contient un cycle", "der Graph enthält einen Zyklus", "节点图中存在循环", "グラフに循環があります"),
    GraphUpdateDataInStart => ("node {0} requires OnUpdate.dt but can execute from OnStart", "el nodo {0} necesita OnUpdate.dt, pero puede ejecutarse desde OnStart", "o nó {0} precisa de OnUpdate.dt, mas pode ser executado a partir de OnStart", "le nœud {0} nécessite OnUpdate.dt, mais peut s’exécuter depuis OnStart", "Knoten {0} benötigt OnUpdate.dt, kann aber von OnStart ausgeführt werden", "节点 {0} 需要 OnUpdate.dt，但也可能由 OnStart 触发", "ノード {0} には OnUpdate.dt が必要ですが、OnStart からも実行される可能性があります"),
    IncompatibleGraphPorts => ("Cannot connect {0} to {1}: the port types do not match", "No se puede conectar {0} a {1}: los tipos de puerto no coinciden", "Não é possível conectar {0} a {1}: os tipos de porta não correspondem", "Impossible de relier {0} à {1} : les types de port diffèrent", "{0} kann nicht mit {1} verbunden werden: Die Anschlusstypen stimmen nicht überein", "无法将 {0} 连接到 {1}: 端口类型不匹配", "{0} から {1} に接続できません: ポートの型が一致しません"),
    InvalidAudioClip => ("AudioSource clip: {0}", "Clip de la fuente de audio: {0}", "Clipe da fonte de áudio: {0}", "Clip de la source audio : {0}", "Clip der Audioquelle: {0}", "音源片段: {0}", "音源クリップ: {0}"),
    InvalidEntryScene => ("Invalid entry scene {0}: expected a .ron scene under scenes/ with a portable ASCII path.", "Escena inicial no válida {0}: se esperaba una escena .ron dentro de scenes/ con una ruta ASCII portátil.", "Cena inicial inválida {0}: esperava-se uma cena .ron em scenes/ com um caminho ASCII portátil.", "Scène de démarrage non valide {0} : une scène .ron dans scenes/ avec un chemin ASCII portable est attendue.", "Ungültige Startszene {0}: Erwartet wird eine .ron-Szene unter scenes/ mit einem portablen ASCII-Pfad.", "入口场景 {0} 无效: 需要位于 scenes/ 下的 .ron 场景文件，且路径须使用可移植的 ASCII 字符。", "開始シーン {0} が無効です: scenes/ 以下の .ron シーンで、移植可能な ASCII パスが必要です。"),
    InvalidLegacySpritePath => ("Legacy sprite path {0} must be relative to the scene directory and cannot contain parent traversal (..).", "La ruta antigua del sprite {0} debe ser relativa a la carpeta de la escena y no puede incluir referencias a la carpeta superior (..).", "O caminho antigo do sprite {0} deve ser relativo à pasta da cena e não pode conter referências à pasta superior (..).", "L’ancien chemin du sprite {0} doit être relatif au dossier de la scène et ne peut pas remonter au dossier parent (..).", "Der alte Sprite-Pfad {0} muss relativ zum Szenenordner sein und darf keine Verweise auf übergeordnete Ordner (..) enthalten.", "旧版精灵路径 {0} 必须相对于场景目录，并且不能包含上级目录引用 (..)。", "旧形式のスプライトパス {0} はシーンディレクトリからの相対パスで、親ディレクトリ参照 (..) を含めることはできません。"),
    InvalidScriptPath => ("Script path must be a scene-relative .rhai or .vscript.ron file (use /).", "La ruta del script debe apuntar a un archivo .rhai o .vscript.ron y ser relativa a la escena (usa /).", "O caminho do script deve apontar para um arquivo .rhai ou .vscript.ron e ser relativo à cena (use /).", "Le chemin du script doit désigner un fichier .rhai ou .vscript.ron, être relatif à la scène et utiliser /.", "Der Skriptpfad muss auf eine .rhai- oder .vscript.ron-Datei zeigen, relativ zur Szene sein und / verwenden.", "脚本必须是 .rhai 或 .vscript.ron 文件，路径必须相对于场景目录 (使用 /)。", "スクリプトには、シーンからの相対パスで .rhai または .vscript.ron ファイルを指定してください (区切り文字は /)。"),
    InvalidProjectManifest => ("Invalid project manifest {0}: {1}", "Manifiesto del proyecto no válido {0}: {1}", "Manifesto do projeto inválido {0}: {1}", "Manifeste de projet non valide {0} : {1}", "Ungültiges Projektmanifest {0}: {1}", "项目清单 {0} 无效: {1}", "プロジェクトマニフェスト {0} が無効です: {1}"),
    LaunchRuntimeFailed => ("Could not launch {0}: {1}", "No se pudo iniciar {0}: {1}", "Não foi possível iniciar {0}: {1}", "Impossible de lancer {0} : {1}", "{0} konnte nicht gestartet werden: {1}", "无法启动 {0}: {1}", "{0} を起動できませんでした: {1}"),
    NoFreeNodeIds => ("No free node IDs", "No quedan ID de nodo disponibles", "Não há IDs de nós disponíveis", "Aucun identifiant de nœud disponible", "Keine freien Knoten-IDs verfügbar", "没有可用的节点 ID", "使用できるノード ID がありません"),
    OpenedProject => ("Opened project {0} at {1}", "Se abrió el proyecto {0} en {1}", "Projeto {0} aberto em {1}", "Projet {0} ouvert dans {1}", "Projekt {0} unter {1} geöffnet", "已打开项目 {0}，位置为 {1}", "プロジェクト {0} を {1} から開きました"),
    PathAlreadyExists => ("{0} already exists.", "{0} ya existe.", "{0} já existe.", "{0} existe déjà.", "{0} ist bereits vorhanden.", "{0} 已存在。", "{0} はすでに存在します。"),
    PlayingScene => ("Playing scene: {0}", "Reproduciendo escena: {0}", "Executando a cena: {0}", "Lecture de la scène : {0}", "Szene wird abgespielt: {0}", "正在运行场景: {0}", "シーンを再生中: {0}"),
    ProjectDirectoryNotFound => ("Project directory not found: {0}", "No se encontró la carpeta del proyecto: {0}", "Pasta do projeto não encontrada: {0}", "Dossier du projet introuvable : {0}", "Projektordner nicht gefunden: {0}", "找不到项目目录: {0}", "プロジェクトフォルダーが見つかりません: {0}"),
    ReadRuntimeStreamFailed => ("Could not read nova_runtime {0}: {1}", "No se pudo leer el flujo {0} de nova_runtime: {1}", "Não foi possível ler o fluxo {0} de nova_runtime: {1}", "Impossible de lire le flux {0} de nova_runtime : {1}", "Der Ausgabestrom {0} von nova_runtime konnte nicht gelesen werden: {1}", "无法读取 nova_runtime 的 {0}: {1}", "nova_runtime の {0} を読み取れませんでした: {1}"),
    RunToolFailed => ("Could not run {0}: {1}", "No se pudo ejecutar {0}: {1}", "Não foi possível executar {0}: {1}", "Impossible d’exécuter {0} : {1}", "{0} konnte nicht ausgeführt werden: {1}", "无法运行 {0}: {1}", "{0} を実行できませんでした: {1}"),
    RuntimeExited => ("nova_runtime exited with {0}; see the Console.", "nova_runtime terminó con {0}; consulta la consola.", "nova_runtime foi encerrado com {0}; consulte o console.", "nova_runtime s’est arrêté avec le statut {0} ; consultez la console.", "nova_runtime wurde mit Status {0} beendet. Weitere Informationen stehen in der Konsole.", "nova_runtime 已退出，退出状态为 {0}; 详见控制台。", "nova_runtime が終了ステータス {0} で終了しました; コンソールを確認してください。"),
    RuntimeStatusCheckFailed => ("Could not check nova_runtime: {0}", "No se pudo consultar el estado de nova_runtime: {0}", "Não foi possível verificar o estado do nova_runtime: {0}", "Impossible de vérifier l’état de nova_runtime : {0}", "Der Status von nova_runtime konnte nicht geprüft werden: {0}", "无法检查 nova_runtime 的状态: {0}", "nova_runtime の状態を確認できませんでした: {0}"),
    SaveRecentProjectsFailed => ("Could not save recent projects at {0}: {1}", "No se pudieron guardar los proyectos recientes en {0}: {1}", "Não foi possível salvar os projetos recentes em {0}: {1}", "Impossible d’enregistrer les projets récents dans {0} : {1}", "Zuletzt verwendete Projekte konnten nicht in {0} gespeichert werden: {1}", "无法将最近的项目保存到 {0}: {1}", "最近のプロジェクトを {0} に保存できませんでした: {1}"),
    SaveSceneBeforeExport => ("Save the current scene before exporting.", "Guarda la escena actual antes de exportar.", "Salve a cena atual antes de exportar.", "Enregistrez la scène actuelle avant l’exportation.", "Speichern Sie die aktuelle Szene vor dem Export.", "请先保存当前场景再导出。", "エクスポートする前に現在のシーンを保存してください。"),
    SelectEntityFirst => ("Select an entity first.", "Selecciona primero una entidad.", "Selecione uma entidade primeiro.", "Sélectionnez d’abord une entité.", "Wählen Sie zuerst eine Entität aus.", "请先选择一个实体。", "先にエンティティを選択してください。"),
    StartExportWorkerFailed => ("Could not start the export worker: {0}", "No se pudo iniciar el proceso de exportación: {0}", "Não foi possível iniciar a tarefa de exportação: {0}", "Impossible de démarrer la tâche d’exportation : {0}", "Der Export-Thread konnte nicht gestartet werden: {0}", "无法启动导出任务: {0}", "エクスポート処理を開始できませんでした: {0}"),
    StartRuntimeLogReaderFailed => ("Could not start a nova_runtime log reader: {0}", "No se pudo iniciar el lector de registros de nova_runtime: {0}", "Não foi possível iniciar o leitor de logs do nova_runtime: {0}", "Impossible de démarrer le lecteur de journaux de nova_runtime : {0}", "Das Lesen der nova_runtime-Protokolle konnte nicht gestartet werden: {0}", "无法启动 nova_runtime 日志读取器: {0}", "nova_runtime のログ読み取り処理を開始できませんでした: {0}"),
    StopPlayBeforeExport => ("Stop Play before exporting. Its temporary scene is inside this project.", "Detén la reproducción antes de exportar. Su escena temporal está dentro de este proyecto.", "Pare a execução antes de exportar. A cena temporária está dentro deste projeto.", "Arrêtez la lecture avant l’exportation. Sa scène temporaire se trouve dans ce projet.", "Stoppen Sie die Wiedergabe vor dem Export. Die temporäre Szene liegt in diesem Projekt.", "请先停止运行再导出。运行时生成的临时场景文件位于此项目中。", "再生を停止してからエクスポートしてください。再生用の一時シーンファイルはこのプロジェクト内にあります。"),
    ToolNotFound => ("Could not find {0}. Place it next to nova_editor or on PATH.", "No se encontró {0}. Colócalo junto a nova_editor o en una carpeta de PATH.", "Não foi possível encontrar {0}. Coloque-o ao lado de nova_editor ou em uma pasta do PATH.", "Impossible de trouver {0}. Placez-le à côté de nova_editor ou dans un dossier du PATH.", "{0} wurde nicht gefunden. Legen Sie die Datei neben nova_editor oder in einen Ordner im PATH.", "找不到 {0}。请将其与 nova_editor 放在同一目录，或将其所在目录添加到 PATH。", "{0} が見つかりません。nova_editor と同じフォルダーに配置するか、配置先を PATH に追加してください。"),
    UnknownGraphInput => ("Unknown input {0}", "Entrada desconocida {0}", "Entrada desconhecida {0}", "Entrée inconnue {0}", "Unbekannter Eingang {0}", "未知输入 {0}", "不明な入力 {0}"),
    UnknownGraphOutput => ("Unknown output {0}", "Salida desconocida {0}", "Saída desconhecida {0}", "Sortie inconnue {0}", "Unbekannter Ausgang {0}", "未知输出 {0}", "不明な出力 {0}"),
    UnsupportedGraphVersion => ("Unsupported graph version {0}", "Versión de grafo no compatible: {0}", "Versão do grafo incompatível: {0}", "Version du graphe non prise en charge : {0}", "Nicht unterstützte Graphversion: {0}", "不支持节点图版本 {0}", "未対応のグラフバージョン {0}"),
    UnsupportedProjectVersion => ("Unsupported project version {0}; expected {1}.", "Versión de proyecto no compatible: {0}; se esperaba la {1}.", "Versão do projeto incompatível: {0}; esperava-se a versão {1}.", "Version de projet non prise en charge : {0} ; version {1} attendue.", "Nicht unterstützte Projektversion {0}; erwartet wird {1}.", "不支持项目版本 {0}; 需要版本 {1}。", "プロジェクトのバージョン {0} は未対応です; バージョン {1} が必要です。"),
    WriteAdjacentSnapshotFailed => ("Could not write the Play snapshot beside the scene in {0}: {1}. Relative scripts and textures require a writable scene directory when Play cannot reuse the saved file.", "No se pudo guardar la copia de reproducción junto a la escena en {0}: {1}. Los scripts y texturas con rutas relativas requieren permiso de escritura en la carpeta de la escena cuando no se puede reutilizar el archivo guardado.", "Não foi possível gravar a cópia de execução ao lado da cena em {0}: {1}. Scripts e texturas com caminhos relativos exigem permissão de gravação na pasta da cena quando o arquivo salvo não pode ser reutilizado.", "Impossible d’enregistrer la copie de lecture à côté de la scène dans {0} : {1}. Les scripts et textures à chemin relatif nécessitent un dossier de scène accessible en écriture si le fichier enregistré ne peut pas être réutilisé.", "Die Wiedergabekopie konnte nicht neben der Szene in {0} gespeichert werden: {1}. Skripte und Texturen mit relativen Pfaden benötigen einen beschreibbaren Szenenordner, wenn die gespeicherte Datei nicht wiederverwendet werden kann.", "无法在 {0} 中的场景文件旁写入运行快照: {1}。运行时若无法复用已保存的文件，使用相对路径的脚本和纹理需要可写的场景目录。", "{0} のシーンファイルと同じ場所に再生用スナップショットを書き込めませんでした: {1}。保存済みのファイルを再利用できない場合、相対パスで指定されたスクリプトやテクスチャを使うには、シーンディレクトリに書き込み権限が必要です。"),
    WriteExportManifestFailed => ("Could not write a temporary export manifest: {0}", "No se pudo escribir un manifiesto temporal para la exportación: {0}", "Não foi possível gravar um manifesto temporário para exportação: {0}", "Impossible d’écrire un manifeste d’exportation temporaire : {0}", "Ein temporäres Exportmanifest konnte nicht geschrieben werden: {0}", "无法写入临时导出清单: {0}", "エクスポート用の一時マニフェストを書き込めませんでした: {0}"),
    WritePlaySnapshotFailed => ("Could not write the temporary Play snapshot: {0}", "No se pudo escribir la copia temporal de reproducción: {0}", "Não foi possível gravar a cópia temporária de execução: {0}", "Impossible d’écrire la copie de lecture temporaire : {0}", "Die temporäre Wiedergabekopie konnte nicht geschrieben werden: {0}", "无法写入临时运行快照: {0}", "再生用の一時スナップショットを書き込めませんでした: {0}"),
    PlaybackStopped => ("Stopped scene playback", "Reproducción de la escena detenida", "Execução da cena interrompida", "Lecture de la scène arrêtée", "Szenenwiedergabe gestoppt", "已停止运行场景", "シーンの再生を停止しました"),
    PlaybackEnded => ("Scene playback ended", "Finalizó la reproducción de la escena", "Execução da cena concluída", "Lecture de la scène terminée", "Szenenwiedergabe beendet", "场景运行已结束", "シーンの再生が終了しました"),
    UntitledScene => ("Untitled", "Sin título", "Sem título", "Sans titre", "Unbenannt", "未命名", "無題"),
    PortQuantity => ("qty", "cant.", "qtd.", "qté", "Anz.", "数量", "個数"),
    PortAmount => ("amount", "cantidad", "quantidade", "quantité", "Menge", "数值", "量"),
    PortSlot => ("slot", "ranura", "slot", "emplacement", "Speicherplatz", "槽位", "スロット"),
    TargetUser => ("User", "Usuario", "Usuário", "Utilisateur", "Anwender", "使用者", "使用者"),
    TargetOneAlly => ("One ally", "Un aliado", "Um aliado", "Un allié", "Ein Verbündeter", "单个友方", "味方単体"),
    TargetAllAllies => ("All allies", "Todos los aliados", "Todos os aliados", "Tous les alliés", "Alle Verbündeten", "全体友方", "味方全体"),
    TargetOneEnemy => ("One enemy", "Un enemigo", "Um inimigo", "Un ennemi", "Ein Gegner", "单个敌方", "敵単体"),
    TargetAllEnemies => ("All enemies", "Todos los enemigos", "Todos os inimigos", "Tous les ennemis", "Alle Gegner", "全体敌方", "敵全体"),
    TilemapSaveOverScene => ("Cannot save tilemap: {0} is the active scene file", "No se puede guardar el mapa de teselas: {0} es el archivo de la escena activa", "Não é possível salvar o mapa de tiles: {0} é o arquivo da cena ativa", "Impossible d’enregistrer la carte de tuiles : {0} est le fichier de la scène active", "Die Kachelkarte kann nicht gespeichert werden: {0} ist die Datei der aktiven Szene", "无法保存瓦片地图: {0} 是当前场景文件", "タイルマップを保存できません: {0} は現在のシーンファイルです"),
    DatabaseSaveOverScene => ("Cannot save RPG database: {0} is the active scene file", "No se puede guardar la base de datos RPG: {0} es el archivo de la escena activa", "Não é possível salvar o banco de dados de RPG: {0} é o arquivo da cena ativa", "Impossible d’enregistrer la base de données RPG : {0} est le fichier de la scène active", "Die RPG-Datenbank kann nicht gespeichert werden: {0} ist die Datei der aktiven Szene", "无法保存 RPG 数据库: {0} 是当前场景文件", "RPG データベースを保存できません: {0} は現在のシーンファイルです"),
    SavedFile => ("Saved {0}", "Guardado: {0}", "Salvo: {0}", "Fichier enregistré : {0}", "Gespeichert: {0}", "已保存 {0}", "{0} を保存しました"),
    OpenedFile => ("Opened {0}", "Abierto: {0}", "Aberto: {0}", "Fichier ouvert : {0}", "Geöffnet: {0}", "已打开 {0}", "{0} を開きました"),
    EditorStarted => ("NOVA Editor started", "Se inició NOVA Editor", "NOVA Editor iniciado", "NOVA Editor a démarré", "NOVA Editor gestartet", "NOVA Editor 已启动", "NOVA Editor を起動しました"),
    DefaultActorName => ("Actor {0}", "Personaje {0}", "Personagem {0}", "Personnage {0}", "Charakter {0}", "角色 {0}", "キャラクター {0}"),
    DefaultClassName => ("Class {0}", "Clase {0}", "Classe {0}", "Classe {0}", "Klasse {0}", "职业 {0}", "職業 {0}"),
    DefaultSkillName => ("Skill {0}", "Habilidad {0}", "Habilidade {0}", "Compétence {0}", "Fähigkeit {0}", "技能 {0}", "スキル {0}"),
    DefaultItemName => ("Item {0}", "Objeto {0}", "Item {0}", "Objet {0}", "Gegenstand {0}", "道具 {0}", "アイテム {0}"),
    DefaultEnemyName => ("Enemy {0}", "Enemigo {0}", "Inimigo {0}", "Ennemi {0}", "Gegner {0}", "敌人 {0}", "敵 {0}"),
    DefaultQuestName => ("Quest {0}", "Misión {0}", "Missão {0}", "Quête {0}", "Auftrag {0}", "任务 {0}", "クエスト {0}"),
    DefaultSwitchName => ("Switch {0}", "Interruptor {0}", "Interruptor {0}", "Interrupteur {0}", "Schalter {0}", "开关 {0}", "スイッチ {0}"),
    DefaultVariableName => ("Variable {0}", "Variable {0}", "Variável {0}", "Variable {0}", "Variable {0}", "变量 {0}", "変数 {0}"),
    DefaultDialogueName => ("Dialogue {0}", "Diálogo {0}", "Diálogo {0}", "Dialogue {0}", "Dialog {0}", "对话 {0}", "会話 {0}"),
    DefaultLogMessage => ("Hello from NOVA", "Hola desde NOVA", "Olá da NOVA", "Bonjour de NOVA", "Hallo von NOVA", "来自 NOVA 的问候", "NOVA からこんにちは"),
    DefaultDialogueText => ("Hello!", "¡Hola!", "Olá!", "Bonjour !", "Hallo!", "你好！", "こんにちは！"),
    DefaultChoiceText => ("OK", "Aceptar", "Confirmar", "D’accord", "OK", "确定", "OK"),
    BundledSampleFallback => ("Could not open {0}: {1}; using the bundled sample", "No se pudo abrir {0}: {1}; se usará el ejemplo incluido", "Não foi possível abrir {0}: {1}; usando o exemplo incluído", "Impossible d’ouvrir {0} : {1} ; l’exemple fourni sera utilisé", "{0} konnte nicht geöffnet werden: {1}; das mitgelieferte Beispiel wird verwendet", "无法打开 {0}: {1}; 将使用内置示例", "{0} を開けませんでした: {1}; 同梱のサンプルを使用します"),
    LoadViewportAssetsFailed => ("Could not load viewport assets: {0}", "No se pudieron cargar los recursos de la vista de escena: {0}", "Não foi possível carregar os recursos da vista da cena: {0}", "Impossible de charger les ressources de la vue de la scène : {0}", "Die Ressourcen der Szenenansicht konnten nicht geladen werden: {0}", "无法加载视口资源: {0}", "シーンビューのアセットを読み込めませんでした: {0}"),
    PreviewAssetFailed => ("Could not preview {0}: {1}", "No se pudo previsualizar {0}: {1}", "Não foi possível visualizar {0}: {1}", "Impossible d’afficher un aperçu de {0} : {1}", "Die Vorschau für {0} konnte nicht angezeigt werden: {1}", "无法预览 {0}: {1}", "{0} をプレビューできませんでした: {1}"),
    LoadLayoutFailed => ("Could not load editor layout at {0}: {1}", "No se pudo cargar el diseño del editor desde {0}: {1}", "Não foi possível carregar o layout do editor de {0}: {1}", "Impossible de charger la disposition de l’éditeur depuis {0} : {1}", "Das Editorlayout konnte nicht aus {0} geladen werden: {1}", "无法加载 {0} 中的编辑器布局: {1}", "{0} からエディターのレイアウトを読み込めませんでした: {1}"),
    SaveLayoutFailed => ("Could not save editor layout at {0}: {1}", "No se pudo guardar el diseño del editor en {0}: {1}", "Não foi possível salvar o layout do editor em {0}: {1}", "Impossible d’enregistrer la disposition de l’éditeur dans {0} : {1}", "Das Editorlayout konnte nicht in {0} gespeichert werden: {1}", "无法将编辑器布局保存到 {0}: {1}", "エディターのレイアウトを {0} に保存できませんでした: {1}"),
    LoadRecentProjectsFailed => ("Could not load recent projects at {0}: {1}", "No se pudieron cargar los proyectos recientes desde {0}: {1}", "Não foi possível carregar os projetos recentes de {0}: {1}", "Impossible de charger les projets récents depuis {0} : {1}", "Zuletzt verwendete Projekte konnten nicht aus {0} geladen werden: {1}", "无法加载 {0} 中的最近项目: {1}", "{0} から最近のプロジェクトを読み込めませんでした: {1}"),
    LoadPreferencesFailed => ("Could not load editor preferences at {0}: {1}", "No se pudieron cargar las preferencias del editor desde {0}: {1}", "Não foi possível carregar as preferências do editor de {0}: {1}", "Impossible de charger les préférences de l’éditeur depuis {0} : {1}", "Die Editoreinstellungen konnten nicht aus {0} geladen werden: {1}", "无法加载 {0} 中的编辑器设置: {1}", "{0} からエディターの設定を読み込めませんでした: {1}"),
    SavePreferencesFailed => ("Could not save editor preferences at {0}: {1}", "No se pudieron guardar las preferencias del editor en {0}: {1}", "Não foi possível salvar as preferências do editor em {0}: {1}", "Impossible d’enregistrer les préférences de l’éditeur dans {0} : {1}", "Die Editoreinstellungen konnten nicht in {0} gespeichert werden: {1}", "无法将编辑器设置保存到 {0}: {1}", "エディターの設定を {0} に保存できませんでした: {1}"),
    CharacterStudio => ("Character Studio", "Estudio de personajes", "Estúdio de personagens", "Studio de personnages", "Charakterstudio", "角色工作室", "キャラクタースタジオ"),
    CharacterStudioHelp => ("Create a reusable template. Placed characters inherit its sprite and functions.", "Crea una plantilla reutilizable. Los personajes colocados heredan su sprite y sus funciones.", "Crie um modelo reutilizável. Os personagens posicionados herdam seu sprite e suas funções.", "Créez un modèle réutilisable. Les personnages placés héritent de son sprite et de ses fonctions.", "Erstelle eine wiederverwendbare Vorlage. Platzierte Charaktere übernehmen ihr Sprite und ihre Funktionen.", "创建可复用的模板。放置角色时会继承模板的精灵和功能。", "再利用可能なテンプレートを作成します。配置したキャラクターはテンプレートのスプライトと機能を引き継ぎます。"),
    NoCharacters => ("No templates yet", "Aún no hay plantillas", "Nenhum modelo ainda", "Aucun modèle pour le moment", "Noch keine Vorlagen", "尚无模板", "テンプレートがありません"),
    NewCharacter => ("New Character", "Nuevo personaje", "Novo personagem", "Nouveau personnage", "Neuer Charakter", "新建角色", "キャラクターを新規作成"),
    SpritePreview => ("Sprite preview", "Vista previa del sprite", "Prévia do sprite", "Aperçu du sprite", "Sprite-Vorschau", "精灵预览", "スプライトのプレビュー"),
    NoSpriteImage => ("No sprite image", "Sin imagen de sprite", "Sem imagem de sprite", "Aucune image de sprite", "Kein Sprite-Bild", "没有精灵图像", "スプライト画像がありません"),
    UseSpritePng => ("Set Sprite PNG", "Asignar PNG al sprite", "Definir PNG do sprite", "Définir le PNG du sprite", "Sprite-PNG festlegen", "设置精灵 PNG", "スプライトの PNG を設定"),
    CharacterFunctions => ("Custom functions", "Funciones personalizadas", "Funções personalizadas", "Fonctions personnalisées", "Eigene Funktionen", "自定义功能", "カスタム機能"),
    CharacterFunctionsHelp => ("Attach a Rhai or Visual Script file from the scene folder.", "Vincula un archivo Rhai o Visual Script de la carpeta de la escena.", "Vincule um arquivo Rhai ou Visual Script da pasta da cena.", "Joignez un fichier Rhai ou Visual Script du dossier de la scène.", "Verknüpfe eine Rhai- oder Visual-Script-Datei aus dem Szenenordner.", "从场景文件夹中绑定 Rhai 或可视化脚本文件。", "シーンフォルダーにある Rhai またはビジュアルスクリプトのファイルを割り当てます。"),
    AttachFunction => ("Attach script", "Vincular script", "Vincular script", "Joindre un script", "Skript verknüpfen", "绑定脚本", "スクリプトを割り当て"),
    EditFunction => ("Edit script", "Editar script", "Editar script", "Modifier le script", "Skript bearbeiten", "编辑脚本", "スクリプトを編集"),
    NewRhaiFunction => ("New Rhai script", "Nuevo script Rhai", "Novo script Rhai", "Nouveau script Rhai", "Neues Rhai-Skript", "新建 Rhai 脚本", "Rhai スクリプトを新規作成"),
    CharacterPlacement => ("Placement", "Colocación", "Posicionamento", "Placement", "Platzierung", "放置", "配置"),
    SceneOrigin => ("Scene origin", "Origen de la escena", "Origem da cena", "Origine de la scène", "Szenenursprung", "场景原点", "シーンの原点"),
    PlaceCharacter => ("Place Character", "Colocar personaje", "Posicionar personagem", "Placer le personnage", "Charakter platzieren", "放置角色", "キャラクターを配置"),
    CharacterEditFailed => ("Could not update the character: {0}", "No se pudo actualizar el personaje: {0}", "Não foi possível atualizar o personagem: {0}", "Impossible de mettre à jour le personnage : {0}", "Der Charakter konnte nicht aktualisiert werden: {0}", "无法更新角色: {0}", "キャラクターを更新できませんでした: {0}"),
    StageStudio => ("Stage / Scenario", "Escenario", "Cenário", "Décor", "Spielschauplatz", "舞台 / 场景布置", "ステージ / シナリオ"),
    StageStudioHelp => ("Each scene has its own stage. Open another scene to switch stages.", "Cada escena tiene su propio escenario. Abre otra escena para cambiar de escenario.", "Cada cena tem seu próprio cenário. Abra outra cena para trocar de cenário.", "Chaque scène a son propre décor. Ouvrez une autre scène pour changer de décor.", "Jede Szene hat ihren eigenen Schauplatz. Öffne zum Wechseln eine andere Szene.", "每个场景都有自己的舞台。打开其他场景即可切换舞台。", "シーンごとにステージがあります。ステージを切り替えるには別のシーンを開いてください。"),
    CreateStage => ("Create Stage", "Crear escenario", "Criar cenário", "Créer un décor", "Schauplatz erstellen", "创建舞台", "ステージを作成"),
    PreviewStage => ("Fit Stage in View", "Encuadrar escenario", "Enquadrar cenário", "Cadrer le décor", "Schauplatz einpassen", "显示完整舞台", "ステージ全体を表示"),
    SwitchStage => ("Open Another Stage…", "Abrir otro escenario…", "Abrir outro cenário…", "Ouvrir un autre décor…", "Anderen Schauplatz öffnen…", "打开其他舞台…", "別のステージを開く…"),
    StageBackground => ("Stage background", "Fondo del escenario", "Fundo do cenário", "Arrière-plan du décor", "Schauplatz-Hintergrund", "舞台背景", "ステージの背景"),
    UseStagePng => ("Set Background PNG", "Asignar PNG de fondo", "Definir PNG de fundo", "Définir le PNG d’arrière-plan", "Hintergrund-PNG festlegen", "设置背景 PNG", "背景の PNG を設定"),
    StageSpawnPoints => ("Spawn points", "Puntos de aparición", "Pontos de surgimento", "Points d’apparition", "Spawnpunkte", "生成点", "スポーン地点"),
    StageSpawnHelp => ("Coordinates are relative to the stage center.", "Las coordenadas son relativas al centro del escenario.", "As coordenadas são relativas ao centro do cenário.", "Les coordonnées sont relatives au centre du décor.", "Die Koordinaten beziehen sich auf die Mitte des Schauplatzes.", "坐标相对于舞台中心。", "座標はステージの中心からの相対位置です。"),
    AddSpawnPoint => ("Add spawn point", "Añadir punto de aparición", "Adicionar ponto de surgimento", "Ajouter un point d’apparition", "Spawnpunkt hinzufügen", "添加生成点", "スポーン地点を追加"),
    StageEditFailed => ("Could not update the stage: {0}", "No se pudo actualizar el escenario: {0}", "Não foi possível atualizar o cenário: {0}", "Impossible de mettre à jour le décor : {0}", "Der Schauplatz konnte nicht aktualisiert werden: {0}", "无法更新舞台: {0}", "ステージを更新できませんでした: {0}"),
    PngRequired => ("Choose a PNG image.", "Elige una imagen PNG.", "Escolha uma imagem PNG.", "Choisissez une image PNG.", "Wähle ein PNG-Bild.", "请选择 PNG 图像。", "PNG 画像を選択してください。"),
    EnvironmentWorkspace => ("Environment & Workspace", "Entorno y espacio de trabajo", "Ambiente e espaço de trabalho", "Environnement et espace de travail", "Umgebung und Arbeitsbereich", "环境和工作区", "環境とワークスペース"),
    EnvironmentHelp => ("Choose a preset or adjust its colors and light. Changes appear in the viewport.", "Elige un ajuste preestablecido o modifica sus colores y luz. Los cambios se ven en el visor.", "Escolha uma predefinição ou ajuste suas cores e luz. As mudanças aparecem na janela de visualização.", "Choisissez un préréglage ou ajustez ses couleurs et sa lumière. Les changements s’affichent dans la vue.", "Wähle eine Voreinstellung oder passe Farben und Licht an. Änderungen erscheinen im Ansichtsfenster.", "选择预设，或调整颜色和光照。更改会显示在视口中。", "プリセットを選ぶか、色と照明を調整します。変更はシーンビューに反映されます。"),
    Atmosphere => ("Atmosphere", "Atmósfera", "Atmosfera", "Atmosphère", "Atmosphäre", "环境氛围", "雰囲気"),
    AtmosphereDefault => ("Default", "Predeterminada", "Padrão", "Par défaut", "Standard", "默认", "既定"),
    AtmosphereDay => ("Day", "Día", "Dia", "Jour", "Tag", "白天", "昼"),
    AtmosphereDusk => ("Dusk", "Atardecer", "Anoitecer", "Crépuscule", "Abenddämmerung", "黄昏", "夕暮れ"),
    AtmosphereNight => ("Night", "Noche", "Noite", "Nuit", "Nacht", "夜晚", "夜"),
    AtmosphereFog => ("Fog", "Niebla", "Neblina", "Brouillard", "Nebel", "雾", "霧"),
    AtmosphereRain => ("Rain", "Lluvia", "Chuva", "Pluie", "Regen", "雨", "雨"),
    BackgroundColor => ("Background color", "Color de fondo", "Cor de fundo", "Couleur d’arrière-plan", "Hintergrundfarbe", "背景颜色", "背景色"),
    AmbientTint => ("Ambient tint", "Tinte ambiental", "Tonalidade ambiente", "Teinte ambiante", "Umgebungsfarbton", "环境色调", "環境光の色合い"),
    LightLevel => ("Light level", "Nivel de luz", "Nível de luz", "Niveau d’éclairage", "Lichtstärke", "光照强度", "明るさ"),
    ResetAtmosphere => ("Reset to preset values", "Restablecer los valores preestablecidos", "Restaurar valores predefinidos", "Rétablir les valeurs préréglées", "Voreingestellte Werte wiederherstellen", "重置为预设值", "プリセット値に戻す"),
    EnvironmentEditFailed => ("Could not update the environment: {0}", "No se pudo actualizar el entorno: {0}", "Não foi possível atualizar o ambiente: {0}", "Impossible de mettre à jour l’environnement : {0}", "Die Umgebung konnte nicht aktualisiert werden: {0}", "无法更新环境: {0}", "環境を更新できませんでした: {0}"),
    Workspace => ("Workspace", "Espacio de trabajo", "Espaço de trabalho", "Espace de travail", "Arbeitsbereich", "工作区", "ワークスペース"),
    WorkspaceHelp => ("Drag panel tabs to rearrange the workspace. Editor settings do not affect your game.", "Arrastra las pestañas para reorganizar el espacio de trabajo. Los ajustes del editor no afectan al juego.", "Arraste as abas dos painéis para reorganizar o espaço de trabalho. As configurações do editor não afetam o jogo.", "Glissez les onglets pour réorganiser l’espace de travail. Les réglages de l’éditeur n’affectent pas votre jeu.", "Ziehe die Panel-Tabs, um den Arbeitsbereich neu anzuordnen. Die Editoreinstellungen wirken sich nicht auf dein Spiel aus.", "拖动面板标签页以重新排列工作区。编辑器设置不会影响游戏。", "パネルのタブをドラッグしてワークスペースを並べ替えます。エディターの設定はゲームには影響しません。"),
    EditorTheme => ("Editor theme", "Tema del editor", "Tema do editor", "Thème de l’éditeur", "Editor-Design", "编辑器主题", "エディターのテーマ"),
    ThemeSystem => ("System", "Sistema", "Sistema", "Système", "System", "跟随系统", "システムに合わせる"),
    ThemeDark => ("Dark", "Oscuro", "Escuro", "Sombre", "Dunkel", "深色", "ダーク"),
    ThemeLight => ("Light", "Claro", "Claro", "Clair", "Hell", "浅色", "ライト"),
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum EditorTheme {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Deserialize, Serialize)]
struct PreferencesData {
    locale: Locale,
    #[serde(default)]
    theme: EditorTheme,
}

#[derive(Deserialize, Serialize)]
enum SavedPreferences {
    V1(PreferencesData),
}

#[derive(Default, Resource)]
pub struct EditorPreferences {
    locale: Locale,
    theme: EditorTheme,
    path: Option<PathBuf>,
}

impl EditorPreferences {
    pub fn load(warn: impl FnOnce(UiMessage)) -> Self {
        config_dir().map_or_else(Self::default, |dir| {
            Self::load_from(&dir.join("preferences.ron"), warn)
        })
    }

    pub fn load_from(path: &Path, warn: impl FnOnce(UiMessage)) -> Self {
        let (locale, theme) = match fs::read_to_string(path)
            .and_then(|text| ron::from_str(&text).map_err(io::Error::other))
        {
            Ok(SavedPreferences::V1(data)) => (data.locale, data.theme),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Default::default(),
            Err(error) => {
                warn(UiMessage::new(
                    TextKey::LoadPreferencesFailed,
                    [path.display().to_string(), error.to_string()],
                ));
                Default::default()
            }
        };
        Self {
            locale,
            theme,
            path: Some(path.to_owned()),
        }
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let text = ron::ser::to_string(&SavedPreferences::V1(PreferencesData {
            locale: self.locale,
            theme: self.theme,
        }))
        .map_err(io::Error::other)?;
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(text.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path).map_err(|error| error.error)?;
        Ok(())
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    pub fn set_locale(&mut self, locale: Locale, warn: impl FnOnce(UiMessage)) {
        self.locale = locale;
        self.save(warn);
    }

    pub fn theme(&self) -> EditorTheme {
        self.theme
    }

    pub fn set_theme(&mut self, theme: EditorTheme, warn: impl FnOnce(UiMessage)) {
        self.theme = theme;
        self.save(warn);
    }

    fn save(&self, warn: impl FnOnce(UiMessage)) {
        if let Some(path) = &self.path {
            if let Err(error) = self.save_to(path) {
                warn(UiMessage::new(
                    TextKey::SavePreferencesFailed,
                    [path.display().to_string(), error.to_string()],
                ));
            }
        }
    }

    pub fn t(&self, key: TextKey) -> &'static str {
        tr(self.locale, key)
    }
}

#[doc(hidden)]
pub fn config_dir() -> Option<PathBuf> {
    let directory = if cfg!(windows) {
        env::var_os("APPDATA").map(PathBuf::from)
    } else {
        env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    }?;
    Some(directory.join("nova-editor"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn older_preferences_keep_locale_and_default_to_the_system_theme() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("preferences.ron");
        fs::write(&path, "V1((locale:Es))").unwrap();
        let mut preferences = EditorPreferences::load_from(&path, |message| panic!("{message}"));
        assert_eq!(preferences.locale(), Locale::Es);
        assert_eq!(preferences.theme(), EditorTheme::System);
        preferences.set_theme(EditorTheme::Light, |message| panic!("{message}"));
        let restored = EditorPreferences::load_from(&path, |message| panic!("{message}"));
        assert_eq!(restored.locale(), Locale::Es);
        assert_eq!(restored.theme(), EditorTheme::Light);
    }
    use std::collections::HashSet;

    #[test]
    fn every_locale_translates_every_key() {
        for locale in Locale::ALL {
            for &key in TextKey::ALL {
                assert!(
                    lookup(locale, key).is_some_and(|text| !text.trim().is_empty()),
                    "missing translation for {locale:?}/{key:?}"
                );
            }
        }
    }

    #[test]
    fn message_placeholders_match_across_locales() {
        fn placeholders(template: &str) -> Vec<usize> {
            let mut slots = template
                .match_indices('{')
                .map(|(start, _)| {
                    template[start + 1..]
                        .split_once('}')
                        .unwrap()
                        .0
                        .parse::<usize>()
                        .unwrap()
                })
                .collect::<Vec<_>>();
            slots.sort_unstable();
            slots
        }

        for &key in TextKey::ALL {
            let expected = placeholders(tr(Locale::En, key));
            for locale in Locale::ALL {
                assert_eq!(
                    placeholders(tr(locale, key)),
                    expected,
                    "mismatched placeholders for {locale:?}/{key:?}"
                );
            }
        }
    }

    #[test]
    fn contextual_messages_retranslate_without_changing_arguments() {
        let message = UiMessage::new(
            TextKey::CouldNotOpenPath,
            ["scenes/{0}.ron".into(), "file not found".into()],
        )
        .with_context(TextKey::ExportDesktop);
        assert_eq!(
            message.render(Locale::Es),
            "Exportar paquete de escritorio: No se pudo abrir scenes/{0}.ron: file not found"
        );
        assert_eq!(
            message.render(Locale::De),
            "Desktop-Paket exportieren: scenes/{0}.ron konnte nicht geöffnet werden: file not found"
        );
        assert_eq!(
            message.render(Locale::Zh),
            "导出桌面应用包: 无法打开 scenes/{0}.ron: file not found"
        );
        assert_eq!(
            message.render(Locale::Ja),
            "デスクトップ用パッケージをエクスポート: scenes/{0}.ron を開けませんでした: file not found"
        );
    }

    #[test]
    fn locale_codes_and_native_names_are_unique() {
        assert_eq!(
            Locale::ALL
                .iter()
                .map(Locale::code)
                .collect::<HashSet<_>>()
                .len(),
            Locale::ALL.len()
        );
        assert_eq!(
            Locale::ALL
                .iter()
                .map(Locale::native_name)
                .collect::<HashSet<_>>()
                .len(),
            Locale::ALL.len()
        );
        assert_eq!(
            (Locale::Zh.code(), Locale::Zh.native_name()),
            ("zh", "简体中文")
        );
        assert_eq!(
            (Locale::Ja.code(), Locale::Ja.native_name()),
            ("ja", "日本語")
        );
    }

    #[test]
    fn every_locale_round_trips_and_is_saved_immediately() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nova-editor").join("preferences.ron");
        let mut preferences = EditorPreferences::load_from(&path, |_| ());
        for locale in Locale::ALL {
            preferences.set_locale(locale, |_| ());
            let loaded = EditorPreferences::load_from(&path, |_| ());
            assert_eq!(loaded.locale(), locale);
            assert_eq!(
                loaded.t(TextKey::MenuLanguage),
                tr(locale, TextKey::MenuLanguage)
            );
        }
    }

    #[test]
    fn missing_or_corrupt_preferences_default_to_english() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("preferences.ron");
        assert_eq!(
            EditorPreferences::load_from(&path, |_| ()).locale(),
            Locale::En
        );
        fs::write(&path, "V1(locale: Broken)").unwrap();
        let mut preferences = EditorPreferences::load_from(&path, |_| ());
        assert_eq!(preferences.locale(), Locale::En);
        preferences.set_locale(Locale::De, |_| ());
        assert_eq!(
            EditorPreferences::load_from(&path, |_| ()).locale(),
            Locale::De
        );
    }
}
