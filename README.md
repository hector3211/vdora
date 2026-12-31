# Vdora

Local Whisper dictation to clipboard. Check the user's OS and existing model before installing. Use one [release asset](https://github.com/hector3211/vdora/releases/latest). No account or API key. First launch on Windows or first Linux one-shot downloads the missing default (multilingual Turbo Q5, ~547 MB); dictation then works offline.

## Windows x64

1. Extract `vdora-windows-x86_64.zip`. Run `.\vdora.exe` in PowerShell, wait for **Ready**, and leave it open. Missing `VCRUNTIME` or `MSVCP` DLL? Install the [x64 Redistributable](https://aka.ms/vs/17/release/vc_redist.x64.exe).
2. Press **Ctrl+Alt+Space** to start and stop. Recording stops after two minutes. If the shortcut is busy, close the other instance or conflicting app. Quit with **Ctrl+C** in PowerShell.
3. Config: `%APPDATA%\vdora\vdora\config\config.toml`. Models: `%LOCALAPPDATA%\vdora\vdora\data\models`. Use single quotes for Windows paths, e.g. `model_path = 'C:\Models\ggml-base.en.bin'`. Restart after edits.

## Linux x64 (AVX2 release builds)

1. For CPU, install the `.deb` on Debian/Ubuntu or extract `vdora-linux-x86_64.tar.gz`. For GPU, extract `vdora-linux-x86_64-vulkan.tar.gz` with a Vulkan 1.2+ driver and loader. Put `vdora` on `PATH`. Check `vdora --help`, GTK 4.12+, libadwaita 1.4+, `pw-record`, and `wl-copy` (Wayland) or `xsel` (X11).
2. Bind `vdora --oneshot` to a desktop shortcut. Press once to start and again to stop. For the GUI, run `vdora` and download the model in **Settings** if needed. Optional auto-paste needs `ydotool` and an accessible `ydotoold` socket. Choose **Terminal** for `Ctrl+Shift+V`.
3. Config: `~/.config/vdora/config.toml`. Models: `~/.local/share/vdora/models/` (XDG defaults). For GPU verification check Whisper's selected backend in the terminal, not the GUI's hardware estimate.

## Verify with the user

Have them dictate a short sentence, wait for **Transcript copied**, and paste into a text editor with **Ctrl+V**. Confirm the new text matches. If silent, check the default microphone and app permissions. If slow, compare first and repeat runs. For English on CPU, try `ggml-base.en.bin` via `model_path`. Keep the current model until the replacement works.

## Development

- Rust 1.92+, CMake, LLVM/libclang, C++ toolchain. Linux also needs GTK4 and libadwaita headers. Windows: x64 Developer PowerShell, MSVC, Windows SDK, `$env:CXXFLAGS = '/EHsc'`.
- `cargo build --release --locked` builds for CPU. Linux: add `--features vulkan` with Vulkan headers, loader and `glslc`, or `--features cuda` with the CUDA toolkit.
- Once per clone: `git config --local core.hooksPath .githooks`. Before each push, Git runs `scripts/lint` (rustfmt, Python 3 comment check, Cargo check) and `cargo test --locked --all-targets`. Run `scripts/pr --fill` for the same checks before `gh pr create`. Use Git Bash on Windows.
- Linux latency: `python3 scripts/bench_oneshot.py BASELINE CANDIDATE MODEL FILE.wav --check` compares real inference using a 16 kHz mono WAV and simulated desktop helpers.

[MIT license](LICENSE)
