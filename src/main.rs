use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

#[derive(Clone, Debug, Default)]
struct TimingSummary {
    count: usize,
    total_ms: f64,
    values: Vec<f64>,
}

impl TimingSummary {
    fn push(&mut self, value: f64) {
        self.count += 1;
        self.total_ms += value;
        self.values.push(value);
    }

    fn report(&self, name: &str) {
        if self.values.is_empty() {
            println!("{name}: no samples");
            return;
        }

        let mut sorted = self.values.clone();
        sorted.sort_by(f64::total_cmp);
        let p95_index = ((sorted.len() as f64 * 0.95).ceil() as usize)
            .saturating_sub(1)
            .min(sorted.len() - 1);
        println!(
            "{name}: samples={} mean_ms={:.3} p95_ms={:.3} max_ms={:.3}",
            self.count,
            self.total_ms / self.count as f64,
            sorted[p95_index],
            sorted[sorted.len() - 1]
        );
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("probe") => probe(),
        Some("shader") => compile_fixture_shader(),
        Some("gpu-probe") => run_gpu_probe(),
        Some("run") => reject_game_launch(args),
        Some("log-summary") => {
            let path = args
                .next()
                .ok_or_else(|| "usage: latency-prototype log-summary <darner-log>".to_owned())?;
            summarize_log(Path::new(&path))
        }
        Some("priority-probe") => {
            let value = args
                .next()
                .ok_or_else(|| {
                    "usage: latency-prototype priority-probe <normal|above-normal|high>"
                        .to_owned()
                })?;
            launch_priority_probe(&value)
        }
        Some("__priority-child") => {
            let value = args
                .next()
                .ok_or_else(|| "internal priority probe requires a class".to_owned())?;
            set_current_process_priority(&value)
        }
        _ => Err(
            "commands: run <game-exe> --execute, probe, shader, gpu-probe, log-summary <darner-log>, priority-probe <normal|above-normal|high>"
                .to_owned(),
        ),
    }
}

fn reject_game_launch(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let _game_exe = args
        .next()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "usage: victory run <game-exe> --execute".to_owned())?;
    if args.next().as_deref() != Some("--execute") || args.next().is_some() {
        return Err("usage: victory run <game-exe> --execute".to_owned());
    }

    Err(
        "Xbox GDK runtime is not implemented. This feasibility runner accepts the AmericasLauncher command but deliberately does not open or launch the game executable."
            .to_owned(),
    )
}

fn run_gpu_probe() -> Result<(), String> {
    let executable = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("native-probe")
        .join("d3d12_timestamp_probe.exe");
    if !executable.is_file() {
        return Err(
            "D3D12 probe is not built; run scripts\\build-d3d12-probe.ps1 first".to_owned(),
        );
    }

    let status = Command::new(&executable)
        .status()
        .map_err(|error| format!("failed to start {}: {error}", executable.display()))?;
    if !status.success() {
        return Err(format!("D3D12 probe exited with status {status:?}"));
    }
    Ok(())
}

fn launch_priority_probe(value: &str) -> Result<(), String> {
    let executable = env::current_exe().map_err(|error| format!("cannot locate self: {error}"))?;
    let output = Command::new(&executable)
        .args(["__priority-child", value])
        .output()
        .map_err(|error| format!("failed to launch priority probe: {error}"))?;

    if !output.status.success() {
        return Err(format!(
            "priority child failed: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    print!("{}", String::from_utf8_lossy(&output.stdout));
    println!(
        "child_exit_code={}",
        output.status.code().unwrap_or_default()
    );
    Ok(())
}

fn probe() -> Result<(), String> {
    let dxc = find_dxc();
    let d3d12 = system_dll("d3d12.dll");
    let dxgi = system_dll("dxgi.dll");

    println!("prototype=host-feasibility-only");
    println!("game_execution=unsupported");
    println!("game_files_accessed=false");
    println!("end_to_end_latency=not_measured");
    println!(
        "d3d12_runtime={}",
        d3d12.map_or_else(|| "not_found".to_owned(), |path| path.display().to_string())
    );
    println!(
        "dxgi_runtime={}",
        dxgi.map_or_else(|| "not_found".to_owned(), |path| path.display().to_string())
    );
    println!(
        "dxc={}",
        dxc.map_or_else(|| "not_found".to_owned(), |path| path.display().to_string())
    );
    Ok(())
}

fn system_dll(name: &str) -> Option<PathBuf> {
    let system_root = env::var_os("SystemRoot")?;
    let path = PathBuf::from(system_root).join("System32").join(name);
    path.is_file().then_some(path)
}

fn find_dxc() -> Option<PathBuf> {
    if let Some(explicit) = env::var_os("DXC_PATH") {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
    }

    if let Some(path) = env::var_os("PATH") {
        for directory in env::split_paths(&path) {
            let candidate = directory.join("dxc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    let program_files = env::var_os("ProgramFiles(x86)")?;
    let sdk_bin = PathBuf::from(program_files)
        .join("Windows Kits")
        .join("10")
        .join("bin");
    let mut versions = fs::read_dir(sdk_bin)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    versions.sort();
    versions.reverse();

    versions
        .into_iter()
        .map(|version| version.join("x64").join("dxc.exe"))
        .find(|candidate| candidate.is_file())
}

fn compile_fixture_shader() -> Result<(), String> {
    let dxc = find_dxc().ok_or_else(|| {
        "DXC was not found; set DXC_PATH to the Windows SDK x64 dxc.exe".to_owned()
    })?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join("latency_probe.hlsl");
    let output = env::temp_dir().join(format!("gta6-latency-probe-{}.dxil", std::process::id()));

    let start = Instant::now();
    let status = Command::new(&dxc)
        .args(["-T", "ps_6_0", "-E", "main", "-Fo"])
        .arg(&output)
        .arg(&source)
        .status()
        .map_err(|error| format!("failed to start {}: {error}", dxc.display()))?;
    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    if !status.success() {
        if output.is_file() {
            fs::remove_file(&output)
                .map_err(|error| format!("could not remove failed DXIL output: {error}"))?;
        }
        return Err(format!("DXC exited with status {status:?}"));
    }
    let output_size = fs::metadata(&output)
        .map_err(|error| format!("DXC output was not created: {error}"))?
        .len();
    fs::remove_file(&output)
        .map_err(|error| format!("could not remove temporary DXIL output: {error}"))?;

    println!("compiler={}", dxc.display());
    println!("shader=synthetic-fixture");
    println!("compile_wall_ms={elapsed_ms:.3}");
    println!("dxil_bytes={output_size}");
    println!("gpu_execution=not_measured");
    println!("end_to_end_latency=not_measured");
    Ok(())
}

fn summarize_log(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|error| format!("cannot open log: {error}"))?;
    let reader = BufReader::new(file);
    let mut before_present = TimingSummary::default();
    let mut present_call = TimingSummary::default();
    let mut latency_markers = TimingSummary::default();

    for line in reader.lines() {
        let line = line.map_err(|error| format!("cannot read log: {error}"))?;
        if let Some((before, present, markers)) = parse_streamline_timing(&line) {
            before_present.push(before);
            present_call.push(present);
            latency_markers.push(markers);
        }
    }

    println!("log={}", path.display());
    before_present.report("thread_before_present");
    present_call.report("present_call");
    latency_markers.report("latency_marker_work");
    println!("end_to_end_input_to_photon=not_inferred_from_log");
    Ok(())
}

fn parse_streamline_timing(line: &str) -> Option<(f64, f64, f64)> {
    if !line.contains("presenting thread ") || !line.contains("latency markers") {
        return None;
    }

    let before = number_after(line, "presenting thread ")?;
    let present = number_after(line, "present call, ")?;
    let markers = number_after(line, "of those ")?;
    Some((before, present, markers))
}

fn number_after(line: &str, marker: &str) -> Option<f64> {
    let tail = line.get(line.find(marker)? + marker.len()..)?;
    tail.split_whitespace().next()?.parse().ok()
}

#[cfg(windows)]
fn set_current_process_priority(value: &str) -> Result<(), String> {
    use std::ffi::c_void;

    const NORMAL_PRIORITY_CLASS: u32 = 0x0000_0020;
    const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x0000_8000;
    const HIGH_PRIORITY_CLASS: u32 = 0x0000_0080;

    let (class, label) = match value {
        "normal" => (NORMAL_PRIORITY_CLASS, "normal"),
        "above-normal" => (ABOVE_NORMAL_PRIORITY_CLASS, "above-normal"),
        "high" => (HIGH_PRIORITY_CLASS, "high"),
        _ => return Err("priority must be normal, above-normal, or high".to_owned()),
    };

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn SetPriorityClass(process: *mut c_void, priority_class: u32) -> i32;
        fn GetPriorityClass(process: *mut c_void) -> u32;
        fn GetLastError() -> u32;
    }

    let process = unsafe { GetCurrentProcess() };
    if unsafe { SetPriorityClass(process, class) } == 0 {
        return Err(format!(
            "SetPriorityClass failed with Windows error {}",
            unsafe { GetLastError() }
        ));
    }
    let observed = unsafe { GetPriorityClass(process) };
    if observed != class {
        return Err(format!(
            "priority class verification failed: requested 0x{class:08x}, observed 0x{observed:08x}"
        ));
    }

    println!("process_priority={label}");
    println!("scope=current_prototype_process_only");
    Ok(())
}

#[cfg(not(windows))]
fn set_current_process_priority(_value: &str) -> Result<(), String> {
    Err("process priority probe is only available on Windows".to_owned())
}

#[cfg(test)]
mod tests {
    use super::{number_after, parse_streamline_timing, reject_game_launch};

    #[test]
    fn parses_streamline_timing_without_treating_it_as_end_to_end_latency() {
        let line = "DLSS Frame Generation, time per frame: the presenting thread 0.07 ms before the present call, 2.56 ms in it (the longest 2.6 ms), 0.01 ms after it; of those 0.40 ms in the latency markers and 0.00 ms asking frame generation's state";
        assert_eq!(parse_streamline_timing(line), Some((0.07, 2.56, 0.40)));
    }

    #[test]
    fn ignores_lines_without_streamline_present_measurements() {
        assert_eq!(parse_streamline_timing("input latency: 130 ms"), None);
        assert_eq!(number_after("no sample here", "presenting thread "), None);
    }

    #[test]
    fn accepts_the_americas_launcher_cli_but_refuses_game_execution() {
        let args = [
            r"C:\games\sample\game_scarlett_master.exe".to_owned(),
            "--execute".to_owned(),
        ];
        let error = reject_game_launch(args.into_iter()).unwrap_err();
        assert!(error.contains("runtime is not implemented"));
        assert!(error.contains("does not open or launch"));
    }

    #[test]
    fn rejects_a_non_launcher_argument_shape() {
        let args = ["game.exe".to_owned(), "--other".to_owned()];
        assert_eq!(
            reject_game_launch(args.into_iter()).unwrap_err(),
            "usage: victory run <game-exe> --execute"
        );
    }
}
