use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use bevy::prelude::{warn, Resource};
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
    Console => ("Console", "Consola", "Console", "Console", "Konsole"),
    AssetBrowser => ("Asset Browser", "Explorador de recursos", "Navegador de recursos", "Explorateur de ressources", "Ressourcenbrowser"),
    VisualScript => ("Visual Script", "Script visual", "Script visual", "Script visuel", "Visuelles Skript"),
    UnsavedScene => ("Unsaved scene", "Escena sin guardar", "Cena não salva", "Scène non enregistrée", "Ungespeicherte Szene"),
    Dismiss => ("Dismiss", "Ocultar", "Dispensar", "Masquer", "Ausblenden"),
    Cancel => ("Cancel", "Cancelar", "Cancelar", "Annuler", "Abbrechen"),
    Discard => ("Discard", "Descartar", "Descartar", "Ignorer", "Verwerfen"),
    Overwrite => ("Overwrite", "Sobrescribir", "Sobrescrever", "Écraser", "Überschreiben"),
    DiscardAndOpen => ("Discard and Open", "Descartar y abrir", "Descartar e abrir", "Ignorer et ouvrir", "Verwerfen und öffnen"),
    DiscardAndCreate => ("Discard and Create", "Descartar y crear", "Descartar e criar", "Ignorer et créer", "Verwerfen und erstellen"),
    QuitEditor => ("Quit NOVA Editor?", "¿Salir de NOVA Editor?", "Sair do NOVA Editor?", "Quitter NOVA Editor ?", "NOVA Editor beenden?"),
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
        "Click to select · Drag selection to move · Middle/right drag to pan · Scroll to zoom",
        "Clic para seleccionar · Arrastra la selección para moverla · Arrastra con el botón central o derecho para desplazar la vista · Rueda para ampliar o reducir",
        "Clique para selecionar · Arraste a seleção para mover · Arraste com o botão do meio ou direito para deslocar a vista · Role para ajustar o zoom",
        "Cliquez pour sélectionner · Faites glisser la sélection pour la déplacer · Faites glisser avec le bouton central ou droit pour déplacer la vue · Molette pour zoomer",
        "Klicken zum Auswählen · Auswahl ziehen zum Verschieben · Mit mittlerer oder rechter Maustaste die Ansicht ziehen · Mausrad zum Zoomen",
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
    NodePlayAudio => ("PlayAudio", "Reproducir audio", "Reproduzir áudio", "Lire l’audio", "Audio abspielen"),
    NodeStopAudio => ("StopAudio", "Detener audio", "Parar áudio", "Arrêter l’audio", "Audio stoppen"),
    NodeSetAudioVolume => ("SetAudioVolume", "Ajustar volumen", "Ajustar volume", "Régler le volume", "Lautstärke einstellen"),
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
}

#[derive(Deserialize, Serialize)]
struct PreferencesData {
    locale: Locale,
}

#[derive(Deserialize, Serialize)]
enum SavedPreferences {
    V1(PreferencesData),
}

#[derive(Default, Resource)]
pub struct EditorPreferences {
    locale: Locale,
    path: Option<PathBuf>,
}

impl EditorPreferences {
    pub fn load() -> Self {
        config_dir().map_or_else(Self::default, |dir| {
            Self::load_from(&dir.join("preferences.ron"))
        })
    }

    pub fn load_from(path: &Path) -> Self {
        let locale = match fs::read_to_string(path)
            .and_then(|text| ron::from_str(&text).map_err(io::Error::other))
        {
            Ok(SavedPreferences::V1(data)) => data.locale,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Locale::default(),
            Err(error) => {
                warn!(
                    "Could not load editor preferences at {}: {error}",
                    path.display()
                );
                Locale::default()
            }
        };
        Self {
            locale,
            path: Some(path.to_owned()),
        }
    }

    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let text = ron::ser::to_string(&SavedPreferences::V1(PreferencesData {
            locale: self.locale,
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

    pub fn set_locale(&mut self, locale: Locale) {
        self.locale = locale;
        if let Some(path) = &self.path {
            if let Err(error) = self.save_to(path) {
                warn!(
                    "Could not save editor preferences at {}: {error}",
                    path.display()
                );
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
        let mut preferences = EditorPreferences::load_from(&path);
        for locale in [Locale::Es, Locale::Pt, Locale::Fr, Locale::De, Locale::En] {
            preferences.set_locale(locale);
            let loaded = EditorPreferences::load_from(&path);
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
        assert_eq!(EditorPreferences::load_from(&path).locale(), Locale::En);
        fs::write(&path, "V1(locale: Broken)").unwrap();
        let mut preferences = EditorPreferences::load_from(&path);
        assert_eq!(preferences.locale(), Locale::En);
        preferences.set_locale(Locale::De);
        assert_eq!(EditorPreferences::load_from(&path).locale(), Locale::De);
    }
}
