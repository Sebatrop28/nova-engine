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
}

impl Locale {
    pub const ALL: [Self; 5] = [Self::En, Self::Es, Self::Pt, Self::Fr, Self::De];

    pub fn code(&self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Es => "es",
            Self::Pt => "pt",
            Self::Fr => "fr",
            Self::De => "de",
        }
    }

    pub fn native_name(&self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Es => "Español",
            Self::Pt => "Português",
            Self::Fr => "Français",
            Self::De => "Deutsch",
        }
    }
}

macro_rules! catalog {
    ($($key:ident => ($en:literal, $es:literal, $pt:literal, $fr:literal, $de:literal $(,)?)),+ $(,)?) => {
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
    // English, Spanish, Portuguese, French, German.
    MenuFile => ("File", "Archivo", "Arquivo", "Fichier", "Datei"),
    MenuEdit => ("Edit", "Editar", "Editar", "Édition", "Bearbeiten"),
    MenuView => ("View", "Vista", "Exibir", "Affichage", "Ansicht"),
    MenuLanguage => ("Language", "Idioma", "Idioma", "Langue", "Sprache"),
    MenuProjectManager => ("Project Manager…", "Gestor de proyectos…", "Gerenciador de projetos…", "Gestionnaire de projets…", "Projektverwaltung…"),
    MenuNewProject => ("New Project…", "Nuevo proyecto…", "Novo projeto…", "Nouveau projet…", "Neues Projekt…"),
    MenuOpenProject => ("Open Project…", "Abrir proyecto…", "Abrir projeto…", "Ouvrir un projet…", "Projekt öffnen…"),
    New => ("New", "Nuevo", "Novo", "Nouveau", "Neu"),
    OpenDialog => ("Open…", "Abrir…", "Abrir…", "Ouvrir…", "Öffnen…"),
    Open => ("Open", "Abrir", "Abrir", "Ouvrir", "Öffnen"),
    Save => ("Save", "Guardar", "Salvar", "Enregistrer", "Speichern"),
    SaveAs => ("Save As…", "Guardar como…", "Salvar como…", "Enregistrer sous…", "Speichern unter…"),
    Quit => ("Quit", "Salir", "Sair", "Quitter", "Beenden"),
    Undo => ("Undo", "Deshacer", "Desfazer", "Annuler", "Rückgängig"),
    Redo => ("Redo", "Rehacer", "Refazer", "Rétablir", "Wiederholen"),
    ResetLayout => ("Reset Layout", "Restablecer diseño", "Redefinir layout", "Réinitialiser la disposition", "Layout zurücksetzen"),
    Hierarchy => ("Hierarchy", "Jerarquía", "Hierarquia", "Hiérarchie", "Hierarchie"),
    Inspector => ("Inspector", "Inspector", "Inspetor", "Inspecteur", "Inspektor"),
    Viewport => ("Scene Viewport", "Vista de escena", "Vista da cena", "Vue de la scène", "Szenenansicht"),
    DisplayPreview => ("Display Preview", "Visualización", "Prévia de tela", "Aperçu d’écran", "Bildschirmvorschau"),
    DisplayDesktop169 => ("Desktop · 16:9", "Computadora · 16:9", "Computador · 16:9", "Ordinateur · 16:9", "Desktop · 16:9"),
    DisplayDesktop1610 => ("Desktop · 16:10", "Computadora · 16:10", "Computador · 16:10", "Ordinateur · 16:10", "Desktop · 16:10"),
    DisplayDesktop43 => ("Desktop · 4:3", "Computadora · 4:3", "Computador · 4:3", "Ordinateur · 4:3", "Desktop · 4:3"),
    DisplayPhone169 => ("Phone · 16:9", "Celular · 16:9", "Celular · 16:9", "Téléphone · 16:9", "Smartphone · 16:9"),
    DisplayPhone1959 => ("Phone · 19.5:9", "Celular · 19,5:9", "Celular · 19,5:9", "Téléphone · 19,5:9", "Smartphone · 19,5:9"),
    DisplayTablet => ("Tablet · 4:3", "Tableta · 4:3", "Tablet · 4:3", "Tablette · 4:3", "Tablet · 4:3"),
    DisplayCustom => ("Project resolution", "Resolución del proyecto", "Resolução do projeto", "Résolution du projet", "Projektauflösung"),
    DisplayLandscape => ("Landscape", "Horizontal", "Horizontal", "Paysage", "Querformat"),
    DisplayPortrait => ("Portrait", "Vertical", "Vertical", "Portrait", "Hochformat"),
    DisplaySafeArea => ("Safe area", "Área segura", "Área segura", "Zone sûre", "Sicherer Bereich"),
    DisplaySafeAreaHelp => ("Approximate 5% margin on each side, not a device-specific inset.", "Margen aproximado del 5 % en cada lado; no corresponde a un dispositivo concreto.", "Margem aproximada de 5% em cada lado; não representa um dispositivo específico.", "Marge indicative de 5 % de chaque côté, non spécifique à un appareil.", "Ungefähr 5 % Rand auf jeder Seite; nicht gerätespezifisch."),
    DisplayApplyProject => ("Use for project", "Usar en el proyecto", "Usar no projeto", "Appliquer au projet", "Für Projekt übernehmen"),
    DisplayProjectApplied => ("Project display saved", "Pantalla del proyecto guardada", "Tela do projeto salva", "Affichage du projet enregistré", "Projektanzeige gespeichert"),
    DisplayNeedsProject => ("Open a project to save display settings.", "Abre un proyecto para guardar los ajustes de pantalla.", "Abra um projeto para salvar os ajustes de tela.", "Ouvrez un projet pour enregistrer les paramètres d’affichage.", "Öffne ein Projekt, um die Anzeigeeinstellungen zu speichern."),
    Console => ("Console", "Consola", "Console", "Console", "Konsole"),
    AssetBrowser => ("Asset Browser", "Explorador de recursos", "Navegador de recursos", "Explorateur de ressources", "Ressourcenbrowser"),
    VisualScript => ("Visual Script", "Script visual", "Script visual", "Script visuel", "Visuelles Skript"),
    UnsavedScene => ("Unsaved scene", "Escena sin guardar", "Cena não salva", "Scène non enregistrée", "Ungespeicherte Szene"),
    Dismiss => ("Dismiss", "Ocultar", "Dispensar", "Masquer", "Ausblenden"),
    Cancel => ("Cancel", "Cancelar", "Cancelar", "Annuler", "Abbrechen"),
    Browse => ("Browse…", "Examinar…", "Procurar…", "Parcourir…", "Durchsuchen…"),
    Discard => ("Discard", "Descartar", "Descartar", "Ignorer", "Verwerfen"),
    Overwrite => ("Overwrite", "Sobrescribir", "Sobrescrever", "Écraser", "Überschreiben"),
    DiscardAndOpen => ("Discard and Open", "Descartar y abrir", "Descartar e abrir", "Ignorer et ouvrir", "Verwerfen und öffnen"),
    DiscardAndCreate => ("Discard and Create", "Descartar y crear", "Descartar e criar", "Ignorer et créer", "Verwerfen und erstellen"),
    QuitEditor => ("Quit NOVA Editor?", "¿Salir de NOVA Editor?", "Sair do NOVA Editor?", "Quitter NOVA Editor ?", "NOVA Editor beenden?"),
    ApplyPanelDraftsBeforeQuit => ("Cancel and apply your Mechanics or 3D Levels drafts before saving and quitting.", "Cancela y aplica los borradores de Mecánicas o Niveles 3D antes de guardar y salir.", "Cancele e aplique os rascunhos de Mecânicas ou Níveis 3D antes de salvar e sair.", "Annulez et appliquez les brouillons des onglets Mécaniques ou Niveaux 3D avant d’enregistrer et de quitter.", "Brich ab und übernimm die Entwürfe in Mechaniken oder 3D-Level, bevor du speicherst und beendest."),
    SaveBeforeQuit => (
        "Save changes to the current scene before quitting?",
        "¿Guardar los cambios de la escena actual antes de salir?",
        "Salvar as alterações na cena atual antes de sair?",
        "Enregistrer les modifications de la scène actuelle avant de quitter ?",
        "Änderungen an der aktuellen Szene vor dem Beenden speichern?",
    ),
    NewScene => ("New Scene", "Nueva escena", "Nova cena", "Nouvelle scène", "Neue Szene"),
    OpenScene => ("Open Scene", "Abrir escena", "Abrir cena", "Ouvrir une scène", "Szene öffnen"),
    SaveScene => ("Save Scene", "Guardar escena", "Salvar cena", "Enregistrer la scène", "Szene speichern"),
    ScenePath => (
        "Path to a .ron scene (absolute or relative to the working directory)",
        "Ruta de la escena .ron (absoluta o relativa al directorio de trabajo)",
        "Caminho da cena .ron (absoluto ou relativo ao diretório de trabalho)",
        "Chemin d’une scène .ron (absolu ou relatif au répertoire de travail)",
        "Pfad zu einer .ron-Szene (absolut oder relativ zum Arbeitsverzeichnis)",
    ),
    DiscardSceneWarning => (
        "Unsaved scene changes will be discarded.",
        "Se descartarán los cambios no guardados de la escena.",
        "As alterações não salvas da cena serão descartadas.",
        "Les modifications non enregistrées de la scène seront perdues.",
        "Ungespeicherte Änderungen an der Szene gehen verloren.",
    ),
    ExportDesktop => ("Export Desktop Bundle", "Exportar paquete de escritorio", "Exportar pacote para desktop", "Exporter le paquet bureau", "Desktop-Paket exportieren"),
    ExportAndroid => ("Export Android Project", "Exportar proyecto de Android", "Exportar projeto Android", "Exporter le projet Android", "Android-Projekt exportieren"),
    ExportWasm => ("Export WebAssembly Bundle", "Exportar paquete WebAssembly", "Exportar pacote WebAssembly", "Exporter le paquet WebAssembly", "WebAssembly-Paket exportieren"),
    ExportBusy => (
        "Another export is running.",
        "Hay otra exportación en curso.",
        "Há outra exportação em andamento.",
        "Une autre exportation est en cours.",
        "Ein anderer Export läuft bereits.",
    ),
    AndroidConfig => ("Android config (.ron)", "Configuración de Android (.ron)", "Configuração do Android (.ron)", "Configuration Android (.ron)", "Android-Konfiguration (.ron)"),
    OutputDirectory => ("New output directory", "Nuevo directorio de salida", "Novo diretório de saída", "Nouveau répertoire de sortie", "Neues Ausgabeverzeichnis"),
    BrowseExportParent => ("Choose parent folder…", "Elegir carpeta contenedora…", "Escolher pasta pai…", "Choisir le dossier parent…", "Übergeordneten Ordner wählen…"),
    Export => ("Export", "Exportar", "Exportar", "Exporter", "Exportieren"),
    ExportWorkerEnded => (
        "worker ended unexpectedly.",
        "el proceso de exportación terminó de forma inesperada.",
        "o processo de exportação foi encerrado inesperadamente.",
        "le processus d’exportation s’est terminé de manière inattendue.",
        "Der Exportprozess wurde unerwartet beendet.",
    ),
    Stop => ("Stop", "Detener", "Parar", "Arrêter", "Stopp"),
    Play => ("▶ Play", "▶ Reproducir", "▶ Executar", "▶ Lancer", "▶ Starten"),
    WaitForExport => (
        "Wait for the export to finish.",
        "Espera a que termine la exportación.",
        "Aguarde o término da exportação.",
        "Attendez la fin de l’exportation.",
        "Warten Sie, bis der Export abgeschlossen ist.",
    ),
    ResetView => ("Reset View", "Restablecer vista", "Redefinir vista", "Réinitialiser la vue", "Ansicht zurücksetzen"),
    SnapToGrid => ("Snap to grid", "Ajustar a la cuadrícula", "Ajustar à grade", "Aligner sur la grille", "Am Raster ausrichten"),
    ViewportHelp => (
        "Click to select · Drag selection to move · Middle/right drag or Space + drag to pan · Scroll to zoom",
        "Clic para seleccionar · Arrastra la selección para moverla · Arrastra con el botón central, derecho o con Espacio para desplazar la vista · Rueda para ajustar el zoom",
        "Clique para selecionar · Arraste a seleção para mover · Arraste com o botão do meio, direito ou com Espaço para deslocar a vista · Role para ajustar o zoom",
        "Cliquez pour sélectionner · Faites glisser la sélection pour la déplacer · Faites glisser avec le bouton central, droit ou avec Espace pour déplacer la vue · Molette pour zoomer",
        "Klicken zum Auswählen · Auswahl ziehen zum Verschieben · Mit mittlerer, rechter Maustaste oder Leertaste die Ansicht ziehen · Mausrad zum Zoomen",
    ),
    AddRoot => ("+ Root", "+ Raíz", "+ Raiz", "+ Racine", "+ Wurzel"),
    AddChild => ("+ Child", "+ Hijo", "+ Filho", "+ Enfant", "+ Kind"),
    NoEntities => (
        "This scene has no entities.",
        "Esta escena no tiene entidades.",
        "Esta cena não tem entidades.",
        "Cette scène ne contient aucune entité.",
        "Diese Szene enthält keine Entitäten.",
    ),
    Root => ("Root", "Raíz", "Raiz", "Racine", "Wurzel"),
    Rename => ("Rename", "Renombrar", "Renomear", "Renommer", "Umbenennen"),
    Delete => ("Delete", "Eliminar", "Excluir", "Supprimer", "Löschen"),
    DeleteEntityHelp => (
        "Delete this entity and its descendants",
        "Eliminar esta entidad y sus descendientes",
        "Excluir esta entidade e seus descendentes",
        "Supprimer cette entité et ses descendants",
        "Diese Entität und ihre Nachkommen löschen",
    ),
    Apply => ("Apply", "Aplicar", "Aplicar", "Appliquer", "Anwenden"),
    Revert => ("Revert", "Revertir", "Reverter", "Rétablir", "Zurücksetzen"),
    InspectEmpty => (
        "Select an entity to inspect it.",
        "Selecciona una entidad para inspeccionarla.",
        "Selecione uma entidade para inspecioná-la.",
        "Sélectionnez une entité pour l’inspecter.",
        "Wählen Sie eine Entität aus, um sie zu inspizieren.",
    ),
    Entity => ("Entity", "Entidad", "Entidade", "Entité", "Entität"),
    Name => ("Name", "Nombre", "Nome", "Nom", "Name"),
    Script => ("Script", "Script", "Script", "Script", "Skript"),
    ScriptPath => ("Script path", "Ruta del script", "Caminho do script", "Chemin du script", "Skriptpfad"),
    SpriteAnimation => ("SpriteAnimation", "Animación de sprite", "Animação de sprite", "Animation de sprite", "Sprite-Animation"),
    Transform2d => ("Transform 2D", "Transformación 2D", "Transformação 2D", "Transformation 2D", "2D-Transformation"),
    Position => ("Position", "Posición", "Posição", "Position", "Position"),
    Rotation => ("Rotation", "Rotación", "Rotação", "Rotation", "Drehung"),
    Scale => ("Scale", "Escala", "Escala", "Échelle", "Skalierung"),
    Sprite => ("Sprite", "Sprite", "Sprite", "Sprite", "Sprite"),
    Size => ("Size", "Tamaño", "Tamanho", "Taille", "Größe"),
    Tint => ("Tint", "Tinte", "Tonalidade", "Teinte", "Farbton"),
    Opacity => ("Opacity", "Opacidad", "Opacidade", "Opacité", "Deckkraft"),
    AssetId => ("Asset ID", "ID del recurso", "ID do recurso", "ID de ressource", "Ressourcen-ID"),
    LegacyPath => ("Legacy path", "Ruta antigua", "Caminho antigo", "Ancien chemin", "Alter Pfad"),
    Camera2d => ("Camera2D", "Cámara 2D", "Câmera 2D", "Caméra 2D", "2D-Kamera"),
    Zoom => ("Zoom", "Zoom", "Zoom", "Zoom", "Zoom"),
    RigidBody => ("RigidBody", "Cuerpo rígido", "Corpo rígido", "Corps rigide", "Starrkörper"),
    Dynamic => ("Dynamic", "Dinámico", "Dinâmico", "Dynamique", "Dynamisch"),
    Velocity => ("Velocity", "Velocidad", "Velocidade", "Vitesse", "Geschwindigkeit"),
    Collider => ("Collider", "Colisionador", "Colisor", "Collisionneur", "Kollisionskörper"),
    Circle => ("Circle", "Círculo", "Círculo", "Cercle", "Kreis"),
    Box => ("Box", "Caja", "Caixa", "Boîte", "Rechteck"),
    Width => ("Width", "Anchura", "Largura", "Largeur", "Breite"),
    Height => ("Height", "Altura", "Altura", "Hauteur", "Höhe"),
    Radius => ("Radius", "Radio", "Raio", "Rayon", "Radius"),
    IsTrigger => ("Is Trigger", "Es un activador", "É um gatilho", "Est un déclencheur", "Ist ein Auslöser"),
    Health => ("Health", "Salud", "Saúde", "Santé", "Gesundheit"),
    Max => ("Max", "Máx.", "Máx.", "Max.", "Max."),
    Current => ("Current", "Actual", "Atual", "Actuel", "Aktuell"),
    Invulnerability => ("Invulnerability (s)", "Invulnerabilidad (s)", "Invulnerabilidade (s)", "Invulnérabilité (s)", "Unverwundbarkeit (s)"),
    Damage => ("Damage", "Daño", "Dano", "Dégâts", "Schaden"),
    Amount => ("Amount", "Cantidad", "Quantidade", "Quantité", "Menge"),
    Knockback => ("Knockback", "Rechazo", "Recuo", "Repoussement", "Rückstoß"),
    AudioSource => ("AudioSource", "Fuente de audio", "Fonte de áudio", "Source audio", "Audioquelle"),
    ClipAssetId => ("Clip Asset ID", "ID del recurso de audio", "ID do recurso de áudio", "ID de ressource audio", "Audioclip-Ressourcen-ID"),
    Volume => ("Volume", "Volumen", "Volume", "Volume", "Lautstärke"),
    Looping => ("Looping", "En bucle", "Em loop", "En boucle", "Wiederholen"),
    Autoplay => ("Autoplay", "Reproducción automática", "Reprodução automática", "Lecture automatique", "Automatische Wiedergabe"),
    FrameLayout => ("Frame layout", "Distribución de fotogramas", "Disposição dos quadros", "Disposition des images", "Anordnung der Einzelbilder"),
    GridFrame => ("Grid frame (px)", "Fotograma de cuadrícula (px)", "Quadro da grade (px)", "Image de grille (px)", "Rasterbild (px)"),
    Columns => ("Columns", "Columnas", "Colunas", "Colonnes", "Spalten"),
    Rows => ("Rows", "Filas", "Linhas", "Lignes", "Zeilen"),
    ExplicitFrameRectangles => (
        "Explicit frame rectangles",
        "Rectángulos de fotograma explícitos",
        "Retângulos de quadro explícitos",
        "Rectangles d’image explicites",
        "Explizite Bildrechtecke",
    ),
    InitialClip => ("Initial clip", "Clip inicial", "Clipe inicial", "Clip initial", "Startclip"),
    Clip => ("Clip", "Clip", "Clipe", "Clip", "Clip"),
    FrameIndices => (
        "Frame indices (0-based)",
        "Índices de fotograma (desde 0)",
        "Índices dos quadros (a partir de 0)",
        "Indices des images (à partir de 0)",
        "Bildindizes (ab 0)",
    ),
    RemoveFrame => ("Remove frame", "Quitar fotograma", "Remover quadro", "Retirer l’image", "Einzelbild entfernen"),
    AddFrame => ("Add frame", "Añadir fotograma", "Adicionar quadro", "Ajouter une image", "Einzelbild hinzufügen"),
    RemoveClip => ("Remove clip", "Quitar clip", "Remover clipe", "Retirer le clip", "Clip entfernen"),
    AddClip => ("Add clip", "Añadir clip", "Adicionar clipe", "Ajouter un clip", "Clip hinzufügen"),
    NewClipName => ("New clip name", "Nombre del nuevo clip", "Nome do novo clipe", "Nom du nouveau clip", "Name des neuen Clips"),
    AllLevels => ("All levels", "Todos los niveles", "Todos os níveis", "Tous les niveaux", "Alle Stufen"),
    DebugAndAbove => ("Debug and above", "Depuración y superiores", "Depuração e superiores", "Débogage et niveaux supérieurs", "Debug und höher"),
    InfoAndAbove => ("Info and above", "Información y superiores", "Informações e superiores", "Infos et niveaux supérieurs", "Info und höher"),
    WarningsAndErrors => ("Warnings and errors", "Advertencias y errores", "Avisos e erros", "Avertissements et erreurs", "Warnungen und Fehler"),
    ErrorsOnly => ("Errors only", "Solo errores", "Somente erros", "Erreurs uniquement", "Nur Fehler"),
    Clear => ("Clear", "Limpiar", "Limpar", "Effacer", "Leeren"),
    NoLogs => (
        "No log entries match the current filter.",
        "Ninguna entrada del registro coincide con el filtro actual.",
        "Nenhuma entrada de log corresponde ao filtro atual.",
        "Aucune entrée du journal ne correspond au filtre actuel.",
        "Keine Protokolleinträge entsprechen dem aktuellen Filter.",
    ),
    ImportAssets => ("Import Assets", "Importar recursos", "Importar recursos", "Importer des ressources", "Ressourcen importieren"),
    ImportAssetFile => ("Import Asset File…", "Importar archivo de recurso…", "Importar arquivo de recurso…", "Importer un fichier de ressource…", "Ressourcendatei importieren…"),
    Refresh => ("Refresh", "Actualizar", "Atualizar", "Actualiser", "Aktualisieren"),
    NoAssets => (
        "No imported PNG or audio assets.",
        "No hay recursos PNG ni de audio importados.",
        "Nenhum recurso PNG ou de áudio importado.",
        "Aucune ressource PNG ou audio importée.",
        "Keine importierten PNG- oder Audioressourcen.",
    ),
    AssignSprite => ("Assign to Sprite", "Asignar al sprite", "Atribuir ao sprite", "Affecter au sprite", "Sprite zuweisen"),
    SelectSprite => (
        "Select an entity with a Sprite.",
        "Selecciona una entidad con un sprite.",
        "Selecione uma entidade com um sprite.",
        "Sélectionnez une entité avec un sprite.",
        "Wählen Sie eine Entität mit einem Sprite aus.",
    ),
    AssignAudio => ("Assign to AudioSource", "Asignar a la fuente de audio", "Atribuir à fonte de áudio", "Affecter à la source audio", "Audioquelle zuweisen"),
    SelectAudio => (
        "Select an entity with an AudioSource.",
        "Selecciona una entidad con una fuente de audio.",
        "Selecione uma entidade com uma fonte de áudio.",
        "Sélectionnez une entité avec une source audio.",
        "Wählen Sie eine Entität mit einer Audioquelle aus.",
    ),
    FinishInspectorEdits => (
        "Apply or revert the Inspector edits first.",
        "Aplica o revierte primero los cambios del Inspector.",
        "Aplique ou reverta primeiro as alterações do Inspetor.",
        "Appliquez ou annulez d’abord les modifications dans l’inspecteur.",
        "Änderungen im Inspektor zuerst anwenden oder zurücksetzen.",
    ),
    Project => ("Project", "Proyecto", "Projeto", "Projet", "Projekt"),
    NoProjectStatus => ("Project: None", "Proyecto: ninguno", "Projeto: nenhum", "Projet : aucun", "Projekt: keines"),
    ProjectManager => ("Project Manager", "Gestor de proyectos", "Gerenciador de projetos", "Gestionnaire de projets", "Projektverwaltung"),
    DiscardToSwitchProject => (
        "Discard unsaved scene changes before switching projects?",
        "¿Descartar los cambios no guardados de la escena antes de cambiar de proyecto?",
        "Descartar as alterações não salvas da cena antes de trocar de projeto?",
        "Ignorer les modifications non enregistrées avant de changer de projet ?",
        "Ungespeicherte Szenenänderungen vor dem Projektwechsel verwerfen?",
    ),
    DiscardChanges => ("Discard Changes", "Descartar cambios", "Descartar alterações", "Ignorer les modifications", "Änderungen verwerfen"),
    EntryScene => ("Entry scene", "Escena inicial", "Cena inicial", "Scène de démarrage", "Startszene"),
    ActiveProject => ("Active Project", "Proyecto activo", "Projeto ativo", "Projet actif", "Aktives Projekt"),
    NoActiveProject => ("No active project", "No hay un proyecto activo", "Nenhum projeto ativo", "Aucun projet actif", "Kein aktives Projekt"),
    NewProject => ("New Project", "Nuevo proyecto", "Novo projeto", "Nouveau projet", "Neues Projekt"),
    ProjectName => ("Project Name", "Nombre del proyecto", "Nome do projeto", "Nom du projet", "Projektname"),
    Directory => ("Directory", "Directorio", "Diretório", "Répertoire", "Verzeichnis"),
    CreateProject => ("Create Project", "Crear proyecto", "Criar projeto", "Créer un projet", "Projekt erstellen"),
    OpenProject => ("Open Project", "Abrir proyecto", "Abrir projeto", "Ouvrir un projet", "Projekt öffnen"),
    ProjectPath => (
        "Project directory or project.ron",
        "Directorio del proyecto o project.ron",
        "Diretório do projeto ou project.ron",
        "Répertoire du projet ou project.ron",
        "Projektverzeichnis oder project.ron",
    ),
    RecentProjects => ("Recent Projects", "Proyectos recientes", "Projetos recentes", "Projets récents", "Zuletzt geöffnete Projekte"),
    NoRecentProjects => ("No recent projects", "No hay proyectos recientes", "Nenhum projeto recente", "Aucun projet récent", "Keine zuletzt geöffneten Projekte"),
    Remove => ("Remove", "Quitar", "Remover", "Retirer", "Entfernen"),
    Missing => ("(missing)", "(no encontrado)", "(ausente)", "(introuvable)", "(fehlt)"),
    Close => ("Close", "Cerrar", "Fechar", "Fermer", "Schließen"),
    AddNode => ("Add Node", "Añadir nodo", "Adicionar nó", "Ajouter un nœud", "Knoten hinzufügen"),
    RemoveNode => ("Remove Node", "Quitar nodo", "Remover nó", "Retirer le nœud", "Knoten entfernen"),
    UntitledGraph => ("Untitled graph", "Grafo sin título", "Grafo sem título", "Graphe sans titre", "Unbenannter Graph"),
    ConnectInputHelp => (
        "Select an input of the same type · Esc cancels",
        "Selecciona una entrada del mismo tipo · Esc para cancelar",
        "Selecione uma entrada do mesmo tipo · Esc cancela",
        "Sélectionnez une entrée du même type · Échap pour annuler",
        "Eingang desselben Typs wählen · Esc zum Abbrechen",
    ),
    GraphControls => (
        "Click output, then input · Right-click wire to disconnect · Middle-drag to pan",
        "Haz clic en la salida y luego en la entrada · Clic derecho en el enlace para desconectar · Arrastra con el botón central para desplazar la vista",
        "Clique na saída e depois na entrada · Clique com o botão direito na conexão para desconectar · Arraste com o botão do meio para deslocar a vista",
        "Cliquez sur la sortie puis sur l’entrée · Clic droit sur le lien pour le déconnecter · Faites glisser avec le bouton central pour déplacer la vue",
        "Ausgang, dann Eingang anklicken · Verbindung per Rechtsklick trennen · Mit mittlerer Maustaste die Ansicht ziehen",
    ),
    SelectNode => (
        "Select a node to edit its parameters",
        "Selecciona un nodo para editar sus parámetros",
        "Selecione um nó para editar seus parâmetros",
        "Sélectionnez un nœud pour modifier ses paramètres",
        "Knoten auswählen, um seine Parameter zu bearbeiten",
    ),
    Value => ("Value", "Valor", "Valor", "Valeur", "Wert"),
    Negative => ("Negative", "Negativo", "Negativo", "Négatif", "Negativ"),
    Positive => ("Positive", "Positivo", "Positivo", "Positif", "Positiv"),
    Action => ("Action", "Acción", "Ação", "Action", "Aktion"),
    Message => ("Message", "Mensaje", "Mensagem", "Message", "Nachricht"),
    RhaiPreview => ("Rhai Preview", "Vista previa de Rhai", "Prévia do Rhai", "Aperçu Rhai", "Rhai-Vorschau"),
    Validation => ("Validation", "Validación", "Validação", "Validation", "Validierung"),
    Compilation => ("Compilation", "Compilación", "Compilação", "Compilation", "Kompilierung"),
    ExportRhai => ("Export Compiled .rhai", "Exportar .rhai compilado", "Exportar .rhai compilado", "Exporter le .rhai compilé", "Kompiliertes .rhai exportieren"),
    GraphEmpty => (
        "Add a node to start your graph",
        "Añade un nodo para comenzar el grafo",
        "Adicione um nó para iniciar o grafo",
        "Ajoutez un nœud pour commencer le graphe",
        "Knoten hinzufügen, um den Graphen zu beginnen",
    ),
    PortOutput => ("output", "salida", "saída", "sortie", "Ausgang"),
    PortInput => ("input", "entrada", "entrada", "entrée", "Eingang"),
    DisconnectPort => (
        "right-click to disconnect this port",
        "clic derecho para desconectar este puerto",
        "clique com o botão direito para desconectar esta porta",
        "clic droit pour déconnecter ce port",
        "Rechtsklick zum Trennen dieses Anschlusses",
    ),
    NewVisualScript => ("New Visual Script", "Nuevo script visual", "Novo script visual", "Nouveau script visuel", "Neues visuelles Skript"),
    OpenVisualScript => ("Open Visual Script", "Abrir script visual", "Abrir script visual", "Ouvrir un script visuel", "Visuelles Skript öffnen"),
    SaveVisualScript => ("Save Visual Script", "Guardar script visual", "Salvar script visual", "Enregistrer le script visuel", "Visuelles Skript speichern"),
    DiscardGraphAndQuit => ("Discard Graph and Quit", "Descartar grafo y salir", "Descartar grafo e sair", "Ignorer le graphe et quitter", "Graph verwerfen und beenden"),
    FilePath => (
        "File path (absolute or relative to the working directory)",
        "Ruta del archivo (absoluta o relativa al directorio de trabajo)",
        "Caminho do arquivo (absoluto ou relativo ao diretório de trabalho)",
        "Chemin du fichier (absolu ou relatif au répertoire de travail)",
        "Dateipfad (absolut oder relativ zum Arbeitsverzeichnis)",
    ),
    DiscardGraphWarning => (
        "Unsaved graph changes will be discarded.",
        "Se descartarán los cambios no guardados del grafo.",
        "As alterações não salvas do grafo serão descartadas.",
        "Les modifications non enregistrées du graphe seront perdues.",
        "Ungespeicherte Änderungen am Graphen gehen verloren.",
    ),
    CancelToSaveGraph => (
        "Cancel to return to the Visual Script tab and save.",
        "Cancela para volver a la pestaña Script visual y guardar.",
        "Cancele para voltar à aba Script visual e salvar.",
        "Annulez pour revenir à l’onglet Script visuel et enregistrer.",
        "Brechen Sie ab, um zum Tab „Visuelles Skript“ zurückzukehren und zu speichern.",
    ),
    NodeOnStart => ("OnStart", "Al iniciar", "Ao iniciar", "Au démarrage", "Beim Start"),
    NodeOnUpdate => ("OnUpdate", "Al actualizar", "Ao atualizar", "À la mise à jour", "Beim Aktualisieren"),
    NodeNumber => ("Number", "Número", "Número", "Nombre", "Zahl"),
    NodeGetAxis => ("GetAxis", "Obtener eje", "Obter eixo", "Lire l’axe", "Achse lesen"),
    NodeIsActionPressed => ("IsActionPressed", "Acción pulsada", "Ação pressionada", "Action maintenue", "Aktion gedrückt"),
    NodeIsActionJustPressed => ("IsActionJustPressed", "Acción recién pulsada", "Ação recém-pressionada", "Action tout juste pressée", "Aktion neu gedrückt"),
    NodeAdd => ("Add", "Sumar", "Somar", "Additionner", "Addieren"),
    NodeMul => ("Mul", "Multiplicar", "Multiplicar", "Multiplier", "Multiplizieren"),
    NodeCompare => ("Compare", "Comparar", "Comparar", "Comparer", "Vergleichen"),
    NodeBranch => ("Branch", "Bifurcar", "Ramificar", "Brancher", "Verzweigen"),
    NodeTranslate => ("Translate", "Desplazar", "Deslocar", "Déplacer", "Verschieben"),
    NodeRotate => ("Rotate", "Rotar", "Girar", "Pivoter", "Drehen"),
    NodeSetPosition => ("SetPosition", "Fijar posición", "Definir posição", "Définir la position", "Position setzen"),
    NodeLog => ("Log", "Registrar", "Registrar", "Journaliser", "Protokollieren"),
    NodePlayAnimation => ("PlayAnimation", "Reproducir animación", "Reproduzir animação", "Lancer l’animation", "Animation abspielen"),
    NodeStopAnimation => ("StopAnimation", "Detener animación", "Parar animação", "Arrêter l’animation", "Animation stoppen"),
    NodeTriggerAnimationEvent => ("TriggerAnimationEvent", "Activar evento de animación", "Disparar evento de animação", "Déclencher un événement d’animation", "Animationsereignis auslösen"),
    AnimationStudio => ("Animation Studio", "Estudio de animación", "Estúdio de animação", "Studio d’animation", "Animationsstudio"),
    Mechanics => ("Mechanics", "Mecánicas", "Mecânicas", "Mécaniques", "Mechaniken"),
    MechanicsHelp => ("Create reusable mechanics, then attach them below or in the Inspector.", "Crea mecánicas reutilizables y asígnalas aquí o en el Inspector.", "Crie mecânicas reutilizáveis e atribua-as aqui ou no Inspetor.", "Créez des mécaniques réutilisables, puis attachez-les ici ou dans l’inspecteur.", "Erstelle wiederverwendbare Mechaniken und weise sie hier oder im Inspektor zu."),
    MechanicStorage => ("Store in", "Guardar en", "Guardar em", "Stocker dans", "Speichern in"),
    MechanicApplyBeforeSwitch => ("Apply or cancel changes before switching storage.", "Aplica o cancela los cambios antes de cambiar dónde se guardan.", "Aplique ou cancele as alterações antes de mudar o local de armazenamento.", "Appliquez ou annulez les modifications avant de changer d’emplacement.", "Übernimm oder verwirf die Änderungen, bevor du den Speicherort wechselst."),
    MechanicScene => ("Scene", "Escena", "Cena", "Scène", "Szene"),
    MechanicProjectUnavailable => ("Open a NOVA editor project to edit shared mechanics.", "Abre un proyecto del editor NOVA para editar mecánicas compartidas.", "Abra um projeto do editor NOVA para editar mecânicas compartilhadas.", "Ouvrez un projet de l’éditeur NOVA pour modifier les mécaniques partagées.", "Öffne ein NOVA-Editorprojekt, um gemeinsame Mechaniken zu bearbeiten."),
    MechanicProjectHelp => ("Shared by all scenes. Save to update project.ron. Changes may affect assignments in other scenes.", "Compartidas entre escenas. Guarda para actualizar project.ron. Los cambios pueden afectar a las asignaciones de otras escenas.", "Compartilhadas entre cenas. Salve para atualizar project.ron. As alterações podem afetar atribuições em outras cenas.", "Partagées entre les scènes. Enregistrez pour mettre à jour project.ron. Les modifications peuvent affecter les affectations des autres scènes.", "Für alle Szenen verfügbar. Speichern aktualisiert project.ron. Änderungen können Zuweisungen in anderen Szenen beeinflussen."),
    MechanicManifestChanged => ("Project mechanics changed on disk. Reopen the project before saving.", "Las mecánicas del proyecto cambiaron en disco. Vuelve a abrir el proyecto antes de guardar.", "As mecânicas do projeto mudaram no disco. Reabra o projeto antes de salvar.", "Les mécaniques du projet ont changé sur le disque. Rouvrez le projet avant d’enregistrer.", "Die Projektmechaniken wurden auf dem Datenträger geändert. Öffne das Projekt vor dem Speichern erneut."),
    SaveProjectMechanicsBeforeSaveAs => ("Save the current scene or undo the project mechanics changes before using Save As.", "Guarda la escena actual o deshaz los cambios en las mecánicas del proyecto antes de usar Guardar como.", "Salve a cena atual ou desfaça as alterações nas mecânicas do projeto antes de usar Salvar como.", "Enregistrez la scène actuelle ou annulez les modifications des mécaniques du projet avant d’utiliser Enregistrer sous.", "Speichere die aktuelle Szene oder mache Änderungen an Projektmechaniken rückgängig, bevor du Speichern unter verwendest."),
    MechanicProjectDeleteHelp => ("Delete the shared definition. Only this scene’s assignments are removed automatically.", "Elimina la definición compartida. Solo se quitan automáticamente las asignaciones de esta escena.", "Exclui a definição compartilhada. Só as atribuições desta cena são removidas automaticamente.", "Supprime la définition partagée. Seules les affectations de cette scène sont retirées automatiquement.", "Löscht die gemeinsame Definition. Nur Zuweisungen dieser Szene werden automatisch entfernt."),
    MechanicNew => ("New mechanic", "Nueva mecánica", "Nova mecânica", "Nouvelle mécanique", "Neue Mechanik"),
    MechanicSelect => ("Select a mechanic", "Seleccionar mecánica", "Selecionar mecânica", "Sélectionner une mécanique", "Mechanik auswählen"),
    MechanicTemplates => ("Starter templates", "Plantillas iniciales", "Modelos iniciais", "Modèles de départ", "Startvorlagen"),
    MechanicCharacter => ("Character / Player", "Personaje / Jugador", "Personagem / Jogador", "Personnage / Joueur", "Figur / Spieler"),
    MechanicNpc => ("NPC / AI", "PNJ / IA", "PNJ / IA", "PNJ / IA", "NSC / KI"),
    MechanicWorld => ("Scene / World", "Escena / Mundo", "Cena / Mundo", "Scène / Monde", "Szene / Welt"),
    MechanicId => ("ID", "ID", "ID", "ID", "ID"),
    Description => ("Description", "Descripción", "Descrição", "Description", "Beschreibung"),
    Duplicate => ("Duplicate", "Duplicar", "Duplicar", "Dupliquer", "Duplizieren"),
    MechanicParameters => ("Parameters", "Parámetros", "Parâmetros", "Paramètres", "Parameter"),
    MechanicDefault => ("Default value", "Valor predeterminado", "Valor padrão", "Valeur par défaut", "Standardwert"),
    MechanicFloat => ("Decimal", "Decimal", "Decimal", "Décimal", "Dezimalzahl"),
    MechanicInt => ("Integer", "Entero", "Inteiro", "Entier", "Ganzzahl"),
    MechanicBool => ("Boolean", "Booleano", "Booleano", "Booléen", "Wahrheitswert"),
    MechanicString => ("Text", "Texto", "Texto", "Texte", "Text"),
    MechanicAddParameter => ("Add parameter", "Añadir parámetro", "Adicionar parâmetro", "Ajouter un paramètre", "Parameter hinzufügen"),
    MechanicRhai => ("Rhai code", "Código Rhai", "Código Rhai", "Code Rhai", "Rhai-Code"),
    MechanicImport => ("Import .rhai", "Importar .rhai", "Importar .rhai", "Importer un .rhai", ".rhai importieren"),
    MechanicInline => ("Copy to inline editor", "Copiar al editor integrado", "Copiar para o editor integrado", "Copier dans l’éditeur intégré", "In den integrierten Editor kopieren"),
    MechanicValidation => ("Validation console", "Consola de validación", "Console de validação", "Console de validation", "Validierungskonsole"),
    MechanicValid => ("Script is valid.", "El script es válido.", "O script é válido.", "Le script est valide.", "Das Skript ist gültig."),
    MechanicError => ("Error", "Error", "Erro", "Erreur", "Fehler"),
    MechanicEditFailed => ("Could not update mechanics: {0}", "No se pudieron actualizar las mecánicas: {0}", "Não foi possível atualizar as mecânicas: {0}", "Impossible de mettre à jour les mécaniques : {0}", "Mechaniken konnten nicht aktualisiert werden: {0}"),
    MechanicWarning => ("Warning", "Aviso", "Aviso", "Avertissement", "Warnung"),
    MechanicDuplicateId => ("That mechanic ID is already in use.", "Ese ID de mecánica ya está en uso.", "Esse ID de mecânica já está em uso.", "Cet identifiant de mécanique est déjà utilisé.", "Diese Mechanik-ID wird bereits verwendet."),
    MechanicMissingFile => ("Could not read the referenced Rhai file.", "No se pudo leer el archivo Rhai indicado.", "Não foi possível ler o arquivo Rhai indicado.", "Impossible de lire le fichier Rhai indiqué.", "Die verknüpfte Rhai-Datei konnte nicht gelesen werden."),
    MechanicDeleteHelp => ("Delete the scene definition and detach its instances in this scene.", "Elimina la definición y desvincula sus instancias en esta escena.", "Exclui a definição e desvincula suas instâncias nesta cena.", "Supprime la définition et détache ses instances dans cette scène.", "Löscht die Definition und entfernt ihre Zuweisungen in dieser Szene."),
    MechanicAssignments => ("Assignments", "Asignaciones", "Atribuições", "Affectations", "Zuweisungen"),
    MechanicInspectorPending => ("Apply or discard Inspector edits first.", "Aplica o descarta primero los cambios del Inspector.", "Aplique ou descarte primeiro as alterações do Inspetor.", "Appliquez ou annulez d’abord les modifications de l’inspecteur.", "Wende zuerst die Änderungen im Inspektor an oder verwirf sie."),
    MechanicAttach => ("Attach mechanic", "Asignar mecánica", "Atribuir mecânica", "Attacher une mécanique", "Mechanik zuweisen"),
    MechanicDetach => ("Detach", "Desvincular", "Desvincular", "Détacher", "Zuweisung entfernen"),
    MechanicEnabled => ("Enabled", "Activada", "Ativada", "Activée", "Aktiv"),
    MechanicOverride => ("Override", "Personalizar", "Substituir", "Personnaliser", "Überschreiben"),
    MechanicUnknown => ("Definition not found.", "No se encontró la definición.", "Definição não encontrada.", "Définition introuvable.", "Definition nicht gefunden."),
    MechanicNoneAvailable => ("No compatible mechanics available.", "No hay mecánicas compatibles disponibles.", "Não há mecânicas compatíveis disponíveis.", "Aucune mécanique compatible disponible.", "Keine kompatiblen Mechaniken verfügbar."),
    TemplateDash => ("Player dash ability", "Habilidad de impulso del jugador", "Habilidade de arrancada do jogador", "Ruée du joueur", "Sprintfähigkeit des Spielers"),
    TemplatePatrol => ("NPC patrol", "Patrulla de PNJ", "Patrulha de PNJ", "Patrouille de PNJ", "NSC-Patrouille"),
    TemplateChase => ("NPC chase", "Persecución de PNJ", "Perseguição de PNJ", "Poursuite de PNJ", "NSC-Verfolgung"),
    TemplateGuard => ("NPC guard", "Guardia de PNJ", "Guarda de PNJ", "Garde de PNJ", "NSC-Wache"),
    TemplateRule => ("Global rule", "Regla global", "Regra global", "Règle globale", "Globale Regel"),
    TemplateWeather => ("Weather", "Clima", "Clima", "Météo", "Wetter"),
    TemplateEvent => ("World event", "Evento del mundo", "Evento do mundo", "Événement du monde", "Weltereignis"),
    Level3d => ("3D Levels", "Niveles 3D", "Níveis 3D", "Niveaux 3D", "3D-Level"),
    Level3dHelp => ("Add a 3D level without changing the scene’s 2D entities.", "Añade un nivel 3D sin modificar las entidades 2D de la escena.", "Adicione um nível 3D sem alterar as entidades 2D da cena.", "Ajoutez un niveau 3D sans modifier les entités 2D de la scène.", "Füge ein 3D-Level hinzu, ohne die 2D-Entitäten der Szene zu ändern."),
    LevelEnable => ("Create 3D level", "Crear nivel 3D", "Criar nível 3D", "Créer un niveau 3D", "3D-Level erstellen"),
    LevelDisable => ("Disable 3D level", "Desactivar nivel 3D", "Desativar nível 3D", "Désactiver le niveau 3D", "3D-Level deaktivieren"),
    LevelDisableHelp => ("Remove the 3D level from this scene. Undo restores it.", "Quita el nivel 3D de la escena. Deshacer lo restaura.", "Remove o nível 3D da cena. Desfazer o restaura.", "Retire le niveau 3D de la scène. L’annulation le restaure.", "Entfernt das 3D-Level aus der Szene. Rückgängig stellt es wieder her."),
    LevelInvalid => ("Invalid 3D settings", "Ajustes 3D no válidos", "Configurações 3D inválidas", "Réglages 3D invalides", "Ungültige 3D-Einstellungen"),
    LevelEditFailed => ("Could not update the 3D level: {0}", "No se pudo actualizar el nivel 3D: {0}", "Não foi possível atualizar o nível 3D: {0}", "Impossible de mettre à jour le niveau 3D : {0}", "3D-Level konnte nicht aktualisiert werden: {0}"),
    LevelTerrain => ("Ground and terrain", "Suelo y terreno", "Solo e terreno", "Sol et terrain", "Boden und Gelände"),
    LevelElevation => ("Elevation", "Elevación", "Elevação", "Élévation", "Höhe"),
    LevelGridSpacing => ("Grid spacing", "Espaciado de la cuadrícula", "Espaçamento da grade", "Pas de la grille", "Rasterabstand"),
    LevelGridColor => ("Grid color", "Color de la cuadrícula", "Cor da grade", "Couleur de la grille", "Rasterfarbe"),
    LevelLighting => ("Sky and lighting", "Cielo e iluminación", "Céu e iluminação", "Ciel et éclairage", "Himmel und Beleuchtung"),
    SkyDay => ("Day", "Día", "Dia", "Jour", "Tag"),
    SkySunset => ("Sunset", "Atardecer", "Pôr do sol", "Coucher de soleil", "Sonnenuntergang"),
    SkyNight => ("Night", "Noche", "Noite", "Nuit", "Nacht"),
    SkyOvercast => ("Overcast", "Nublado", "Nublado", "Couvert", "Bewölkt"),
    SkyCustom => ("Custom", "Personalizado", "Personalizado", "Personnalisé", "Benutzerdefiniert"),
    SkyColor => ("Sky color", "Color del cielo", "Cor do céu", "Couleur du ciel", "Himmelsfarbe"),
    SunAngle => ("Sun angle (°)", "Ángulo solar (°)", "Ângulo solar (°)", "Angle du soleil (°)", "Sonnenwinkel (°)"),
    SunAzimuth => ("Azimuth", "Acimut", "Azimute", "Azimut", "Azimut"),
    SunAltitude => ("Altitude", "Altura", "Altitude", "Élévation", "Höhenwinkel"),
    SunColor => ("Sun color", "Color del sol", "Cor do sol", "Couleur du soleil", "Sonnenfarbe"),
    SunIntensity => ("Sun intensity", "Intensidad solar", "Intensidade solar", "Intensité du soleil", "Sonnenintensität"),
    AmbientColor => ("Ambient color", "Color ambiental", "Cor ambiente", "Couleur ambiante", "Umgebungsfarbe"),
    AmbientIntensity => ("Ambient brightness", "Brillo ambiental", "Brilho ambiente", "Luminosité ambiante", "Umgebungshelligkeit"),
    LevelFog => ("Distance fog", "Niebla a distancia", "Neblina à distância", "Brouillard de distance", "Entfernungsnebel"),
    LevelFogColor => ("Fog color", "Color de la niebla", "Cor da neblina", "Couleur du brouillard", "Nebelfarbe"),
    FogStart => ("Fog start", "Inicio de la niebla", "Início da neblina", "Début du brouillard", "Nebelbeginn"),
    FogEnd => ("Fog end", "Fin de la niebla", "Fim da neblina", "Fin du brouillard", "Nebelende"),
    LevelCamera => ("3D camera", "Cámara 3D", "Câmera 3D", "Caméra 3D", "3D-Kamera"),
    CameraPerspective => ("Perspective", "Perspectiva", "Perspectiva", "Perspective", "Perspektive"),
    CameraIsometric => ("Isometric", "Isométrica", "Isométrica", "Isométrique", "Isometrisch"),
    CameraThirdPerson => ("Third person", "Tercera persona", "Terceira pessoa", "Troisième personne", "Dritte Person"),
    CameraTopDown => ("Top-down", "Vista cenital", "Vista de cima", "Vue de dessus", "Draufsicht"),
    CameraLookAt => ("Look-at point", "Punto de mira", "Ponto de mira", "Point visé", "Blickziel"),
    CameraFov => ("Field of view (°)", "Campo de visión (°)", "Campo de visão (°)", "Champ de vision (°)", "Sichtfeld (°)"),
    LevelObjects => ("3D objects", "Objetos 3D", "Objetos 3D", "Objets 3D", "3D-Objekte"),
    LevelAddObject => ("Add object", "Añadir objeto", "Adicionar objeto", "Ajouter un objet", "Objekt hinzufügen"),
    ModelImportProp => ("Import 3D object", "Importar objeto 3D", "Importar objeto 3D", "Importer un objet 3D", "3D-Objekt importieren"),
    ModelImportCharacter => ("Import character model", "Importar modelo de personaje", "Importar modelo de personagem", "Importer un modèle de personnage", "Charaktermodell importieren"),
    ModelImportHelp => ("GLB, glTF or OBJ. Files are copied into the project.", "GLB, glTF u OBJ. Los archivos se copian al proyecto.", "GLB, glTF ou OBJ. Os arquivos são copiados para o projeto.", "GLB, glTF ou OBJ. Les fichiers sont copiés dans le projet.", "GLB, glTF oder OBJ. Dateien werden ins Projekt kopiert."),
    ModelImportFailed => ("Could not load 3D model: {0}", "No se pudo cargar el modelo 3D: {0}", "Não foi possível carregar o modelo 3D: {0}", "Impossible de charger le modèle 3D : {0}", "3D-Modell konnte nicht geladen werden: {0}"),
    Character3d => ("3D character", "Personaje 3D", "Personagem 3D", "Personnage 3D", "3D-Charakter"),
    CharacterLibrary3d => ("3D character library", "Biblioteca de personajes 3D", "Biblioteca de personagens 3D", "Bibliothèque de personnages 3D", "3D-Charakterbibliothek"),
    CharacterNewTemplate3d => ("New 3D template", "Nueva plantilla 3D", "Novo modelo 3D", "Nouveau modèle 3D", "Neue 3D-Vorlage"),
    CharacterSaveTemplate3d => ("Save current as template", "Guardar personaje como plantilla", "Salvar personagem como modelo", "Enregistrer le personnage comme modèle", "Charakter als Vorlage speichern"),
    CharacterEditTemplate3d => ("Edit template", "Editar plantilla", "Editar modelo", "Modifier le modèle", "Vorlage bearbeiten"),
    CharacterImportLibrary3d => ("Import templates from another level", "Importar plantillas de otro nivel", "Importar modelos de outro nível", "Importer les modèles d’un autre niveau", "Vorlagen aus einem anderen Level importieren"),
    CharacterImportLibraryFailed3d => ("Could not read the 3D character library: {0}", "No se pudo leer la biblioteca de personajes 3D: {0}", "Não foi possível ler a biblioteca de personagens 3D: {0}", "Impossible de lire la bibliothèque de personnages 3D : {0}", "3D-Charakterbibliothek konnte nicht gelesen werden: {0}"),
    CharacterImportLibraryProject3d => ("Choose a level from the same project to reuse its models and clips.", "Elige un nivel del mismo proyecto para reutilizar sus modelos y clips.", "Escolha um nível do mesmo projeto para reutilizar seus modelos e clipes.", "Choisissez un niveau du même projet pour réutiliser ses modèles et ses clips.", "Wähle ein Level aus demselben Projekt, um seine Modelle und Clips wiederzuverwenden."),
    CharacterPlace3d => ("Place in level", "Colocar en el nivel", "Colocar no nível", "Placer dans le niveau", "Im Level platzieren"),
    CharacterPlacements3d => ("Characters in this level", "Personajes en este nivel", "Personagens neste nível", "Personnages dans ce niveau", "Charaktere in diesem Level"),
    CharacterPlayer3d => ("Player", "Jugador", "Jogador", "Joueur", "Spielfigur"),
    CharacterNpc3d => ("NPC", "PNJ", "NPC", "PNJ", "NSC"),
    CharacterAddPlayer3d => ("Add player mannequin", "Añadir maniquí de jugador", "Adicionar manequim de jogador", "Ajouter un mannequin joueur", "Spielfigur als Modellpuppe hinzufügen"),
    CharacterMannequin3d => ("Built-in mannequin", "Maniquí integrado", "Manequim integrado", "Mannequin intégré", "Integrierte Modellpuppe"),
    CharacterImportAnimation3d => ("Import custom animation (.glb/.gltf)", "Importar animación propia (.glb/.gltf)", "Importar animação própria (.glb/.gltf)", "Importer une animation personnalisée (.glb/.gltf)", "Eigene Animation importieren (.glb/.gltf)"),
    CharacterImportAnimationFailed3d => ("Could not load 3D animation: {0}", "No se pudo cargar la animación 3D: {0}", "Não foi possível carregar a animação 3D: {0}", "Impossible de charger l’animation 3D : {0}", "3D-Animation konnte nicht geladen werden: {0}"),
    CharacterAnimationCompatibility3d => ("Imported clips need the same node names and hierarchy as the character model.", "Los clips importados requieren los mismos nombres de nodo y la misma jerarquía que el modelo del personaje.", "Os clipes importados precisam dos mesmos nomes de nós e da mesma hierarquia do modelo do personagem.", "Les clips importés nécessitent les mêmes noms de nœuds et la même hiérarchie que le modèle du personnage.", "Importierte Clips benötigen dieselben Knotennamen und dieselbe Hierarchie wie das Charaktermodell."),
    CharacterPreset3d => ("Preset: {0}", "Predeterminada: {0}", "Predefinição: {0}", "Préréglage : {0}", "Vorgabe: {0}"),
    CharacterEmbedded3d => ("Embedded: {0}", "Integrado: {0}", "Incorporado: {0}", "Intégré : {0}", "Eingebettet: {0}"),
    CharacterExternal3d => ("Imported: {0}", "Importado: {0}", "Importado: {0}", "Importé : {0}", "Importiert: {0}"),
    CharacterPreviewAnimation3d => ("Preview", "Previsualizar", "Pré-visualizar", "Prévisualiser", "Vorschau"),
    PresetIdle3d => ("Idle", "Reposo", "Em repouso", "Au repos", "Leerlauf"),
    PresetWalk3d => ("Walk", "Caminar", "Andar", "Marcher", "Gehen"),
    PresetRun3d => ("Run", "Correr", "Correr", "Courir", "Laufen"),
    PresetJump3d => ("Jump", "Saltar", "Pular", "Sauter", "Springen"),
    PresetAttack3d => ("Attack", "Atacar", "Atacar", "Attaquer", "Angreifen"),
    PresetInteract3d => ("Interact", "Interactuar", "Interagir", "Interagir", "Interagieren"),
    PresetWave3d => ("Wave", "Saludar", "Acenar", "Faire signe", "Winken"),
    Character3dEmpty => ("Import a character model to configure it here.", "Importa un modelo de personaje para configurarlo aquí.", "Importe um modelo de personagem para configurá-lo aqui.", "Importez un modèle de personnage pour le configurer ici.", "Importiere ein Charaktermodell, um es hier einzustellen."),
    CharacterMoveSpeed => ("Movement speed", "Velocidad de movimiento", "Velocidade de movimento", "Vitesse de déplacement", "Bewegungstempo"),
    CharacterPreviewHelp => ("Drag to orbit · Scroll to zoom", "Arrastra para orbitar · Rueda para acercar", "Arraste para orbitar · Role para ampliar", "Glissez pour orbiter · Molette pour zoomer", "Ziehen zum Drehen · Scrollen zum Zoomen"),
    CharacterObjStatic => ("Presets work on every model. Custom clips need a compatible GLB or glTF model.", "Las animaciones predeterminadas funcionan con todos los modelos. Los clips propios requieren un modelo GLB o glTF compatible.", "As predefinições funcionam em todos os modelos. Clipes próprios requerem um modelo GLB ou glTF compatível.", "Les préréglages fonctionnent avec tous les modèles. Les clips personnalisés nécessitent un modèle GLB ou glTF compatible.", "Vorgaben funktionieren mit jedem Modell. Eigene Clips benötigen ein kompatibles GLB- oder glTF-Modell."),
    CharacterNoClips => ("This model has no animation clips.", "Este modelo no contiene clips de animación.", "Este modelo não contém clipes de animação.", "Ce modèle ne contient aucun clip d’animation.", "Dieses Modell enthält keine Animationsclips."),
    CharacterActionClips => ("Animations by action", "Animaciones por acción", "Animações por ação", "Animations par action", "Animationen pro Aktion"),
    CharacterWalk => ("Action: Walk", "Acción: Al caminar", "Ação: Ao caminhar", "Action : Marcher", "Aktion: Beim Gehen"),
    CharacterNoClip => ("No clip", "Sin clip", "Sem clipe", "Aucun clip", "Kein Clip"),
    CharacterUnnamedClip => ("Clip {0} (unnamed)", "Clip {0} (sin nombre)", "Clipe {0} (sem nome)", "Clip {0} (sans nom)", "Clip {0} (ohne Namen)"),
    CharacterMissingClip => ("Clip {0} (missing)", "Clip {0} (no disponible)", "Clipe {0} (ausente)", "Clip {0} (manquant)", "Clip {0} (fehlt)"),
    CharacterClipSpeed => ("Playback speed", "Velocidad del clip", "Velocidade de reprodução", "Vitesse de lecture", "Wiedergabetempo"),
    LevelSelectObject => ("Select an object", "Seleccionar objeto", "Selecionar objeto", "Sélectionner un objet", "Objekt auswählen"),
    LevelCollision => ("Collision", "Colisión", "Colisão", "Collision", "Kollision"),
    LevelColor => ("Base color", "Color base", "Cor base", "Couleur de base", "Grundfarbe"),
    LevelMetallic => ("Metallic", "Metalizado", "Metálico", "Métallique", "Metallisch"),
    LevelRoughness => ("Roughness", "Rugosidad", "Rugosidade", "Rugosité", "Rauheit"),
    LevelEmissive => ("Emissive color", "Color de emisión", "Cor emissiva", "Couleur d’émission", "Emissionsfarbe"),
    LevelPreviewHelp => ("Drag to orbit · Right drag to pan · Scroll to zoom · Click to select", "Arrastra para orbitar · Botón derecho para desplazar · Rueda para acercar · Clic para seleccionar", "Arraste para orbitar · Arraste com o botão direito para mover · Role para ampliar · Clique para selecionar", "Glissez pour orbiter · Clic droit et glissez pour déplacer · Molette pour zoomer · Cliquez pour sélectionner", "Ziehen zum Drehen · Rechts ziehen zum Verschieben · Scrollen zum Zoomen · Klicken zum Auswählen"),
    ShapeCube => ("Cube", "Cubo", "Cubo", "Cube", "Würfel"),
    ShapeSphere => ("Sphere", "Esfera", "Esfera", "Sphère", "Kugel"),
    ShapeCylinder => ("Cylinder", "Cilindro", "Cilindro", "Cylindre", "Zylinder"),
    ShapePlane => ("Plane", "Plano", "Plano", "Plan", "Ebene"),
    ShapeCapsule => ("Capsule", "Cápsula", "Cápsula", "Capsule", "Kapsel"),
    ShapePrism => ("Prism", "Prisma", "Prisma", "Prisme", "Prisma"),
    AnimTargetEntity => ("Selected entity", "Entidad seleccionada", "Entidade selecionada", "Entité sélectionnée", "Ausgewählte Entität"),
    AnimTargetCharacter => ("Character template", "Plantilla de personaje", "Modelo de personagem", "Modèle de personnage", "Charaktervorlage"),
    AnimNoTarget => ("Select an entity or character to edit animations.", "Selecciona una entidad o personaje para editar animaciones.", "Selecione uma entidade ou personagem para editar animações.", "Sélectionnez une entité ou un personnage pour éditer les animations.", "Wähle eine Entität oder einen Charakter, um Animationen zu bearbeiten."),
    AnimLivePreview => ("Live preview", "Vista previa en vivo", "Prévia ao vivo", "Aperçu en direct", "Live-Vorschau"),
    AnimPause => ("Pause", "Pausar", "Pausar", "Pause", "Pause"),
    AnimStepPrev => ("Prev", "Ant.", "Ant.", "Préc.", "Zurück"),
    AnimStepNext => ("Next", "Sig.", "Próx.", "Suiv.", "Weiter"),
    AnimImportSection => ("Import external animation", "Importar animación externa", "Importar animação externa", "Importer une animation externe", "Externe Animation importieren"),
    AnimImportSpriteSheet => ("Import sprite sheet (PNG)", "Importar hoja de sprites (PNG)", "Importar folha de sprites (PNG)", "Importer une feuille de sprites (PNG)", "Spritesheet importieren (PNG)"),
    AnimImportFramePngs => ("Import frame PNGs...", "Importar fotogramas PNG...", "Importar quadros PNG...", "Importer des images PNG...", "PNG-Einzelbilder importieren..."),
    AnimImportGif => ("Import animated GIF...", "Importar GIF animado...", "Importar GIF animado...", "Importer un GIF animé...", "Animiertes GIF importieren..."),
    AnimCreateSection => ("Create animation in editor", "Crear animación en el editor", "Criar animação no editor", "Créer une animation dans l’éditeur", "Animation im Editor erstellen"),
    AnimCanvasSize => ("Frame size", "Tamaño de cuadro", "Tamanho do quadro", "Taille d’image", "Bildgröße"),
    AnimName => ("Animation name", "Nombre de animación", "Nome da animação", "Nom de l’animation", "Animationsname"),
    AnimToolPencil => ("Pencil", "Lápiz", "Lápis", "Crayon", "Stift"),
    AnimToolEraser => ("Eraser", "Borrador", "Borracha", "Gomme", "Radierer"),
    AnimToolFill => ("Fill", "Rellenar", "Preencher", "Remplir", "Füllen"),
    AnimClearFrame => ("Clear", "Limpiar", "Limpar", "Effacer", "Leeren"),
    AnimDuplicateFrame => ("Duplicate", "Duplicar", "Duplicar", "Dupliquer", "Duplizieren"),
    AnimSaveAndAttach => ("Save & attach animation", "Guardar y asignar animación", "Salvar e anexar animação", "Enregistrer et attacher l’animation", "Speichern & Animation zuweisen"),
    AnimFillFrames => ("Fill 0..N", "Rellenar 0..N", "Preencher 0..N", "Remplir 0..N", "0..N füllen"),
    AnimTriggersSection => ("Moment & action triggers", "Disparadores por momento y acción", "Gatilhos de momento e ação", "Déclencheurs de moment et d’action", "Moment- & Aktionsauslöser"),
    AnimAddTrigger => ("Add trigger", "Agregar disparador", "Adicionar gatilho", "Ajouter un déclencheur", "Auslöser hinzufügen"),
    AnimRemoveTrigger => ("Remove", "Quitar", "Remover", "Supprimer", "Entfernen"),
    AnimTriggerCondition => ("When", "Cuándo", "Quando", "Quand", "Wann"),
    AnimTriggerClip => ("Play clip", "Reproducir clip", "Reproduzir clipe", "Lire le clip", "Clip abspielen"),
    AnimTriggerReturnTo => ("Then return to", "Luego volver a", "Depois voltar para", "Puis revenir à", "Danach zurück zu"),
    AnimTriggerReturnNone => ("Stay on clip", "Mantener clip", "Manter clipe", "Rester sur le clip", "Auf Clip bleiben"),
    AnimTriggerPriority => ("Priority", "Prioridad", "Prioridade", "Priorité", "Priorität"),
    AnimCondOnStart => ("Moment: On Start", "Momento: Al iniciar", "Momento: Ao iniciar", "Moment : Au démarrage", "Moment: Beim Start"),
    AnimCondOnTimer => ("Moment: On Timer", "Momento: Por temporizador", "Momento: Por temporizador", "Moment : Minuteur", "Moment: Nach Timer"),
    AnimCondOnTriggerEnter => ("Moment: On Trigger Enter", "Momento: Al entrar en zona", "Momento: Ao entrar no gatilho", "Moment : Entrée de zone", "Moment: Bei Trigger-Eintritt"),
    AnimCondOnCollisionEnter => ("Moment: On Collision", "Momento: Al colisionar", "Momento: Ao colidir", "Moment : Collision", "Moment: Bei Kollision"),
    AnimCondOnIdle => ("Action: On Idle", "Acción: En reposo", "Ação: Parado", "Action : Inactif", "Aktion: Im Leerlauf"),
    AnimCondOnMove => ("Action: On Move", "Acción: Al moverse", "Ação: Ao mover", "Action : En mouvement", "Aktion: Bei Bewegung"),
    AnimCondOnInteract => ("Action: On Interact", "Acción: Al interactuar", "Ação: Ao interagir", "Action : Interagir", "Aktion: Bei Interaktion"),
    AnimCondOnAttack => ("Action: On Attack", "Acción: Al atacar", "Ação: Ao atacar", "Action : Attaquer", "Aktion: Bei Angriff"),
    AnimCondOnInputAction => ("Action: Input Action", "Acción: Entrada de tecla", "Ação: Ação de entrada", "Action : Entrée clavier", "Aktion: Eingabeaktion"),
    AnimCondOnCustomEvent => ("Action: Script Event", "Acción: Evento de script", "Ação: Evento de script", "Action : Événement script", "Aktion: Skript-Ereignis"),
    AnimIntervalSecs => ("Interval (s)", "Intervalo (s)", "Intervalo (s)", "Intervalle (s)", "Intervall (s)"),
    AnimRepeating => ("Repeating", "Repetir", "Repetir", "Répéter", "Wiederholen"),
    AnimOtherEntityFilter => ("Other entity (optional)", "Otra entidad (opcional)", "Outra entidade (opcional)", "Autre entité (optionnel)", "Andere Entität (optional)"),
    AnimInputActionName => ("Action name", "Nombre de acción", "Nome da ação", "Nom de l’action", "Aktionsname"),
    AnimJustPressed => ("Just pressed", "Al pulsar", "Ao pressionar", "À l’appui", "Beim Drücken"),
    AnimCustomEventName => ("Event name", "Nombre del evento", "Nome do evento", "Nom de l’événement", "Ereignisname"),
    AnimImportedLog => ("Imported animation for {0}.", "Animación importada para {0}.", "Animação importada para {0}.", "Animation importée pour {0}.", "Animation für {0} importiert."),
    AnimSavedLog => ("Saved and attached animation '{0}'.", "Animación '{0}' guardada y asignada.", "Animação '{0}' salva e anexada.", "Animation « {0} » enregistrée et attachée.", "Animation „{0}“ gespeichert und zugewiesen."),
    NodePlayAudio => ("PlayAudio", "Reproducir audio", "Reproduzir áudio", "Lire l’audio", "Audio abspielen"),
    NodeStopAudio => ("StopAudio", "Detener audio", "Parar áudio", "Arrêter l’audio", "Audio stoppen"),
    NodeSetAudioVolume => ("SetAudioVolume", "Ajustar volumen", "Ajustar volume", "Régler le volume", "Lautstärke einstellen"),
    NodeBool => ("Boolean", "Booleano", "Booleano", "Booléen", "Wahrheitswert"),
    NodeShowDialogue => ("Show dialogue", "Mostrar diálogo", "Mostrar diálogo", "Afficher le dialogue", "Dialog anzeigen"),
    NodeShowChoices => ("Show choices", "Mostrar opciones", "Mostrar escolhas", "Afficher les choix", "Auswahl anzeigen"),
    NodeSetSwitch => ("Set switch", "Cambiar interruptor", "Definir interruptor", "Définir l’interrupteur", "Schalter setzen"),
    NodeGetSwitch => ("Get switch", "Leer interruptor", "Ler interruptor", "Lire l’interrupteur", "Schalter lesen"),
    NodeSetVar => ("Set variable", "Asignar variable", "Definir variável", "Définir la variable", "Variable setzen"),
    NodeGetVar => ("Get variable", "Leer variable", "Ler variável", "Lire la variable", "Variable lesen"),
    NodeGiveItem => ("Give item", "Dar objeto", "Dar item", "Donner un objet", "Gegenstand geben"),
    NodeRemoveItem => ("Remove item", "Quitar objeto", "Remover item", "Retirer un objet", "Gegenstand entfernen"),
    NodeHealParty => ("Heal party", "Curar grupo", "Curar grupo", "Soigner le groupe", "Gruppe heilen"),
    NodeTransferMap => ("Transfer map", "Cambiar de mapa", "Mudar de mapa", "Changer de carte", "Karte wechseln"),
    NodeStartBattle => ("Start battle", "Iniciar combate", "Iniciar batalha", "Lancer le combat", "Kampf starten"),
    NodeSaveGame => ("Save game", "Guardar partida", "Salvar jogo", "Sauvegarder la partie", "Spiel speichern"),
    NodeLoadGame => ("Load game", "Cargar partida", "Carregar jogo", "Charger la partie", "Spiel laden"),
    PortFlow => ("Flow", "Flujo", "Fluxo", "Flux", "Ablauf"),
    PortBool => ("Bool", "Booleano", "Booleano", "Booléen", "Boolesch"),
    PortOutputShort => ("out", "salida", "saída", "sortie", "aus"),
    PortInputShort => ("in", "entrada", "entrada", "entrée", "ein"),
    PortVolume => ("volume", "volumen", "volume", "volume", "Lautstärke"),
    PortValue => ("value", "valor", "valor", "valeur", "Wert"),
    PortCondition => ("condition", "condición", "condição", "condition", "Bedingung"),
    PortRadians => ("radians", "radianes", "radianos", "radians", "Bogenmaß"),
    PortTrue => ("true", "verdadero", "verdadeiro", "vrai", "wahr"),
    PortFalse => ("false", "falso", "falso", "faux", "falsch"),
    TilemapEditor => ("Tilemap Editor", "Editor de mapas", "Editor de mapas", "Éditeur de carte", "Karten-Editor"),
    RpgDatabase => ("RPG Database", "Base de datos RPG", "Banco de dados RPG", "Base de données RPG", "RPG-Datenbank"),
    ToolbarNewProject => ("New Project", "Nuevo proyecto", "Novo projeto", "Nouveau projet", "Neues Projekt"),
    ToolbarOpenProject => ("Open Project", "Abrir proyecto", "Abrir projeto", "Ouvrir un projet", "Projekt öffnen"),
    ToolbarMode => ("Mode", "Modo", "Modo", "Mode", "Modus"),
    ModeMap => ("Map", "Mapa", "Mapa", "Carte", "Karte"),
    ModeEntity => ("Entity", "Entidad", "Entidade", "Entité", "Entität"),
    ModeEvent => ("Event", "Evento", "Evento", "Événement", "Ereignis"),
    ToolbarLayer => ("Layer", "Capa", "Camada", "Calque", "Ebene"),
    LayerGround => ("Ground", "Suelo", "Chão", "Sol", "Boden"),
    LayerDecoration => ("Decoration", "Decoración", "Decoração", "Décoration", "Dekoration"),
    LayerCollision => ("Collision", "Colisión", "Colisão", "Collision", "Kollision"),
    LayerOverhead => ("Overhead", "Superior", "Superior", "Premier plan", "Überkopf"),
    ToolbarBrush => ("Brush", "Pincel", "Pincel", "Pinceau", "Pinsel"),
    ToolPencil => ("Pencil", "Lápiz", "Lápis", "Crayon", "Stift"),
    ToolRectangle => ("Rectangle", "Rectángulo", "Retângulo", "Rectangle", "Rechteck"),
    ToolFloodFill => ("Flood Fill", "Relleno", "Preencher", "Remplissage", "Füllen"),
    ToolEraser => ("Eraser", "Borrador", "Borracha", "Gomme", "Radierer"),
    ToggleGrid => ("Grid", "Cuadrícula", "Grade", "Grille", "Raster"),
    ZoomOut => ("Zoom Out", "Alejar", "Diminuir zoom", "Dézoomer", "Verkleinern"),
    ZoomIn => ("Zoom In", "Acercar", "Aumentar zoom", "Zoomer", "Vergrößern"),
    ZoomReset => ("Reset Zoom", "Restablecer zoom", "Redefinir zoom", "Réinitialiser le zoom", "Zoom zurücksetzen"),
    TilePalette => ("Tile Palette", "Paleta de tiles", "Paleta de tiles", "Palette de tuiles", "Kachelpalette"),
    MapLayers => ("Layers", "Capas", "Camadas", "Calques", "Ebenen"),
    MapSize => ("Map Size", "Tamaño del mapa", "Tamanho do mapa", "Taille de la carte", "Kartengröße"),
    MapWidth => ("Width", "Ancho", "Largura", "Largeur", "Breite"),
    MapHeight => ("Height", "Alto", "Altura", "Hauteur", "Höhe"),
    MapSizePresets => ("Size presets", "Tamaños predefinidos", "Tamanhos predefinidos", "Tailles prédéfinies", "Größenvorgaben"),
    MapSingleScreen => ("Single Screen", "Una pantalla", "Uma tela", "Un écran", "Ein Bildschirm"),
    MapWideCorridor => ("Wide Corridor", "Pasillo horizontal", "Corredor horizontal", "Couloir horizontal", "Waagerechter Korridor"),
    MapTallHall => ("Tall Hall", "Pasillo vertical", "Corredor vertical", "Couloir vertical", "Senkrechter Korridor"),
    MapLargeArea => ("Large Area", "Zona grande", "Área grande", "Grande zone", "Großes Gebiet"),
    MapHugeWorld => ("Huge World", "Mundo enorme", "Mundo enorme", "Monde immense", "Riesige Welt"),
    MapScreens => ("screens", "pantallas", "telas", "écrans", "Bildschirme"),
    MapFit => ("Fit Map", "Encuadrar mapa", "Enquadrar mapa", "Cadrer la carte", "Karte einpassen"),
    MapPan => ("Pan map", "Desplazar mapa", "Deslocar mapa", "Déplacer la carte", "Karte verschieben"),
    MapMinimap => ("Minimap · Click or drag to navigate", "Minimapa · Haz clic o arrastra para navegar", "Minimapa · Clique ou arraste para navegar", "Minicarte · Cliquez ou faites glisser pour naviguer", "Minikarte · Klicken oder ziehen zum Navigieren"),
    MapCameraFrame => ("Show playable frame", "Mostrar encuadre de juego", "Mostrar quadro de jogo", "Afficher le cadre de jeu", "Spielbereich anzeigen"),
    MapFollowPlayer => ("Follow player", "Seguir al jugador", "Seguir o jogador", "Suivre le joueur", "Spieler folgen"),
    MapClampCamera => ("Keep camera within map", "Limitar cámara al mapa", "Limitar câmera ao mapa", "Limiter la caméra à la carte", "Kamera auf Karte begrenzen"),
    MapViewportWidth => ("Screen width (px)", "Ancho de pantalla (px)", "Largura da tela (px)", "Largeur de l’écran (px)", "Bildschirmbreite (px)"),
    MapViewportHeight => ("Screen height (px)", "Alto de pantalla (px)", "Altura da tela (px)", "Hauteur de l’écran (px)", "Bildschirmhöhe (px)"),
    CameraFollowTarget => ("Follow entity (name)", "Seguir entidad (nombre)", "Seguir entidade (nome)", "Suivre l’entité (nom)", "Entität folgen (Name)"),
    CameraSmoothing => ("Follow speed", "Velocidad de seguimiento", "Velocidade de acompanhamento", "Vitesse de suivi", "Folgegeschwindigkeit"),
    CameraDeadzoneX => ("Dead zone X", "Zona muerta X", "Zona morta X", "Zone morte X", "Totzone X"),
    CameraDeadzoneY => ("Dead zone Y", "Zona muerta Y", "Zona morta Y", "Zone morte Y", "Totzone Y"),
    MapTileSize => ("Tile Size", "Tamaño de tile", "Tamanho do tile", "Taille de tuile", "Kachelgröße"),
    MapClearLayer => ("Clear Layer", "Limpiar capa", "Limpar camada", "Effacer le calque", "Ebene leeren"),
    MapSave => ("Save Map", "Guardar mapa", "Salvar mapa", "Enregistrer la carte", "Karte speichern"),
    MapReload => ("Reload Map", "Recargar mapa", "Recarregar mapa", "Recharger la carte", "Karte neu laden"),
    MapHelp => (
        "Left click/drag to paint · Middle/right drag or Space + drag to pan · Scroll to zoom",
        "Clic o arrastre izquierdo para pintar · Arrastra con el botón central, derecho o con Espacio para desplazar · Rueda para ajustar el zoom",
        "Clique ou arraste com o botão esquerdo para pintar · Arraste com o botão do meio, direito ou com Espaço para deslocar · Roda para ajustar o zoom",
        "Clic ou glisser gauche pour peindre · Glisser avec le bouton central, droit ou avec Espace pour déplacer · Molette pour zoomer",
        "Linksklick oder Ziehen zum Malen · Mit mittlerer, rechter Maustaste oder Leertaste die Ansicht ziehen · Mausrad zum Zoomen",
    ),
    MapCollisionTag => ("Solid", "Sólido", "Sólido", "Solide", "Fest"),
    MapLayerVisible => ("Visible", "Visible", "Visível", "Visible", "Sichtbar"),
    TileGrass => ("Grass", "Hierba", "Grama", "Herbe", "Gras"),
    TileWater => ("Water", "Agua", "Água", "Eau", "Wasser"),
    TilePath => ("Path", "Camino", "Caminho", "Chemin", "Pfad"),
    TileStoneWall => ("Stone Wall", "Muro de piedra", "Muro de pedra", "Mur de pierre", "Steinmauer"),
    TileTree => ("Tree", "Árbol", "Árvore", "Arbre", "Baum"),
    TileWoodFloor => ("Wood Floor", "Suelo de madera", "Piso de madeira", "Parquet", "Holzboden"),
    TileRoof => ("Roof", "Tejado", "Telhado", "Toit", "Dach"),
    TileDoor => ("Door", "Puerta", "Porta", "Porte", "Tür"),
    TileChest => ("Chest", "Cofre", "Baú", "Coffre", "Truhe"),
    TileHazard => ("Hazard", "Trampa", "Perigo", "Piège", "Gefahr"),
    TileBridge => ("Bridge", "Puente", "Ponte", "Pont", "Brücke"),
    TileFlowers => ("Flowers", "Flores", "Flores", "Fleurs", "Blumen"),
    DbActors => ("Actors", "Personajes", "Personagens", "Acteurs", "Charaktere"),
    DbClasses => ("Classes", "Clases", "Classes", "Classes", "Klassen"),
    DbSkills => ("Skills", "Habilidades", "Habilidades", "Compétences", "Fähigkeiten"),
    DbItems => ("Items", "Objetos", "Itens", "Objets", "Gegenstände"),
    DbEnemies => ("Enemies", "Enemigos", "Inimigos", "Ennemis", "Gegner"),
    DbQuests => ("Quests", "Misiones", "Missões", "Quêtes", "Quests"),
    DbSwitchesVars => ("Switches & Variables", "Interruptores y variables", "Interruptores e variáveis", "Interrupteurs et variables", "Schalter & Variablen"),
    DbDialogues => ("Dialogues", "Diálogos", "Diálogos", "Dialogues", "Dialoge"),
    DbAdd => ("+ Add", "+ Añadir", "+ Adicionar", "+ Ajouter", "+ Hinzufügen"),
    DbDuplicate => ("Duplicate", "Duplicar", "Duplicar", "Dupliquer", "Duplizieren"),
    DbSave => ("Save Database", "Guardar base de datos", "Salvar banco de dados", "Enregistrer la base", "Datenbank speichern"),
    DbReload => ("Reload", "Recargar", "Recarregar", "Recharger", "Neu laden"),
    DbSearch => ("Filter…", "Filtrar…", "Filtrar…", "Filtrer…", "Filtern…"),
    DbEmpty => (
        "No entries yet. Click + Add to create one.",
        "Aún no hay entradas. Pulsa + Añadir para crear una.",
        "Nenhuma entrada ainda. Clique em + Adicionar para criar uma.",
        "Aucune entrée pour l’instant. Cliquez sur + Ajouter pour en créer une.",
        "Noch keine Einträge. Klicken Sie auf + Hinzufügen, um einen zu erstellen.",
    ),
    DbSelectEntry => (
        "Select an entry to edit it.",
        "Selecciona una entrada para editarla.",
        "Selecione uma entrada para editá-la.",
        "Sélectionnez une entrée pour la modifier.",
        "Wählen Sie einen Eintrag zum Bearbeiten aus.",
    ),
    DbSavedNotice => ("Saved", "Guardado", "Salvo", "Enregistré", "Gespeichert"),
    DbUnsavedNotice => ("Unsaved changes", "Cambios sin guardar", "Alterações não salvas", "Modifications non enregistrées", "Ungespeicherte Änderungen"),
    DbDeleteReferenced => ("Cannot delete: referenced by", "No se puede eliminar: lo referencia", "Não é possível excluir: referenciado por", "Suppression impossible : référencé par", "Löschen nicht möglich: referenziert von"),
    DbEnemyTroops => ("Enemy troops", "Grupos de enemigos", "Grupos de inimigos", "Groupes d’ennemis", "Gegnergruppen"),
    DbDialogueNodes => ("Dialogue nodes", "Nodos de diálogo", "Nós de diálogo", "Nœuds de dialogue", "Dialogknoten"),
    DbId => ("ID", "ID", "ID", "ID", "ID"),
    DbClassId => ("Class ID", "ID de clase", "ID da classe", "ID de classe", "Klassen-ID"),
    DbLevel => ("Level", "Nivel", "Nível", "Niveau", "Stufe"),
    DbMaxHp => ("Max HP", "PV máx.", "HP máx.", "PV max", "Max. TP"),
    DbMaxMp => ("Max MP", "PM máx.", "MP máx.", "PM max", "Max. MP"),
    DbAttack => ("Attack", "Ataque", "Ataque", "Attaque", "Angriff"),
    DbDefense => ("Defense", "Defensa", "Defesa", "Défense", "Verteidigung"),
    DbSpeed => ("Speed", "Velocidad", "Velocidade", "Vitesse", "Tempo"),
    DbSpritePath => ("Sprite Path", "Ruta del sprite", "Caminho do sprite", "Chemin du sprite", "Sprite-Pfad"),
    DbNotes => ("Notes", "Notas", "Notas", "Notes", "Notizen"),
    DbDescription => ("Description", "Descripción", "Descrição", "Description", "Beschreibung"),
    DbHpGrowth => ("HP Growth", "Crec. PV", "Cresc. HP", "Croiss. PV", "TP-Wachstum"),
    DbMpGrowth => ("MP Growth", "Crec. PM", "Cresc. MP", "Croiss. PM", "MP-Wachstum"),
    DbAtkGrowth => ("ATK Growth", "Crec. ATQ", "Cresc. ATQ", "Croiss. ATQ", "ANG-Wachstum"),
    DbDefGrowth => ("DEF Growth", "Crec. DEF", "Cresc. DEF", "Croiss. DEF", "VER-Wachstum"),
    DbSpdGrowth => ("SPD Growth", "Crec. VEL", "Cresc. VEL", "Croiss. VIT", "TMP-Wachstum"),
    DbMpCost => ("MP Cost", "Coste PM", "Custo MP", "Coût PM", "MP-Kosten"),
    DbPower => ("Power", "Potencia", "Poder", "Puissance", "Stärke"),
    DbElement => ("Element", "Elemento", "Elemento", "Élément", "Element"),
    DbTargetScope => ("Target", "Objetivo", "Alvo", "Cible", "Ziel"),
    DbCategory => ("Category", "Categoría", "Categoria", "Catégorie", "Kategorie"),
    DbPrice => ("Price", "Precio", "Preço", "Prix", "Preis"),
    DbConsumable => ("Consumable", "Consumible", "Consumível", "Consommable", "Verbrauchbar"),
    DbEffectValue => ("Effect Value", "Valor de efecto", "Valor do efeito", "Valeur d’effet", "Effektwert"),
    DbExpReward => ("EXP Reward", "Recompensa EXP", "Recompensa EXP", "Récompense EXP", "EP-Belohnung"),
    DbGoldReward => ("Gold Reward", "Recompensa oro", "Recompensa ouro", "Récompense or", "Gold-Belohnung"),
    DbTitle => ("Title", "Título", "Título", "Titre", "Titel"),
    DbGiver => ("Quest Giver", "Quien la otorga", "Doador da missão", "Donneur de quête", "Auftraggeber"),
    DbObjective => ("Objective", "Objetivo", "Objetivo", "Objectif", "Ziel"),
    DbRequiredSwitch => ("Required Switch", "Interruptor requerido", "Interruptor necessário", "Interrupteur requis", "Benötigter Schalter"),
    DbSwitches => ("Switches", "Interruptores", "Interruptores", "Interrupteurs", "Schalter"),
    DbVariables => ("Variables", "Variables", "Variáveis", "Variables", "Variablen"),
    DbInitialValue => ("Initial Value", "Valor inicial", "Valor inicial", "Valeur initiale", "Anfangswert"),
    DbSpeaker => ("Speaker", "Hablante", "Falante", "Interlocuteur", "Sprecher"),
    DbLines => ("Dialogue Lines", "Líneas de diálogo", "Linhas de diálogo", "Lignes de dialogue", "Dialogzeilen"),
    DbAddLine => ("+ Line", "+ Línea", "+ Linha", "+ Ligne", "+ Zeile"),
    DbChoices => ("Choices", "Opciones", "Escolhas", "Choix", "Auswahlmöglichkeiten"),
    DbAddChoice => ("+ Choice", "+ Opción", "+ Escolha", "+ Choix", "+ Option"),
    DbChoiceText => ("Choice Text", "Texto de opción", "Texto da escolha", "Texte du choix", "Optionstext"),
    DbNextDialogue => ("Next Dialogue ID", "ID del siguiente diálogo", "ID do próximo diálogo", "ID du dialogue suivant", "Nächste Dialog-ID"),
    AddAudioFirst => ("Add an AudioSource first.", "Añade primero una fuente de audio.", "Adicione uma fonte de áudio primeiro.", "Ajoutez d’abord une source audio.", "Fügen Sie zuerst eine Audioquelle hinzu."),
    AddSpriteFirst => ("Add a Sprite first.", "Añade primero un sprite.", "Adicione um sprite primeiro.", "Ajoutez d’abord un sprite.", "Fügen Sie zuerst ein Sprite hinzu."),
    AssetIndexFailed => ("Could not index assets in {0}: {1}", "No se pudieron indexar los recursos en {0}: {1}", "Não foi possível indexar os recursos em {0}: {1}", "Impossible d’indexer les ressources dans {0} : {1}", "Ressourcen in {0} konnten nicht indiziert werden: {1}"),
    InvalidAssetSource => ("Choose a PNG or supported audio file: {0}", "Elige un archivo PNG o de audio compatible: {0}", "Escolha um arquivo PNG ou de áudio compatível: {0}", "Choisissez un fichier PNG ou audio pris en charge : {0}", "Wählen Sie eine PNG- oder unterstützte Audiodatei: {0}"),
    BlankProjectName => ("Project name cannot be blank.", "El nombre del proyecto no puede estar vacío.", "O nome do projeto não pode ficar em branco.", "Le nom du projet ne peut pas être vide.", "Der Projektname darf nicht leer sein."),
    CaptureRuntimeStderrFailed => ("Could not capture nova_runtime stderr.", "No se pudo capturar la salida de error de nova_runtime.", "Não foi possível capturar a saída de erro do nova_runtime.", "Impossible de capturer la sortie d’erreur de nova_runtime.", "Die Fehlerausgabe von nova_runtime konnte nicht erfasst werden."),
    CaptureRuntimeStdoutFailed => ("Could not capture nova_runtime stdout.", "No se pudo capturar la salida estándar de nova_runtime.", "Não foi possível capturar a saída padrão do nova_runtime.", "Impossible de capturer la sortie standard de nova_runtime.", "Die Standardausgabe von nova_runtime konnte nicht erfasst werden."),
    ConnectNodeToSelf => ("Cannot connect a node to itself", "No se puede conectar un nodo consigo mismo", "Não é possível conectar um nó a si mesmo", "Impossible de relier un nœud à lui-même", "Ein Knoten kann nicht mit sich selbst verbunden werden"),
    CouldNotCheckPath => ("Could not check {0}: {1}", "No se pudo comprobar {0}: {1}", "Não foi possível verificar {0}: {1}", "Impossible de vérifier {0} : {1}", "{0} konnte nicht geprüft werden: {1}"),
    CouldNotCreatePath => ("Could not create {0}: {1}", "No se pudo crear {0}: {1}", "Não foi possível criar {0}: {1}", "Impossible de créer {0} : {1}", "{0} konnte nicht erstellt werden: {1}"),
    CouldNotDeletePath => ("Could not delete {0}: {1}", "No se pudo eliminar {0}: {1}", "Não foi possível excluir {0}: {1}", "Impossible de supprimer {0} : {1}", "{0} konnte nicht gelöscht werden: {1}"),
    CouldNotLoadPath => ("Could not load {0}: {1}", "No se pudo cargar {0}: {1}", "Não foi possível carregar {0}: {1}", "Impossible de charger {0} : {1}", "{0} konnte nicht geladen werden: {1}"),
    CouldNotOpenPath => ("Could not open {0}: {1}", "No se pudo abrir {0}: {1}", "Não foi possível abrir {0}: {1}", "Impossible d’ouvrir {0} : {1}", "{0} konnte nicht geöffnet werden: {1}"),
    CouldNotReadPath => ("Could not read {0}: {1}", "No se pudo leer {0}: {1}", "Não foi possível ler {0}: {1}", "Impossible de lire {0} : {1}", "{0} konnte nicht gelesen werden: {1}"),
    CouldNotResolvePath => ("Could not resolve {0}: {1}", "No se pudo resolver la ruta {0}: {1}", "Não foi possível resolver o caminho {0}: {1}", "Impossible de résoudre le chemin {0} : {1}", "Der Pfad {0} konnte nicht aufgelöst werden: {1}"),
    CouldNotSavePath => ("Could not save {0}: {1}", "No se pudo guardar {0}: {1}", "Não foi possível salvar {0}: {1}", "Impossible d’enregistrer {0} : {1}", "{0} konnte nicht gespeichert werden: {1}"),
    CouldNotWritePath => ("Could not write {0}: {1}", "No se pudo escribir en {0}: {1}", "Não foi possível gravar em {0}: {1}", "Impossible d’écrire dans {0} : {1}", "In {0} konnte nicht geschrieben werden: {1}"),
    DisconnectOccupiedPort => ("Disconnect the existing wire from the occupied port first", "Desconecta primero el cable del puerto ocupado", "Desconecte primeiro o fio da porta ocupada", "Déconnectez d’abord le fil du port occupé", "Trennen Sie zuerst die Verbindung am belegten Anschluss"),
    EnterProjectDirectory => ("Enter a directory for the project.", "Introduce una carpeta para el proyecto.", "Informe uma pasta para o projeto.", "Saisissez un dossier pour le projet.", "Geben Sie einen Ordner für das Projekt ein."),
    EnterProjectPath => ("Enter a project directory or project.ron path.", "Introduce la carpeta del proyecto o la ruta a project.ron.", "Informe a pasta do projeto ou o caminho para project.ron.", "Saisissez le dossier du projet ou le chemin vers project.ron.", "Geben Sie den Projektordner oder den Pfad zu project.ron ein."),
    EntrySceneNotFound => ("Entry scene not found: {0}", "No se encontró la escena inicial: {0}", "Cena inicial não encontrada: {0}", "Scène de démarrage introuvable : {0}", "Startszene nicht gefunden: {0}"),
    EntrySceneOutsideScenes => ("Entry scene must stay under scenes/: {0}", "La escena inicial debe estar dentro de scenes/: {0}", "A cena inicial deve ficar dentro de scenes/: {0}", "La scène de démarrage doit rester dans scenes/ : {0}", "Die Startszene muss unter scenes/ liegen: {0}"),
    ExportProjectMissing => ("No project.ron found. Save the scene under a project’s scenes/ directory.", "No se encontró project.ron. Guarda la escena en la carpeta scenes/ de un proyecto.", "O arquivo project.ron não foi encontrado. Salve a cena na pasta scenes/ de um projeto.", "Fichier project.ron introuvable. Enregistrez la scène dans le dossier scenes/ d’un projet.", "project.ron wurde nicht gefunden. Speichern Sie die Szene im Ordner scenes/ eines Projekts."),
    ExportSceneChanged => ("The scene changed on disk. Reopen or save it before exporting.", "La escena cambió en el disco. Vuelve a abrirla o guárdala antes de exportar.", "A cena foi alterada no disco. Reabra ou salve a cena antes de exportar.", "La scène a changé sur le disque. Rouvrez-la ou enregistrez-la avant l’exportation.", "Die Szene wurde auf dem Datenträger geändert. Öffnen oder speichern Sie sie vor dem Export erneut."),
    ExportScenePath => ("{0} must be a .ron scene under {1}/scenes/.", "{0} debe ser una escena .ron dentro de {1}/scenes/.", "{0} deve ser uma cena .ron em {1}/scenes/.", "{0} doit être une scène .ron dans {1}/scenes/.", "{0} muss eine .ron-Szene unter {1}/scenes/ sein."),
    ExportStarted => ("Starting export to {0}", "Iniciando la exportación a {0}", "Iniciando a exportação para {0}", "Début de l’exportation vers {0}", "Export nach {0} wird gestartet"),
    ExporterExited => ("nova_export exited with {0}: {1}", "nova_export terminó con {0}: {1}", "nova_export foi encerrado com {0}: {1}", "nova_export s’est arrêté avec le statut {0} : {1}", "nova_export wurde mit Status {0} beendet: {1}"),
    GraphFileExtension => ("Expected a file name ending in {0}", "Se esperaba un nombre de archivo que terminara en {0}", "Esperava-se um nome de arquivo terminado em {0}", "Le nom du fichier doit se terminer par {0}", "Der Dateiname muss auf {0} enden"),
    GraphDuplicateNode => ("duplicate node ID {0}", "ID de nodo duplicado: {0}", "ID de nó duplicado: {0}", "Identifiant de nœud en double : {0}", "Doppelte Knoten-ID {0}"),
    GraphDuplicateEvent => ("nodes {0} and {1} define the same event", "los nodos {0} y {1} definen el mismo evento", "os nós {0} e {1} definem o mesmo evento", "les nœuds {0} et {1} définissent le même événement", "die Knoten {0} und {1} definieren dasselbe Ereignis"),
    GraphNonFiniteNumber => ("node {0} has a non-finite numeric literal", "el nodo {0} contiene un literal numérico no finito", "o nó {0} contém um literal numérico não finito", "le nœud {0} contient un littéral numérique non fini", "Knoten {0} enthält ein nicht endliches Zahlenliteral"),
    GraphInvalidRpgFields => ("node {0} has invalid RPG fields", "el nodo {0} contiene campos RPG no válidos", "o nó {0} contém campos de RPG inválidos", "le nœud {0} contient des champs RPG non valides", "Knoten {0} enthält ungültige RPG-Felder"),
    GraphMissingNode => ("connection references missing node {0}", "la conexión hace referencia al nodo inexistente {0}", "a conexão faz referência ao nó inexistente {0}", "la connexion référence le nœud manquant {0}", "die Verbindung verweist auf den fehlenden Knoten {0}"),
    GraphTypeMismatch => ("cannot connect {0} ({1}) to {2} ({3})", "no se puede conectar {0} ({1}) a {2} ({3})", "não é possível conectar {0} ({1}) a {2} ({3})", "impossible de relier {0} ({1}) à {2} ({3})", "{0} ({1}) kann nicht mit {2} ({3}) verbunden werden"),
    GraphMultipleDataInputs => ("multiple connections to data input {0}", "varias conexiones a la entrada de datos {0}", "várias conexões com a entrada de dados {0}", "plusieurs connexions vers l’entrée de données {0}", "mehrere Verbindungen zum Dateneingang {0}"),
    GraphMultipleFlowOutputs => ("multiple connections from flow output {0}", "varias conexiones desde la salida de flujo {0}", "várias conexões a partir da saída de fluxo {0}", "plusieurs connexions depuis la sortie de flux {0}", "mehrere Verbindungen vom Ablaufausgang {0}"),
    GraphMissingDataInput => ("unconnected data input {0}", "entrada de datos sin conectar {0}", "entrada de dados não conectada {0}", "entrée de données non connectée {0}", "nicht verbundener Dateneingang {0}"),
    GraphCycle => ("graph contains a cycle", "el grafo contiene un ciclo", "o grafo contém um ciclo", "le graphe contient un cycle", "der Graph enthält einen Zyklus"),
    GraphUpdateDataInStart => ("node {0} requires OnUpdate.dt but can execute from OnStart", "el nodo {0} necesita OnUpdate.dt, pero puede ejecutarse desde OnStart", "o nó {0} precisa de OnUpdate.dt, mas pode ser executado a partir de OnStart", "le nœud {0} nécessite OnUpdate.dt, mais peut s’exécuter depuis OnStart", "Knoten {0} benötigt OnUpdate.dt, kann aber von OnStart ausgeführt werden"),
    IncompatibleGraphPorts => ("Cannot connect {0} to {1}: the port types do not match", "No se puede conectar {0} a {1}: los tipos de puerto no coinciden", "Não é possível conectar {0} a {1}: os tipos de porta não correspondem", "Impossible de relier {0} à {1} : les types de port diffèrent", "{0} kann nicht mit {1} verbunden werden: Die Anschlusstypen stimmen nicht überein"),
    InvalidAudioClip => ("AudioSource clip: {0}", "Clip de la fuente de audio: {0}", "Clipe da fonte de áudio: {0}", "Clip de la source audio : {0}", "Clip der Audioquelle: {0}"),
    InvalidEntryScene => ("Invalid entry scene {0}: expected a .ron scene under scenes/ with a portable ASCII path.", "Escena inicial no válida {0}: se esperaba una escena .ron dentro de scenes/ con una ruta ASCII portátil.", "Cena inicial inválida {0}: esperava-se uma cena .ron em scenes/ com um caminho ASCII portátil.", "Scène de démarrage non valide {0} : une scène .ron dans scenes/ avec un chemin ASCII portable est attendue.", "Ungültige Startszene {0}: Erwartet wird eine .ron-Szene unter scenes/ mit einem portablen ASCII-Pfad."),
    InvalidLegacySpritePath => ("Legacy sprite path {0} must be relative to the scene directory and cannot contain parent traversal (..).", "La ruta antigua del sprite {0} debe ser relativa a la carpeta de la escena y no puede incluir referencias a la carpeta superior (..).", "O caminho antigo do sprite {0} deve ser relativo à pasta da cena e não pode conter referências à pasta superior (..).", "L’ancien chemin du sprite {0} doit être relatif au dossier de la scène et ne peut pas remonter au dossier parent (..).", "Der alte Sprite-Pfad {0} muss relativ zum Szenenordner sein und darf keine Verweise auf übergeordnete Ordner (..) enthalten."),
    InvalidScriptPath => ("Script path must be a scene-relative .rhai or .vscript.ron file (use /).", "La ruta del script debe apuntar a un archivo .rhai o .vscript.ron y ser relativa a la escena (usa /).", "O caminho do script deve apontar para um arquivo .rhai ou .vscript.ron e ser relativo à cena (use /).", "Le chemin du script doit désigner un fichier .rhai ou .vscript.ron, être relatif à la scène et utiliser /.", "Der Skriptpfad muss auf eine .rhai- oder .vscript.ron-Datei zeigen, relativ zur Szene sein und / verwenden."),
    InvalidProjectManifest => ("Invalid project manifest {0}: {1}", "Manifiesto del proyecto no válido {0}: {1}", "Manifesto do projeto inválido {0}: {1}", "Manifeste de projet non valide {0} : {1}", "Ungültiges Projektmanifest {0}: {1}"),
    LaunchRuntimeFailed => ("Could not launch {0}: {1}", "No se pudo iniciar {0}: {1}", "Não foi possível iniciar {0}: {1}", "Impossible de lancer {0} : {1}", "{0} konnte nicht gestartet werden: {1}"),
    NoFreeNodeIds => ("No free node IDs", "No quedan ID de nodo disponibles", "Não há IDs de nós disponíveis", "Aucun identifiant de nœud disponible", "Keine freien Knoten-IDs verfügbar"),
    OpenedProject => ("Opened project {0} at {1}", "Se abrió el proyecto {0} en {1}", "Projeto {0} aberto em {1}", "Projet {0} ouvert dans {1}", "Projekt {0} unter {1} geöffnet"),
    PathAlreadyExists => ("{0} already exists.", "{0} ya existe.", "{0} já existe.", "{0} existe déjà.", "{0} ist bereits vorhanden."),
    PlayingScene => ("Playing scene: {0}", "Reproduciendo escena: {0}", "Executando a cena: {0}", "Lecture de la scène : {0}", "Szene wird abgespielt: {0}"),
    ProjectDirectoryNotFound => ("Project directory not found: {0}", "No se encontró la carpeta del proyecto: {0}", "Pasta do projeto não encontrada: {0}", "Dossier du projet introuvable : {0}", "Projektordner nicht gefunden: {0}"),
    ReadRuntimeStreamFailed => ("Could not read nova_runtime {0}: {1}", "No se pudo leer el flujo {0} de nova_runtime: {1}", "Não foi possível ler o fluxo {0} de nova_runtime: {1}", "Impossible de lire le flux {0} de nova_runtime : {1}", "Der Ausgabestrom {0} von nova_runtime konnte nicht gelesen werden: {1}"),
    RunToolFailed => ("Could not run {0}: {1}", "No se pudo ejecutar {0}: {1}", "Não foi possível executar {0}: {1}", "Impossible d’exécuter {0} : {1}", "{0} konnte nicht ausgeführt werden: {1}"),
    RuntimeExited => ("nova_runtime exited with {0}; see the Console.", "nova_runtime terminó con {0}; consulta la consola.", "nova_runtime foi encerrado com {0}; consulte o console.", "nova_runtime s’est arrêté avec le statut {0} ; consultez la console.", "nova_runtime wurde mit Status {0} beendet. Weitere Informationen stehen in der Konsole."),
    RuntimeStatusCheckFailed => ("Could not check nova_runtime: {0}", "No se pudo consultar el estado de nova_runtime: {0}", "Não foi possível verificar o estado do nova_runtime: {0}", "Impossible de vérifier l’état de nova_runtime : {0}", "Der Status von nova_runtime konnte nicht geprüft werden: {0}"),
    SaveRecentProjectsFailed => ("Could not save recent projects at {0}: {1}", "No se pudieron guardar los proyectos recientes en {0}: {1}", "Não foi possível salvar os projetos recentes em {0}: {1}", "Impossible d’enregistrer les projets récents dans {0} : {1}", "Zuletzt verwendete Projekte konnten nicht in {0} gespeichert werden: {1}"),
    SaveSceneBeforeExport => ("Save the current scene before exporting.", "Guarda la escena actual antes de exportar.", "Salve a cena atual antes de exportar.", "Enregistrez la scène actuelle avant l’exportation.", "Speichern Sie die aktuelle Szene vor dem Export."),
    SelectEntityFirst => ("Select an entity first.", "Selecciona primero una entidad.", "Selecione uma entidade primeiro.", "Sélectionnez d’abord une entité.", "Wählen Sie zuerst eine Entität aus."),
    StartExportWorkerFailed => ("Could not start the export worker: {0}", "No se pudo iniciar el proceso de exportación: {0}", "Não foi possível iniciar a tarefa de exportação: {0}", "Impossible de démarrer la tâche d’exportation : {0}", "Der Export-Thread konnte nicht gestartet werden: {0}"),
    StartRuntimeLogReaderFailed => ("Could not start a nova_runtime log reader: {0}", "No se pudo iniciar el lector de registros de nova_runtime: {0}", "Não foi possível iniciar o leitor de logs do nova_runtime: {0}", "Impossible de démarrer le lecteur de journaux de nova_runtime : {0}", "Das Lesen der nova_runtime-Protokolle konnte nicht gestartet werden: {0}"),
    StopPlayBeforeExport => ("Stop Play before exporting. Its temporary scene is inside this project.", "Detén la reproducción antes de exportar. Su escena temporal está dentro de este proyecto.", "Pare a execução antes de exportar. A cena temporária está dentro deste projeto.", "Arrêtez la lecture avant l’exportation. Sa scène temporaire se trouve dans ce projet.", "Stoppen Sie die Wiedergabe vor dem Export. Die temporäre Szene liegt in diesem Projekt."),
    ToolNotFound => ("Could not find {0}. Place it next to nova_editor or on PATH.", "No se encontró {0}. Colócalo junto a nova_editor o en una carpeta de PATH.", "Não foi possível encontrar {0}. Coloque-o ao lado de nova_editor ou em uma pasta do PATH.", "Impossible de trouver {0}. Placez-le à côté de nova_editor ou dans un dossier du PATH.", "{0} wurde nicht gefunden. Legen Sie die Datei neben nova_editor oder in einen Ordner im PATH."),
    UnknownGraphInput => ("Unknown input {0}", "Entrada desconocida {0}", "Entrada desconhecida {0}", "Entrée inconnue {0}", "Unbekannter Eingang {0}"),
    UnknownGraphOutput => ("Unknown output {0}", "Salida desconocida {0}", "Saída desconhecida {0}", "Sortie inconnue {0}", "Unbekannter Ausgang {0}"),
    UnsupportedGraphVersion => ("Unsupported graph version {0}", "Versión de grafo no compatible: {0}", "Versão do grafo incompatível: {0}", "Version du graphe non prise en charge : {0}", "Nicht unterstützte Graphversion: {0}"),
    UnsupportedProjectVersion => ("Unsupported project version {0}; expected {1}.", "Versión de proyecto no compatible: {0}; se esperaba la {1}.", "Versão do projeto incompatível: {0}; esperava-se a versão {1}.", "Version de projet non prise en charge : {0} ; version {1} attendue.", "Nicht unterstützte Projektversion {0}; erwartet wird {1}."),
    WriteAdjacentSnapshotFailed => ("Could not write the Play snapshot beside the scene in {0}: {1}. Relative scripts and textures require a writable scene directory when Play cannot reuse the saved file.", "No se pudo guardar la copia de reproducción junto a la escena en {0}: {1}. Los scripts y texturas con rutas relativas requieren permiso de escritura en la carpeta de la escena cuando no se puede reutilizar el archivo guardado.", "Não foi possível gravar a cópia de execução ao lado da cena em {0}: {1}. Scripts e texturas com caminhos relativos exigem permissão de gravação na pasta da cena quando o arquivo salvo não pode ser reutilizado.", "Impossible d’enregistrer la copie de lecture à côté de la scène dans {0} : {1}. Les scripts et textures à chemin relatif nécessitent un dossier de scène accessible en écriture si le fichier enregistré ne peut pas être réutilisé.", "Die Wiedergabekopie konnte nicht neben der Szene in {0} gespeichert werden: {1}. Skripte und Texturen mit relativen Pfaden benötigen einen beschreibbaren Szenenordner, wenn die gespeicherte Datei nicht wiederverwendet werden kann."),
    WriteExportManifestFailed => ("Could not write a temporary export manifest: {0}", "No se pudo escribir un manifiesto temporal para la exportación: {0}", "Não foi possível gravar um manifesto temporário para exportação: {0}", "Impossible d’écrire un manifeste d’exportation temporaire : {0}", "Ein temporäres Exportmanifest konnte nicht geschrieben werden: {0}"),
    WritePlaySnapshotFailed => ("Could not write the temporary Play snapshot: {0}", "No se pudo escribir la copia temporal de reproducción: {0}", "Não foi possível gravar a cópia temporária de execução: {0}", "Impossible d’écrire la copie de lecture temporaire : {0}", "Die temporäre Wiedergabekopie konnte nicht geschrieben werden: {0}"),
    PlaybackStopped => ("Stopped scene playback", "Reproducción de la escena detenida", "Execução da cena interrompida", "Lecture de la scène arrêtée", "Szenenwiedergabe gestoppt"),
    PlaybackEnded => ("Scene playback ended", "Finalizó la reproducción de la escena", "Execução da cena concluída", "Lecture de la scène terminée", "Szenenwiedergabe beendet"),
    UntitledScene => ("Untitled", "Sin título", "Sem título", "Sans titre", "Unbenannt"),
    PortQuantity => ("qty", "cant.", "qtd.", "qté", "Anz."),
    PortAmount => ("amount", "cantidad", "quantidade", "quantité", "Menge"),
    PortSlot => ("slot", "ranura", "slot", "emplacement", "Speicherplatz"),
    TargetUser => ("User", "Usuario", "Usuário", "Utilisateur", "Anwender"),
    TargetOneAlly => ("One ally", "Un aliado", "Um aliado", "Un allié", "Ein Verbündeter"),
    TargetAllAllies => ("All allies", "Todos los aliados", "Todos os aliados", "Tous les alliés", "Alle Verbündeten"),
    TargetOneEnemy => ("One enemy", "Un enemigo", "Um inimigo", "Un ennemi", "Ein Gegner"),
    TargetAllEnemies => ("All enemies", "Todos los enemigos", "Todos os inimigos", "Tous les ennemis", "Alle Gegner"),
    TilemapSaveOverScene => ("Cannot save tilemap: {0} is the active scene file", "No se puede guardar el mapa de teselas: {0} es el archivo de la escena activa", "Não é possível salvar o mapa de tiles: {0} é o arquivo da cena ativa", "Impossible d’enregistrer la carte de tuiles : {0} est le fichier de la scène active", "Die Kachelkarte kann nicht gespeichert werden: {0} ist die Datei der aktiven Szene"),
    DatabaseSaveOverScene => ("Cannot save RPG database: {0} is the active scene file", "No se puede guardar la base de datos RPG: {0} es el archivo de la escena activa", "Não é possível salvar o banco de dados de RPG: {0} é o arquivo da cena ativa", "Impossible d’enregistrer la base de données RPG : {0} est le fichier de la scène active", "Die RPG-Datenbank kann nicht gespeichert werden: {0} ist die Datei der aktiven Szene"),
    SavedFile => ("Saved {0}", "Guardado: {0}", "Salvo: {0}", "Fichier enregistré : {0}", "Gespeichert: {0}"),
    OpenedFile => ("Opened {0}", "Abierto: {0}", "Aberto: {0}", "Fichier ouvert : {0}", "Geöffnet: {0}"),
    EditorStarted => ("NOVA Editor started", "Se inició NOVA Editor", "NOVA Editor iniciado", "NOVA Editor a démarré", "NOVA Editor gestartet"),
    DefaultActorName => ("Actor {0}", "Personaje {0}", "Personagem {0}", "Personnage {0}", "Charakter {0}"),
    DefaultClassName => ("Class {0}", "Clase {0}", "Classe {0}", "Classe {0}", "Klasse {0}"),
    DefaultSkillName => ("Skill {0}", "Habilidad {0}", "Habilidade {0}", "Compétence {0}", "Fähigkeit {0}"),
    DefaultItemName => ("Item {0}", "Objeto {0}", "Item {0}", "Objet {0}", "Gegenstand {0}"),
    DefaultEnemyName => ("Enemy {0}", "Enemigo {0}", "Inimigo {0}", "Ennemi {0}", "Gegner {0}"),
    DefaultQuestName => ("Quest {0}", "Misión {0}", "Missão {0}", "Quête {0}", "Auftrag {0}"),
    DefaultSwitchName => ("Switch {0}", "Interruptor {0}", "Interruptor {0}", "Interrupteur {0}", "Schalter {0}"),
    DefaultVariableName => ("Variable {0}", "Variable {0}", "Variável {0}", "Variable {0}", "Variable {0}"),
    DefaultDialogueName => ("Dialogue {0}", "Diálogo {0}", "Diálogo {0}", "Dialogue {0}", "Dialog {0}"),
    DefaultLogMessage => ("Hello from NOVA", "Hola desde NOVA", "Olá da NOVA", "Bonjour de NOVA", "Hallo von NOVA"),
    DefaultDialogueText => ("Hello!", "¡Hola!", "Olá!", "Bonjour !", "Hallo!"),
    DefaultChoiceText => ("OK", "Aceptar", "Confirmar", "D’accord", "OK"),
    BundledSampleFallback => ("Could not open {0}: {1}; using the bundled sample", "No se pudo abrir {0}: {1}; se usará el ejemplo incluido", "Não foi possível abrir {0}: {1}; usando o exemplo incluído", "Impossible d’ouvrir {0} : {1} ; l’exemple fourni sera utilisé", "{0} konnte nicht geöffnet werden: {1}; das mitgelieferte Beispiel wird verwendet"),
    LoadViewportAssetsFailed => ("Could not load viewport assets: {0}", "No se pudieron cargar los recursos de la vista de escena: {0}", "Não foi possível carregar os recursos da vista da cena: {0}", "Impossible de charger les ressources de la vue de la scène : {0}", "Die Ressourcen der Szenenansicht konnten nicht geladen werden: {0}"),
    PreviewAssetFailed => ("Could not preview {0}: {1}", "No se pudo previsualizar {0}: {1}", "Não foi possível visualizar {0}: {1}", "Impossible d’afficher un aperçu de {0} : {1}", "Die Vorschau für {0} konnte nicht angezeigt werden: {1}"),
    LoadLayoutFailed => ("Could not load editor layout at {0}: {1}", "No se pudo cargar el diseño del editor desde {0}: {1}", "Não foi possível carregar o layout do editor de {0}: {1}", "Impossible de charger la disposition de l’éditeur depuis {0} : {1}", "Das Editorlayout konnte nicht aus {0} geladen werden: {1}"),
    SaveLayoutFailed => ("Could not save editor layout at {0}: {1}", "No se pudo guardar el diseño del editor en {0}: {1}", "Não foi possível salvar o layout do editor em {0}: {1}", "Impossible d’enregistrer la disposition de l’éditeur dans {0} : {1}", "Das Editorlayout konnte nicht in {0} gespeichert werden: {1}"),
    LoadRecentProjectsFailed => ("Could not load recent projects at {0}: {1}", "No se pudieron cargar los proyectos recientes desde {0}: {1}", "Não foi possível carregar os projetos recentes de {0}: {1}", "Impossible de charger les projets récents depuis {0} : {1}", "Zuletzt verwendete Projekte konnten nicht aus {0} geladen werden: {1}"),
    LoadPreferencesFailed => ("Could not load editor preferences at {0}: {1}", "No se pudieron cargar las preferencias del editor desde {0}: {1}", "Não foi possível carregar as preferências do editor de {0}: {1}", "Impossible de charger les préférences de l’éditeur depuis {0} : {1}", "Die Editoreinstellungen konnten nicht aus {0} geladen werden: {1}"),
    SavePreferencesFailed => ("Could not save editor preferences at {0}: {1}", "No se pudieron guardar las preferencias del editor en {0}: {1}", "Não foi possível salvar as preferências do editor em {0}: {1}", "Impossible d’enregistrer les préférences de l’éditeur dans {0} : {1}", "Die Editoreinstellungen konnten nicht in {0} gespeichert werden: {1}"),
    CharacterStudio => ("Character Studio", "Estudio de personajes", "Estúdio de personagens", "Studio de personnages", "Charakterstudio"),
    CharacterStudioHelp => ("Create a reusable template. Placed characters inherit its sprite and functions.", "Crea una plantilla reutilizable. Los personajes colocados heredan su sprite y sus funciones.", "Crie um modelo reutilizável. Os personagens posicionados herdam seu sprite e suas funções.", "Créez un modèle réutilisable. Les personnages placés héritent de son sprite et de ses fonctions.", "Erstelle eine wiederverwendbare Vorlage. Platzierte Charaktere übernehmen ihr Sprite und ihre Funktionen."),
    NoCharacters => ("No templates yet", "Aún no hay plantillas", "Nenhum modelo ainda", "Aucun modèle pour le moment", "Noch keine Vorlagen"),
    NewCharacter => ("New Character", "Nuevo personaje", "Novo personagem", "Nouveau personnage", "Neuer Charakter"),
    SpritePreview => ("Sprite preview", "Vista previa del sprite", "Prévia do sprite", "Aperçu du sprite", "Sprite-Vorschau"),
    NoSpriteImage => ("No sprite image", "Sin imagen de sprite", "Sem imagem de sprite", "Aucune image de sprite", "Kein Sprite-Bild"),
    UseSpritePng => ("Set Sprite PNG", "Asignar PNG al sprite", "Definir PNG do sprite", "Définir le PNG du sprite", "Sprite-PNG festlegen"),
    CharacterFunctions => ("Custom functions", "Funciones personalizadas", "Funções personalizadas", "Fonctions personnalisées", "Eigene Funktionen"),
    CharacterFunctionsHelp => ("Attach a Rhai or Visual Script file from the scene folder.", "Vincula un archivo Rhai o Visual Script de la carpeta de la escena.", "Vincule um arquivo Rhai ou Visual Script da pasta da cena.", "Joignez un fichier Rhai ou Visual Script du dossier de la scène.", "Verknüpfe eine Rhai- oder Visual-Script-Datei aus dem Szenenordner."),
    AttachFunction => ("Attach script", "Vincular script", "Vincular script", "Joindre un script", "Skript verknüpfen"),
    EditFunction => ("Edit script", "Editar script", "Editar script", "Modifier le script", "Skript bearbeiten"),
    NewRhaiFunction => ("New Rhai script", "Nuevo script Rhai", "Novo script Rhai", "Nouveau script Rhai", "Neues Rhai-Skript"),
    CharacterPlacement => ("Placement", "Colocación", "Posicionamento", "Placement", "Platzierung"),
    SceneOrigin => ("Scene origin", "Origen de la escena", "Origem da cena", "Origine de la scène", "Szenenursprung"),
    PlaceCharacter => ("Place Character", "Colocar personaje", "Posicionar personagem", "Placer le personnage", "Charakter platzieren"),
    CharacterEditFailed => ("Could not update the character: {0}", "No se pudo actualizar el personaje: {0}", "Não foi possível atualizar o personagem: {0}", "Impossible de mettre à jour le personnage : {0}", "Der Charakter konnte nicht aktualisiert werden: {0}"),
    StageStudio => ("Stage / Scenario", "Escenario", "Cenário", "Décor", "Spielschauplatz"),
    StageStudioHelp => ("Each scene has its own stage. Open another scene to switch stages.", "Cada escena tiene su propio escenario. Abre otra escena para cambiar de escenario.", "Cada cena tem seu próprio cenário. Abra outra cena para trocar de cenário.", "Chaque scène a son propre décor. Ouvrez une autre scène pour changer de décor.", "Jede Szene hat ihren eigenen Schauplatz. Öffne zum Wechseln eine andere Szene."),
    CreateStage => ("Create Stage", "Crear escenario", "Criar cenário", "Créer un décor", "Schauplatz erstellen"),
    PreviewStage => ("Fit Stage in View", "Encuadrar escenario", "Enquadrar cenário", "Cadrer le décor", "Schauplatz einpassen"),
    SwitchStage => ("Open Another Stage…", "Abrir otro escenario…", "Abrir outro cenário…", "Ouvrir un autre décor…", "Anderen Schauplatz öffnen…"),
    StageBackground => ("Stage background", "Fondo del escenario", "Fundo do cenário", "Arrière-plan du décor", "Schauplatz-Hintergrund"),
    UseStagePng => ("Set Background PNG", "Asignar PNG de fondo", "Definir PNG de fundo", "Définir le PNG d’arrière-plan", "Hintergrund-PNG festlegen"),
    StageSpawnPoints => ("Spawn points", "Puntos de aparición", "Pontos de surgimento", "Points d’apparition", "Spawnpunkte"),
    StageSpawnHelp => ("Coordinates are relative to the stage center.", "Las coordenadas son relativas al centro del escenario.", "As coordenadas são relativas ao centro do cenário.", "Les coordonnées sont relatives au centre du décor.", "Die Koordinaten beziehen sich auf die Mitte des Schauplatzes."),
    AddSpawnPoint => ("Add spawn point", "Añadir punto de aparición", "Adicionar ponto de surgimento", "Ajouter un point d’apparition", "Spawnpunkt hinzufügen"),
    StageEditFailed => ("Could not update the stage: {0}", "No se pudo actualizar el escenario: {0}", "Não foi possível atualizar o cenário: {0}", "Impossible de mettre à jour le décor : {0}", "Der Schauplatz konnte nicht aktualisiert werden: {0}"),
    PngRequired => ("Choose a PNG image.", "Elige una imagen PNG.", "Escolha uma imagem PNG.", "Choisissez une image PNG.", "Wähle ein PNG-Bild."),
    EnvironmentWorkspace => ("Environment & Workspace", "Entorno y espacio de trabajo", "Ambiente e espaço de trabalho", "Environnement et espace de travail", "Umgebung und Arbeitsbereich"),
    EnvironmentHelp => ("Choose a preset or adjust its colors and light. Changes appear in the viewport.", "Elige un ajuste preestablecido o modifica sus colores y luz. Los cambios se ven en el visor.", "Escolha uma predefinição ou ajuste suas cores e luz. As mudanças aparecem na janela de visualização.", "Choisissez un préréglage ou ajustez ses couleurs et sa lumière. Les changements s’affichent dans la vue.", "Wähle eine Voreinstellung oder passe Farben und Licht an. Änderungen erscheinen im Ansichtsfenster."),
    Atmosphere => ("Atmosphere", "Atmósfera", "Atmosfera", "Atmosphère", "Atmosphäre"),
    AtmosphereDefault => ("Default", "Predeterminada", "Padrão", "Par défaut", "Standard"),
    AtmosphereDay => ("Day", "Día", "Dia", "Jour", "Tag"),
    AtmosphereDusk => ("Dusk", "Atardecer", "Anoitecer", "Crépuscule", "Abenddämmerung"),
    AtmosphereNight => ("Night", "Noche", "Noite", "Nuit", "Nacht"),
    AtmosphereFog => ("Fog", "Niebla", "Neblina", "Brouillard", "Nebel"),
    AtmosphereRain => ("Rain", "Lluvia", "Chuva", "Pluie", "Regen"),
    BackgroundColor => ("Background color", "Color de fondo", "Cor de fundo", "Couleur d’arrière-plan", "Hintergrundfarbe"),
    AmbientTint => ("Ambient tint", "Tinte ambiental", "Tonalidade ambiente", "Teinte ambiante", "Umgebungsfarbton"),
    LightLevel => ("Light level", "Nivel de luz", "Nível de luz", "Niveau d’éclairage", "Lichtstärke"),
    ResetAtmosphere => ("Reset to preset values", "Restablecer los valores preestablecidos", "Restaurar valores predefinidos", "Rétablir les valeurs préréglées", "Voreingestellte Werte wiederherstellen"),
    EnvironmentEditFailed => ("Could not update the environment: {0}", "No se pudo actualizar el entorno: {0}", "Não foi possível atualizar o ambiente: {0}", "Impossible de mettre à jour l’environnement : {0}", "Die Umgebung konnte nicht aktualisiert werden: {0}"),
    Workspace => ("Workspace", "Espacio de trabajo", "Espaço de trabalho", "Espace de travail", "Arbeitsbereich"),
    WorkspaceHelp => ("Drag panel tabs to rearrange the workspace. Editor settings do not affect your game.", "Arrastra las pestañas para reorganizar el espacio de trabajo. Los ajustes del editor no afectan al juego.", "Arraste as abas dos painéis para reorganizar o espaço de trabalho. As configurações do editor não afetam o jogo.", "Glissez les onglets pour réorganiser l’espace de travail. Les réglages de l’éditeur n’affectent pas votre jeu.", "Ziehe die Panel-Tabs, um den Arbeitsbereich neu anzuordnen. Die Editoreinstellungen wirken sich nicht auf dein Spiel aus."),
    EditorTheme => ("Editor theme", "Tema del editor", "Tema do editor", "Thème de l’éditeur", "Editor-Design"),
    ThemeSystem => ("System", "Sistema", "Sistema", "Système", "System"),
    ThemeDark => ("Dark", "Oscuro", "Escuro", "Sombre", "Dunkel"),
    ThemeLight => ("Light", "Claro", "Claro", "Clair", "Hell"),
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
    }

    #[test]
    fn locale_codes_and_native_names_are_unique() {
        assert_eq!(
            Locale::ALL
                .iter()
                .map(Locale::code)
                .collect::<HashSet<_>>()
                .len(),
            5
        );
        assert_eq!(
            Locale::ALL
                .iter()
                .map(Locale::native_name)
                .collect::<HashSet<_>>()
                .len(),
            5
        );
    }

    #[test]
    fn every_locale_round_trips_and_is_saved_immediately() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nova-editor").join("preferences.ron");
        let mut preferences = EditorPreferences::load_from(&path, |_| ());
        for locale in [Locale::Es, Locale::Pt, Locale::Fr, Locale::De, Locale::En] {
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
