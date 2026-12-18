use std::{ffi::OsStr, path::Path, process::ExitCode};

const USAGE: &str = "Usage: nova_export <project.ron> <nova_runtime[.exe]> <output-directory>";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args == [OsStr::new("--help")] || args == [OsStr::new("-h")] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let [project, runtime, output] = args.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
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
