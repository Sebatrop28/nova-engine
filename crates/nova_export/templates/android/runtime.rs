use bevy::asset::io::{file::FileAssetReader, AssetSourceBuilder};

pub(super) fn file_source(source: AssetSourceBuilder, root: &str) -> AssetSourceBuilder {
    let root = root.to_owned();
    source.with_reader(move || Box::new(FileAssetReader::new(&root)))
}

#[cfg(target_os = "android")]
mod activity {
    use crate::{run, Args};
    use bevy::{android::ANDROID_APP, prelude::bevy_main};
    use std::{ffi::CString, fs, io, path::PathBuf};

    include!("packaged.rs");

    #[bevy_main]
    fn main() {
        match extract_project() {
            Ok(root) => {
                if let Err(error) = run(Args {
                    scene: Some(root.join(ENTRY_SCENE)),
                    assets: Some(root.join(ASSETS_DIR)),
                    save_root: root.parent().map(PathBuf::from),
                    project: Some(root),
                    ..Args::default()
                }) {
                    eprintln!("nova_runtime: {error}");
                }
            }
            Err(error) => eprintln!("nova_runtime: could not extract APK assets: {error}"),
        }
    }

    fn extract_project() -> io::Result<PathBuf> {
        let app = ANDROID_APP.get().expect("Android activity was not initialized");
        let root = app
            .internal_data_path()
            .ok_or_else(|| io::Error::other("no Android internal data directory"))?
            .join("nova-bundled-project");
        match fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        fs::create_dir_all(root.join(ASSETS_DIR))?;
        let manager = app.asset_manager();
        for relative in FILES {
            let name = CString::new(*relative)?;
            let mut asset = manager
                .open(&name)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, *relative))?;
            let destination = root.join(relative);
            fs::create_dir_all(destination.parent().expect("asset has a parent"))?;
            io::copy(&mut asset, &mut fs::File::create(destination)?)?;
        }
        Ok(root)
    }
}
