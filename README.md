# GTA 6 Runner

This project packages the GPL-3.0-or-later Darner runtime with a small `victory.exe` adapter for AmericasLauncher. The adapter forwards the launcher's `run "<gameExe>" --execute` command to Darner and returns its exit code. This is an experimental compatibility runtime, not an official Xbox GDK implementation or a guarantee that every title build will run.

The adapter defaults Darner's runtime home/data and shader cache to `%LOCALAPPDATA%\GTA6Runner\data` and `%LOCALAPPDATA%\GTA6Runner\cache`, separate from a standalone Darner installation. Explicit non-empty `DARNER_HOME` and `DARNER_CACHE_DIR` environment variables are respected.

## Components

- `victory.exe` forwards game-launch commands to `darner.exe`. It routes the existing `shader compile` helper command to `gta6-runner-tools.exe`.
- `darner.exe` provides the upstream runtime, shader translation/cache, and its own CLI/settings.
- `gta6-runner-tools.exe` retains host probes, synthetic HLSL compilation, log summaries, and priority diagnostics. These do not modify or launch game files.

The standard AmericasLauncher build command builds the entire workspace, including both runtime executables. `victory.exe run ... --execute` currently invokes Darner's low-level `run` command; Darner's separate `play` command exposes its own resolution, upscaler, Reflex, and frame-generation switches and is not substituted because its CLI contract differs from the launcher command.

Streamline present-call timings are internal runtime metrics, not input-to-photon latency. Performance changes must be compared in the same scene with a repeatable input-to-photon measurement; average FPS alone is not a latency result. Do not assume that compiling HLSL source produces or updates a game's Xbox shader assets.

## Diagnostics

```powershell
cargo run --bin gta6-runner-tools -- probe
cargo run --bin gta6-runner-tools -- shader
cargo run --bin gta6-runner-tools -- shader compile --input "C:\shaders\sample.hlsl" --output "C:\shaders\sample.dxil" --profile ps_6_0 --entry main
cargo run --bin gta6-runner-tools -- log-summary "C:\path\to\darner-play.log"
cargo run --bin gta6-runner-tools -- priority-probe above-normal
```

The HLSL compiler refuses to replace an existing output unless `--overwrite` is passed. Use it only with source files you are authorized to compile. It does not compile or patch a game's packaged shaders.

`DXC_PATH` may be set to an explicit `dxc.exe` path if automatic Windows SDK discovery does not find it.

## Upstream and build

Darner is vendored at the pinned upstream revision documented in `UPSTREAM.md`, with its license and source notices preserved. The release profile uses thin LTO and 16 codegen units instead of upstream's fat LTO/single codegen unit to reduce build resource pressure. This can affect performance, so it must be included in any latency comparison.

AmericasLauncher Custom Runners builds with `cargo +stable-x86_64-pc-windows-msvc build --release --workspace`. The executable path is `target\release\victory.exe`; Darner is built beside it as `target\release\darner.exe`.
