use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn synth() -> Command {
    Command::new(env!("CARGO_BIN_EXE_synth"))
}

#[test]
fn recording_rejects_invalid_arguments_before_starting_ffmpeg() {
    for (args, expected) in [
        (&["--record", "out.wav"][..], "--duration"),
        (&["--duration", "1"][..], "--record"),
        (&["--record", "out.wav", "--duration=0"][..], "positive finite"),
        (&["--record", "out.wav", "--duration=-1"][..], "positive finite"),
        (&["--record", "out.wav", "--duration=NaN"][..], "positive finite"),
        (&["--record", "out.wav", "--duration=inf"][..], "positive finite"),
        (&["--record", "out.wav", "--duration=1e-10"][..], "supported sample count"),
        (&["--record", "out.ogg", "--duration=1"][..], "Unsupported recording extension"),
    ] {
        let output = synth().args(args).env("PATH", "").output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[test]
fn recording_reports_missing_ffmpeg() {
    let output = synth().args(["--record", "out.wav", "--duration", "1"]).env("PATH", "").output().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Could not start FFmpeg"));
}

#[test]
fn wav_recording_has_the_exact_sample_count_and_protects_existing_output() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("Skipping WAV recording test because FFmpeg is unavailable");
        return;
    }
    let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let path = std::env::temp_dir().join(format!("synth-recording-{}-{id}.wav", std::process::id()));
    let record = |path: &std::path::Path| {
        synth().arg("docs/winter_bells.toml").arg("--record").arg(path).args(["--duration", "0.025"])
            .output().unwrap()
    };

    let output = record(&path);
    let original = fs::read(&path);
    let retry = record(&path);
    let after_retry = fs::read(&path);
    let _ = fs::remove_file(&path);
    let failure = record(&path.with_extension("missing").join("out.wav"));

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(String::from_utf8_lossy(&output.stdout).contains("0.025000 s of audio"));
    let wav = original.unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert_eq!(&wav[8..12], b"WAVE");
    let mut offset = 12;
    loop {
        let chunk = &wav[offset..offset + 8];
        let length = u32::from_le_bytes(chunk[4..8].try_into().unwrap()) as usize;
        if &chunk[..4] == b"data" {
            assert_eq!(length, 1200 * 4);
            assert_eq!(wav.len(), offset + 8 + length);
            break;
        }
        offset += 8 + length + length % 2;
    }
    assert!(!retry.status.success());
    assert!(String::from_utf8_lossy(&retry.stderr).contains("Recording output already exists"));
    assert_eq!(after_retry.unwrap(), wav);
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr).contains("FFmpeg failed"));
}
