use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let code = match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    };
    std::process::exit(code);
}

fn run() -> Result<i32, String> {
    let executable =
        env::current_exe().map_err(|error| format!("cannot locate victory.exe: {error}"))?;
    let directory = executable
        .parent()
        .ok_or_else(|| "victory.exe has no parent directory".to_owned())?;

    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let sibling = target_executable_name(&args);
    let target = directory.join(sibling);
    if !target.is_file() {
        return Err(format!(
            "required runtime executable is missing: {}",
            target.display()
        ));
    }

    let mut command = Command::new(&target);
    command.args(&args);

    if sibling == "darner.exe" {
        configure_darner_dirs(
            &mut command,
            env::var_os("DARNER_HOME").filter(|value| !value.is_empty()),
            env::var_os("DARNER_CACHE_DIR").filter(|value| !value.is_empty()),
            env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()),
        )?;
    }

    let status = command
        .status()
        .map_err(|error| format!("failed to start {}: {error}", target.display()))?;
    Ok(status.code().unwrap_or(1))
}

fn target_executable_name(args: &[OsString]) -> &'static str {
    let is_hlsl_compile = args.first().and_then(|arg| arg.to_str()) == Some("shader")
        && args.get(1).and_then(|arg| arg.to_str()) == Some("compile");
    if is_hlsl_compile {
        "gta6-runner-tools.exe"
    } else {
        "darner.exe"
    }
}

fn configure_darner_dirs(
    command: &mut Command,
    home: Option<OsString>,
    cache: Option<OsString>,
    local_app_data: Option<OsString>,
) -> Result<(), String> {
    command
        .env_remove("DARNER_HOME_PICKED")
        .env_remove("DARNER_CACHE_DIR_PICKED");

    if home.is_some() && cache.is_some() {
        return Ok(());
    }

    let local_app_data = local_app_data.ok_or_else(|| {
        "LOCALAPPDATA is not set; set DARNER_HOME and DARNER_CACHE_DIR explicitly".to_owned()
    })?;
    let root = PathBuf::from(local_app_data).join("GTA6Runner");
    if home.is_none() {
        command.env("DARNER_HOME", root.join("data"));
    }
    if cache.is_none() {
        command.env("DARNER_CACHE_DIR", root.join("cache"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{configure_darner_dirs, target_executable_name};
    use std::ffi::OsString;
    use std::process::Command;

    #[test]
    fn forwards_launcher_run_to_darner() {
        let args = ["run", r"C:\Game\game.exe", "--execute"]
            .into_iter()
            .map(OsString::from)
            .collect::<Vec<_>>();
        assert_eq!(target_executable_name(&args), "darner.exe");
    }

    #[test]
    fn keeps_hlsl_compile_available_through_launcher_binary() {
        let args = ["shader", "compile", "--input", "source.hlsl"]
            .into_iter()
            .map(OsString::from)
            .collect::<Vec<_>>();
        assert_eq!(target_executable_name(&args), "gta6-runner-tools.exe");
    }

    #[test]
    fn isolates_default_data_and_cache_from_standalone_darner() {
        let mut command = Command::new("darner.exe");
        configure_darner_dirs(
            &mut command,
            None,
            None,
            Some(OsString::from(r"C:\Users\player\AppData\Local")),
        )
        .unwrap();
        let environment = command
            .get_envs()
            .filter_map(|(key, value)| value.map(|value| (key.to_owned(), value.to_owned())))
            .collect::<Vec<_>>();
        assert!(environment.contains(&(
            OsString::from("DARNER_HOME"),
            OsString::from(r"C:\Users\player\AppData\Local\GTA6Runner\data")
        )));
        assert!(environment.contains(&(
            OsString::from("DARNER_CACHE_DIR"),
            OsString::from(r"C:\Users\player\AppData\Local\GTA6Runner\cache")
        )));
    }
}
