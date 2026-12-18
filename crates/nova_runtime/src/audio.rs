#[cfg(not(target_arch = "wasm32"))]
use crate::imported_path;
use bevy::{
    asset::{AssetPath, AssetServer},
    audio::{
        AudioPlayer, AudioSink, AudioSinkPlayback, AudioSource as BevyAudioSource, GlobalVolume,
        PlaybackSettings, Volume,
    },
    prelude::*,
};
use nova_assets::{AssetId, AssetKind};
use nova_core::{AudioSource, EntityId, Scene};
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[derive(Default, Resource)]
pub(crate) struct AudioAssets(HashMap<EntityId, AssetPath<'static>>);

impl AudioAssets {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resolve(scene: &Scene, root: &Path) -> Result<Self, String> {
        let mut registry = None;
        Self::resolve_with(scene, |id, kind| {
            imported_path(&mut registry, root, id, kind)
        })
    }

    pub(crate) fn resolve_with(
        scene: &Scene,
        mut imported: impl FnMut(&AssetId, AssetKind) -> Result<AssetPath<'static>, String>,
    ) -> Result<Self, String> {
        let sources = scene
            .entities()
            .iter()
            .filter_map(|entity| Some((entity.id(), entity.audio_source.as_ref()?)));
        let mut paths = HashMap::new();
        for (entity, source) in sources {
            let path = imported(&source.asset_id, AssetKind::Audio)
                .map_err(|error| format!("audio source on entity {entity} {error}"))?;
            paths.insert(entity, path);
        }
        Ok(Self(paths))
    }

    pub(crate) fn playback(&self, entity: EntityId, source: &AudioSource) -> AudioPlayback {
        AudioPlayback {
            path: self.0.get(&entity).cloned(),
            looping: source.looping,
            playing: source.autoplay,
            volume: source.volume,
            restart: false,
        }
    }
}

#[derive(Component)]
pub(crate) struct AudioPlayback {
    path: Option<AssetPath<'static>>,
    looping: bool,
    pub(crate) playing: bool,
    pub(crate) volume: f32,
    restart: bool,
}

type ChangedSources<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut AudioPlayback,
        Option<&'static mut PlaybackSettings>,
        Option<&'static mut AudioSink>,
    ),
    Changed<AudioPlayback>,
>;

impl AudioPlayback {
    pub(crate) fn play(&mut self) {
        self.playing = true;
        self.restart = true;
    }

    pub(crate) fn stop(&mut self) {
        self.playing = false;
        self.restart = false;
    }
}

pub(crate) fn sync_audio(
    mut commands: Commands,
    server: Option<Res<AssetServer>>,
    global_volume: Option<Res<GlobalVolume>>,
    mut sources: ChangedSources,
) {
    let Some(server) = server else {
        return;
    };
    for (entity, mut playback, settings, sink) in &mut sources {
        let mut target = commands.entity(entity);
        if !playback.playing {
            target.remove::<(AudioPlayer<BevyAudioSource>, PlaybackSettings, AudioSink)>();
            continue;
        }
        let volume = Volume::Linear(playback.volume);
        if let Some(mut settings) = settings.filter(|_| !playback.restart) {
            settings.volume = volume;
            if let Some(mut sink) = sink {
                sink.set_volume(
                    volume
                        * global_volume
                            .as_ref()
                            .map_or(Volume::Linear(1.0), |global| global.volume),
                );
            }
        } else if let Some(path) = &playback.path {
            let settings = if playback.looping {
                PlaybackSettings::LOOP
            } else {
                PlaybackSettings::ONCE
            };
            target.remove::<AudioSink>().insert((
                AudioPlayer::new(server.load(path.clone())),
                settings.with_volume(volume),
            ));
            playback.restart = false;
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use bevy::audio::{AudioLoader, Decodable, PlaybackMode};
    use nova_assets::{AssetMetadata, AssetRegistry, AudioFormat};

    const WAV: &[u8] = include_bytes!("../../../assets/audio/chime.wav");
    const SCENE: &str = include_str!("../../../assets/scenes/audio.ron");

    fn assets_root() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"))
    }

    #[test]
    fn resolves_imported_wav_and_decodes_pcm() {
        let scene = Scene::from_ron(SCENE).unwrap();
        let entity = &scene.entities()[0];
        let registry = AssetRegistry::load_imported_dir(assets_root()).unwrap();
        let record = registry
            .get(&entity.audio_source.as_ref().unwrap().asset_id)
            .unwrap();
        assert_eq!(record.kind, AssetKind::Audio);
        assert_eq!(
            record.metadata,
            AssetMetadata::Audio {
                format: AudioFormat::Wav,
                byte_len: WAV.len() as u64
            },
        );
        let resolved = AudioAssets::resolve(&scene, assets_root()).unwrap();
        assert_eq!(
            resolved.0[&entity.id()],
            AssetPath::from("imported://audio/chime.wav")
        );
        let audio = BevyAudioSource { bytes: WAV.into() };
        assert!(audio.decoder().any(|sample| sample != 0));
    }

    #[test]
    fn scenes_without_audio_do_not_require_an_asset_root() {
        let scene = Scene::new("Silent");
        let root = assets_root().join("does-not-exist");
        assert!(AudioAssets::resolve(&scene, &root).unwrap().0.is_empty());
    }

    #[test]
    fn rejects_missing_and_wrong_kind_even_when_autoplay_is_disabled() {
        let mut scene = Scene::new("Invalid audio");
        let entity = scene.spawn("Chime", None).unwrap();
        for (id, reason) in [
            ("missing-chime", "missing asset"),
            ("orbital-relay-patch", "non-audio asset"),
        ] {
            *scene.audio_source_mut(entity).unwrap() = Some(AudioSource {
                asset_id: AssetId::new(id).unwrap(),
                autoplay: false,
                looping: false,
                volume: 1.0,
            });
            let error = AudioAssets::resolve(&scene, assets_root()).err().unwrap();
            assert_eq!(
                error,
                format!("audio source on entity {entity} references {reason} {id}")
            );
        }
    }

    #[test]
    fn scene_spawns_only_autoplay_players_when_an_asset_server_exists() {
        let mut scene = Scene::from_ron(SCENE).unwrap();
        let once = &scene.entities()[0];
        let mut audio = once.audio_source.clone().unwrap();
        let once_id = once.id();
        audio.looping = true;
        audio.volume = 0.25;
        let looping = scene.spawn("Looping", None).unwrap();
        *scene.audio_source_mut(looping).unwrap() = Some(audio.clone());
        audio.autoplay = false;
        let silent = scene.spawn("Silent", None).unwrap();
        *scene.audio_source_mut(silent).unwrap() = Some(audio);

        let mut headless = crate::headless_app(scene.clone());
        headless.insert_resource(AudioAssets::resolve(&scene, assets_root()).unwrap());
        headless.update();
        let world = headless.world_mut();
        assert_eq!(
            world
                .query::<&AudioPlayer<BevyAudioSource>>()
                .iter(world)
                .count(),
            0
        );

        let mut app = crate::headless_app(scene.clone());
        let root = assets_root().to_str().unwrap();
        app.insert_resource(AudioAssets::resolve(&scene, assets_root()).unwrap())
            .register_asset_source(
                crate::IMPORTED_SOURCE,
                bevy::asset::io::AssetSource::build().with_reader(
                    bevy::asset::io::AssetSource::get_default_reader(root.into()),
                ),
            )
            .add_plugins(AssetPlugin::default())
            .init_asset::<BevyAudioSource>()
            .init_asset_loader::<AudioLoader>()
            .update();
        let world = app.world_mut();
        let mut players =
            world.query::<(&Name, &AudioPlayer<BevyAudioSource>, &PlaybackSettings)>();
        let players: HashMap<_, _> = players
            .iter(world)
            .map(|(name, player, settings)| {
                let path = player.0.path().unwrap();
                assert_eq!(path, &AssetPath::from("imported://audio/chime.wav"));
                assert!(!settings.spatial);
                (name.as_str(), *settings)
            })
            .collect();
        assert_eq!(players.len(), 2);
        let once = scene.entity(once_id).unwrap();
        let settings = players[once.name.as_str()];
        assert!(matches!(settings.mode, PlaybackMode::Once));
        assert_eq!(
            settings.volume,
            Volume::Linear(once.audio_source.as_ref().unwrap().volume)
        );
        assert!(matches!(players["Looping"].mode, PlaybackMode::Loop));
        assert_eq!(players["Looping"].volume, Volume::Linear(0.25));
    }
}
