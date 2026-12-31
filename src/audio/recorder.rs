use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::Duration,
};

use anyhow::{Context, Result, bail};
use nix::{
    sys::signal::{Signal, kill},
    unistd::Pid,
};
use tempfile::{Builder, NamedTempFile};

use super::{MIN_SAMPLES, SAMPLE_RATE};

pub struct RecordingSession(Option<ActiveRecording>);

struct ActiveRecording {
    child: Child,
    recording: NamedTempFile,
}

impl RecordingSession {
    pub fn start() -> Result<Self> {
        let binary =
            which::which("pw-record").context("pw-record not found. Install PipeWire tools.")?;
        let runtime = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        let recording = new_recording(runtime.as_deref())?;
        let child = Command::new(binary)
            .arg("--rate")
            .arg(SAMPLE_RATE.to_string())
            .args(["--channels", "1", "--format", "s16"])
            .arg(recording.path())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .context("failed to start pw-record")?;
        Ok(Self(Some(ActiveRecording { child, recording })))
    }

    pub fn recorder_pid(&self) -> u32 {
        self.0.as_ref().expect("active recording").child.id()
    }

    pub fn request_stop(&self) {
        let pid = Pid::from_raw(self.recorder_pid() as i32);
        if let Err(err) = kill(pid, Signal::SIGINT) {
            tracing::warn!("failed to signal recorder process, continuing wait: {err}");
        }
    }

    pub fn finish(mut self) -> Result<NamedTempFile> {
        let ActiveRecording { child, recording } = self.0.take().expect("active recording");
        let output = child
            .wait_with_output()
            .context("failed to wait for recorder process")?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        let failure = || {
            format!(
                "recording failed (status: {}): {}",
                output.status,
                stderr.trim()
            )
        };
        let reader = hound::WavReader::open(recording.path()).with_context(failure)?;
        let spec = reader.spec();
        if spec.channels != 1 || spec.sample_rate != SAMPLE_RATE {
            bail!("{}; expected mono {SAMPLE_RATE} Hz audio", failure());
        }
        if (reader.duration() as usize) < MIN_SAMPLES {
            bail!("{}; recording too short", failure());
        }
        if !output.status.success() {
            tracing::warn!(
                "pw-record exited with status {} but audio file is valid: {}",
                output.status,
                stderr.trim()
            );
        }
        Ok(recording)
    }
}

impl Drop for RecordingSession {
    fn drop(&mut self) {
        if let Some(active) = &mut self.0 {
            let _ = active.child.kill();
            if let Err(err) = active.child.wait() {
                tracing::warn!("failed to reap abandoned recorder: {err}");
            }
        }
    }
}

fn recording_directory(runtime: Option<&Path>) -> Option<PathBuf> {
    runtime
        .filter(|path| path.is_absolute())
        .map(|path| path.join("vdora/recordings"))
}

fn new_recording(runtime: Option<&Path>) -> Result<NamedTempFile> {
    let mut builder = Builder::new();
    builder.prefix("vdora-").suffix(".wav");
    let recording = match recording_directory(runtime) {
        Some(dir) => {
            fs::create_dir_all(&dir)?;
            builder.tempfile_in(dir)?
        }
        None => builder.tempfile()?,
    };
    recording.as_file().lock()?;
    Ok(recording)
}

pub fn cleanup_stale_recordings(max_age: Duration) -> usize {
    let runtime = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    cleanup_in(runtime.as_deref(), max_age)
}

fn cleanup_in(runtime: Option<&Path>, max_age: Duration) -> usize {
    let Some(dir) = recording_directory(runtime) else {
        return 0;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|ty| ty.is_file())
            || !entry.file_name().to_string_lossy().starts_with("vdora-")
            || path.extension().is_none_or(|ext| ext != "wav")
        {
            continue;
        }
        let Ok(file) = fs::File::open(&path) else {
            continue;
        };
        if file.try_lock().is_err() {
            continue;
        }
        let Ok(modified) = file.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        if modified.elapsed().is_ok_and(|age| age >= max_age) {
            match fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(err) => {
                    tracing::warn!("failed to remove stale recording {}: {err}", path.display())
                }
            }
        }
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abandoning_recording_reaps_recorder_and_removes_temporary_file() {
        use nix::sys::wait::{WaitPidFlag, waitpid};
        let recording = NamedTempFile::new().unwrap();
        let output_path = recording.path().to_owned();
        let child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = Pid::from_raw(child.id() as i32);
        drop(RecordingSession(Some(ActiveRecording { child, recording })));
        let status = waitpid(pid, Some(WaitPidFlag::WNOHANG));
        if matches!(status, Ok(nix::sys::wait::WaitStatus::StillAlive)) {
            kill(pid, Signal::SIGKILL).unwrap();
            waitpid(pid, None).unwrap();
        }
        assert_eq!(status, Err(nix::errno::Errno::ECHILD));
        assert!(!output_path.exists());
    }

    #[test]
    fn recorder_failure_preserves_the_device_error_even_without_a_wav_header() {
        let child = Command::new("sh")
            .args(["-c", "echo 'device unavailable' >&2; exit 1"])
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let session = RecordingSession(Some(ActiveRecording {
            child,
            recording: NamedTempFile::new().unwrap(),
        }));
        let err = session.finish().unwrap_err();
        assert!(err.to_string().contains("device unavailable"), "{err:#}");
    }

    #[test]
    fn cleanup_removes_only_abandoned_recordings_in_the_private_directory() {
        let root = tempfile::tempdir().unwrap();
        let user_audio = root.path().join("vdora-interview.wav");
        fs::write(&user_audio, b"keep").unwrap();
        let runtime = Some(root.path());
        let live = new_recording(runtime).unwrap();
        let dir = live.path().parent().unwrap();
        let stale = new_recording(runtime)
            .unwrap()
            .into_temp_path()
            .keep()
            .unwrap();
        let other = dir.join("other.wav");
        fs::write(&other, []).unwrap();
        let link = dir.join("vdora-symlink.wav");
        std::os::unix::fs::symlink(&user_audio, &link).unwrap();
        assert_eq!(cleanup_in(None, Duration::ZERO), 0);
        assert_eq!(cleanup_in(runtime, Duration::from_secs(600)), 0);
        assert_eq!(cleanup_in(runtime, Duration::ZERO), 1);
        assert!(!stale.exists());
        assert!(live.path().exists() && link.is_symlink() && other.exists());
        assert_eq!(fs::read(user_audio).unwrap(), b"keep");
    }
}
