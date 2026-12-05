# GTA 6 runtime feasibility prototype

This is a host-side feasibility harness, not an Xbox emulator. It does not open or modify game files and cannot load `game_scarlett_master.exe`.

The binary is named `victory.exe` and accepts the AmericasLauncher Custom Runner command `victory.exe run "<gameExe>" --execute`. That command currently returns an explicit "runtime not implemented" error without opening or launching the target. This checks the runner CLI contract only; the Launch button will not start the game yet.

The initial checks are deliberately narrow:

- `probe` reports whether the Windows D3D12 runtime and the Windows SDK's DXC compiler can be found. This is an environment check, not proof of Xbox GDK compatibility.
- `shader` compiles a bundled synthetic HLSL pixel shader with the installed DXC. It does not compile game shaders.
- `shader compile` compiles an explicitly selected HLSL source file to DXIL with DXC. It does not inspect, extract, or convert compiled Xbox game assets.
- `gpu-probe` reports D3D12 GPU timestamp and queue-submit-to-fence timings for an empty synthetic command list. Build the helper first with `powershell -ExecutionPolicy Bypass -File .\scripts\build-d3d12-probe.ps1`. These are not game frame timings or input-to-photon latency.
- `priority-probe <normal|above-normal|high>` launches a child copy of the prototype and changes only that test process's priority. It does not change the game process.
- `log-summary <path>` summarizes Darner Streamline present-call and latency-marker timings. Those metrics are not end-to-end input-to-photon latency.

Present-call and latency-marker times from Streamline logs are internal runtime timings, not input-to-photon latency. A real-game comparison requires a runnable compatible backend and a repeatable input-to-photon measurement method. Frame Generation must be compared separately from upscaling and Reflex; average FPS alone is not a latency result.

Darner's public source describes `DARNER_THIN=1` as deferring command-list work to its worker path; its submission queue defaults to 64 submissions (documented as about two frames) and a present queue of one. This is a plausible performance/latency trade-off to test, not proof of any particular latency cause: [thin command lists](https://github.com/tyr0nsur/Darner/blob/main/crates/darner-gpu/src/list/thin.rs) and [queue limits](https://github.com/tyr0nsur/Darner/blob/main/crates/darner-gpu/src/queue/behind.rs).

No DLSS, frame-generation, resolution, texture, shader-precompile, or game-launch controls are exposed until a supported runtime interface exists.

## Run

```powershell
cargo run -- probe
cargo run -- shader
cargo run -- shader compile --input "C:\shaders\sample.hlsl" --output "C:\shaders\sample.dxil" --profile ps_6_0 --entry main
cargo run -- gpu-probe
cargo run -- log-summary "C:\path\to\darner-play.log"
cargo run -- priority-probe above-normal
```

The compiler refuses to replace an existing output unless `--overwrite` is passed. Use this only with HLSL source files you are authorized to compile. It does not make shader compilation available for `game_scarlett_master.exe`: that would require the original shader source/build inputs and a compatible Xbox development/runtime toolchain.

`DXC_PATH` may be set to an explicit `dxc.exe` path if automatic Windows SDK discovery does not find it.

AmericasLauncher Custom Runners builds the expected binary with `cargo build --release --workspace`; the executable path is `target\release\victory.exe`.
