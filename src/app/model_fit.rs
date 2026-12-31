use std::{fs, path::Path, thread};

use adw::prelude::*;
use gtk::{gio, glib};

use crate::stt::model::DEFAULT_MODEL_FILE;

pub(super) fn attach(group: &adw::PreferencesGroup, entry: &adw::EntryRow) {
    let row = adw::ActionRow::builder()
        .title("Hardware fit · Checking…")
        .build();
    group.add(&row);
    let entry = entry.clone();
    glib::spawn_future_local(async move {
        let Ok(hardware) = gio::spawn_blocking(Hardware::detect).await else {
            row.set_title("Hardware fit · Unknown");
            return;
        };
        let update = move |entry: &adw::EntryRow| {
            let path = entry.text();
            let file = Path::new(path.trim()).file_name().and_then(|s| s.to_str());
            let (rating, detail) = hardware.estimate(file);
            row.set_title(&format!("Hardware fit · {rating}"));
            row.set_subtitle(&detail);
        };
        update(&entry);
        entry.connect_changed(update);
    });
}

struct Hardware {
    ram_mib: Option<u64>,
    threads: usize,
    nvidia_mib: Option<u64>,
}

impl Hardware {
    fn detect() -> Self {
        let ram_mib = fs::read_to_string("/proc/meminfo").ok().and_then(|info| {
            let total = info
                .lines()
                .find_map(|line| line.strip_prefix("MemTotal:"))?;
            Some(total.split_whitespace().next()?.parse::<u64>().ok()? / 1024)
        });
        let nvidia_mib = if cfg!(any(feature = "cuda", feature = "vulkan")) {
            std::process::Command::new("nvidia-smi")
                .args([
                    "-i",
                    "0",
                    "--query-gpu=memory.total",
                    "--format=csv,noheader,nounits",
                ])
                .output()
                .ok()
                .filter(|out| out.status.success())
                .and_then(|out| String::from_utf8(out.stdout).ok()?.trim().parse().ok())
        } else {
            None
        };
        Self {
            ram_mib,
            threads: thread::available_parallelism().map_or(0, usize::from),
            nvidia_mib,
        }
    }

    fn estimate(&self, file: Option<&str>) -> (&'static str, String) {
        // Conservative headroom estimates, not minimum requirements or measured latency.
        let (name, ram, vram, threads) = match file {
            Some(DEFAULT_MODEL_FILE) => ("Large V3 Turbo Q5", 8, 3, 8),
            Some("ggml-large-v3-turbo.bin") => ("Large V3 Turbo", 8, 4, 8),
            Some("ggml-large-v3.bin") => ("Large V3", 12, 6, 8),
            Some("ggml-medium.bin" | "ggml-medium.en.bin") => ("Medium", 8, 4, 8),
            Some("ggml-small.bin" | "ggml-small.en.bin") => ("Small", 4, 2, 4),
            Some("ggml-base.bin" | "ggml-base.en.bin") => ("Base", 2, 1, 2),
            _ => return ("Unknown", "No estimate for this model filename.".into()),
        };
        let Some(memory) = self.ram_mib else {
            return ("Unknown", "Could not read system memory.".into());
        };
        let specs = format!("{name} · {:.1} GiB RAM", memory as f64 / 1024.0);
        // Linux excludes hardware-reserved memory from MemTotal.
        if (memory + 512) / 1024 < ram {
            return (
                "Limited RAM",
                format!("{specs} · Allow about {ram} GiB of system RAM."),
            );
        }
        if let Some(gpu) = self.nvidia_mib {
            let rating = if gpu >= vram * 1024 {
                "Good GPU fit"
            } else {
                "Limited VRAM"
            };
            return (
                rating,
                format!("{specs} · NVIDIA GPU: {gpu} MiB VRAM · Estimated target: {vram} GiB."),
            );
        }
        let rating = if self.threads == 0 {
            "Unknown"
        } else if self.threads < threads {
            "May be slow"
        } else if threads >= 8 {
            "CPU fit · Expect slower dictation"
        } else {
            "Good CPU fit"
        };
        let backend = if cfg!(any(feature = "cuda", feature = "vulkan")) {
            "GPU unverified; CPU estimate"
        } else {
            "CPU-only build"
        };
        (
            rating,
            format!(
                "{specs} · {} CPU threads · {backend}. Estimated target: {threads}+ threads.",
                self.threads
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_depends_on_model_and_backend() {
        let mut hw = Hardware {
            ram_mib: Some(16000),
            threads: 8,
            nvidia_mib: None,
        };
        assert_eq!(
            hw.estimate(Some(DEFAULT_MODEL_FILE)).0,
            "CPU fit · Expect slower dictation"
        );
        assert_eq!(hw.estimate(Some("ggml-base.en.bin")).0, "Good CPU fit");
        hw.nvidia_mib = Some(8192);
        assert_eq!(hw.estimate(Some(DEFAULT_MODEL_FILE)).0, "Good GPU fit");
        hw.nvidia_mib = Some(2048);
        assert_eq!(hw.estimate(Some(DEFAULT_MODEL_FILE)).0, "Limited VRAM");
        hw.ram_mib = Some(3000);
        assert_eq!(hw.estimate(Some(DEFAULT_MODEL_FILE)).0, "Limited RAM");
        assert_eq!(hw.estimate(Some("custom.bin")).0, "Unknown");
    }
}
