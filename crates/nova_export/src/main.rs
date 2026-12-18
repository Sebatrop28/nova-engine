use std::{ffi::OsStr, path::Path, process::ExitCode};

const USAGE: &str = "Usage: nova_export <project.ron> <nova_runtime[.exe]> <output-directory>\n       nova_export --target android <project.ron> <android-config.ron> <output-directory>\n       nova_export --target wasm <project.ron> <output-directory>";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args == [OsStr::new("--help")] || args == [OsStr::new("-h")] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if let [flag, target, project, output] = args.as_slice() {
        if flag == "--target" && target == "wasm" {
            let output = Path::new(output);
            return match nova_export::export_wasm(Path::new(project), output) {
                Ok(_) => {
                    println!(
                        "Generated web project at {}. See README.md to build the game.",
                        output.display()
                    );
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("nova_export: {error}");
                    ExitCode::FAILURE
                }
            };
        }
    }
    if let [flag, target, project, config, output] = args.as_slice() {
        if flag == "--target" && target == "android" {
            let output = Path::new(output);
            return match nova_export::AndroidExportConfig::load(Path::new(config))
                .and_then(|config| nova_export::export_android(Path::new(project), &config, output))
            {
                Ok(_) => {
                    println!(
                        "Generated Android project at {}. See README.md to build the APK.",
                        output.display()
                    );
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("nova_export: {error}");
                    ExitCode::FAILURE
                }
            };
        }
    }
    let [project, runtime, output] = args.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if project == "--target" {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    match nova_export::export(Path::new(project), Path::new(runtime), Path::new(output)) {
        Ok(manifest) => {
            println!(
                "Exported and verified {}. Launch with {}.",
                Path::new(output).display(),
                manifest.launcher
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("nova_export: {error}");
            ExitCode::FAILURE
        }
    }
}
