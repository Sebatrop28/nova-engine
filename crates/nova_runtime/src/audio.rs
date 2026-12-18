use crate::IMPORTED_SOURCE;
use bevy::{
    asset::{AssetPath, AssetServer},
    audio::{AudioPlayer, AudioSource as BevyAudioSource, PlaybackSettings, Volume},
    prelude::Resource,
};
use nova_assets::{AssetKind, AssetRegistry};
use nova_core::{EntityId, Scene, SceneEntity};
use std::{collections::HashMap, path::Path};

#[derive(Default, Resource)]
pub(crate) struct AudioAssets(HashMap<EntityId, AssetPath<'static>>);

impl AudioAssets {
    pub(crate) fn resolve(scene: &Scene, root: &Path) -> Result<Self, String> {
        let mut sources = scene
            .entities()
            .iter()
            .filter_map(|entity| Some((entity.id(), entity.audio_source.as_ref()?)))
            .peekable();
        if sources.peek().is_none() {
            return Ok(Self::default());
        }

        let registry = AssetRegistry::load_imported_dir(root)
            .map_err(|error| format!("assets directory {}: {error}", root.display()))?;
        let mut paths = HashMap::new();
        for (entity, source) in sources {
            let id = &source.asset_id;
            let record = registry.get(id).ok_or_else(|| {
                format!("audio source on entity {entity} references missing asset {id}")
            })?;
            if record.kind != AssetKind::Audio {
                return Err(format!(
                    "audio source on entity {entity} references non-audio asset {id}"
                ));
            }
            paths.insert(
                entity,
                AssetPath::from_path(Path::new(&record.relative_path))
                    .into_owned()
                    .with_source(IMPORTED_SOURCE),
            );
        }
        Ok(Self(paths))
    }

    pub(crate) fn autoplay(
        &self,
        server: Option<&AssetServer>,
        entity: &SceneEntity,
    ) -> Option<(AudioPlayer<BevyAudioSource>, PlaybackSettings)> {
        let server = server?;
        let source = entity
            .audio_source
            .as_ref()
            .filter(|source| source.autoplay)?;
        let path = self.0.get(&entity.id())?;
        let settings = if source.looping {
            PlaybackSettings::LOOP
        } else {
            PlaybackSettings::ONCE
        };
        Some((
            AudioPlayer::new(server.load(path.clone())),
            settings.with_volume(Volume::Linear(source.volume)),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        audio::{AudioLoader, Decodable, PlaybackMode},
        prelude::*,
    };
    use nova_assets::{AssetId, AssetMetadata, AudioFormat};
    use nova_core::AudioSource;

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
                IMPORTED_SOURCE,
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
