//! Headless command-line entry point for eris.
//!
//! Used by CI and the verification suites to run jobs without a UI.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use eris_models::category::StemCategory;
use eris_separation::job::{JobState, JobStatus};
use eris_separation::pipeline::{ProgressUpdate, SeparationPipeline};
use eris_separation::stage::{Mix, PartitionStage, SeparationStage};

/// Prints usage information.
fn print_usage() {
    println!(
        "{} v{} (headless CLI)",
        eris_core::app_name(),
        env!("CARGO_PKG_VERSION")
    );
    #[cfg(feature = "experimental-build")]
    println!("*** LOCAL DEVELOPMENT BUILD - DO NOT DISTRIBUTE ***");
    println!("commands:");
    println!(
        "  audio-check                                   Check the default audio output device"
    );
    println!("  verify-separation --workspace <dir> --input <audio>");
    println!("      Headless verification run: decodes the input, separates with");
    println!("      deterministic verification stages, writes stems + report.");
    println!("  analyze --workspace <dir> --input <audio>");
    println!("      Baseline musical analysis (beats, chords, key, structure, meter);");
    println!("      every attribute is an estimate and recorded as such in the report.");
}

/// Checks the default audio output device and reports the result.
fn audio_check() -> ExitCode {
    let mixer = eris_audio::mixer::StemMixer::new(44100, 2);
    let player = eris_audio::player::Player::new(mixer);
    match player.check_audio_device() {
        Ok(description) => {
            println!("OK: default output device: {description}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
            ExitCode::FAILURE
        }
    }
}

/// Parses `--key value` arguments.
fn parse_args(args: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i].starts_with("--") && i + 1 < args.len() {
            out.push((args[i].clone(), args[i + 1].clone()));
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

/// Headless verification separation run (task 6.7 E2E path).
///
/// Decodes the input audio, runs the separation pipeline with
/// deterministic verification stages (honestly labeled in the report),
/// and writes stems + report inside the workspace.
fn verify_separation(args: &[String]) -> ExitCode {
    let parsed = parse_args(args);
    let get = |key: &str| -> Option<String> {
        parsed
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };

    let (Some(workspace), Some(input)) = (get("--workspace"), get("--input")) else {
        eprintln!("usage: verify-separation --workspace <dir> --input <audio>");
        return ExitCode::FAILURE;
    };

    // 1. Workspace.
    let ws = match eris_core::workspace::Workspace::open(Path::new(&workspace)) {
        Ok(ws) => ws,
        Err(err) => {
            eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
            return ExitCode::FAILURE;
        }
    };

    // 1b. Rotating logs + startup recovery (observability spec).
    let mut logger = eris_core::logging::RotatingLogger::open(&ws);
    if let Ok(recovered) = eris_separation::recovery::recover_stale_jobs(&ws) {
        for run_id in &recovered {
            let _ = logger.log(
                "warn",
                "recovery",
                &format!("stale job recovered: {run_id}"),
            );
        }
    }
    let _ = logger.log("info", "run", "separation run started");

    // 2. Decode the input into a working mix.
    let decoded = match eris_audio::decoder::decode_file(Path::new(&input)) {
        Ok(d) => d,
        Err(err) => {
            let _ = logger.log("error", err.class(), &err.user_message());
            eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
            return ExitCode::FAILURE;
        }
    };
    let mix = Mix {
        samples: decoded.samples,
        sample_rate: decoded.sample_rate,
        channels: decoded.channels,
    };
    println!(
        "input: {} ({} Hz, {} ch, {} frames)",
        input,
        mix.sample_rate,
        mix.channels,
        mix.frames()
    );

    // 3. Pipeline with deterministic verification stages (labeled).
    let stages: Vec<Arc<dyn SeparationStage>> = vec![Arc::new(PartitionStage::new(
        "verification-partition",
        vec![
            (StemCategory::Vocals, 0),
            (StemCategory::FullDrums, 1),
            (StemCategory::Bass, 2),
        ],
    ))];
    let pipeline = SeparationPipeline::new(stages);
    let selection = [StemCategory::Vocals, StemCategory::Bass];
    let plan = pipeline.plan(&selection);

    for (category, reason) in &plan.unavailable {
        println!("unavailable: {category}: {reason}");
    }

    // 4. Job state (persistence for recovery/inspection).
    let run_id = eris_separation::report::RunReport::new_run_id();
    let mut job = JobState::new(&run_id, &selection, plan.stages.len());
    if let Err(err) = job.save(&ws) {
        eprintln!("WARNING: job state not saved: {err}");
    }

    // 5. Execute with progress reporting (run id shared with the job).
    let cancel = AtomicBool::new(false);
    let result = pipeline.execute_with_run_id(
        &plan,
        &mix,
        &job.run_id,
        &cancel,
        &|u: ProgressUpdate| match u.eta_seconds {
            Some(eta) if eta > 0.0 => {
                println!("  [{:3.0}%] {} (ETA {:.1}s)", u.percent, u.note, eta)
            }
            _ => println!("  [{:3.0}%] {}", u.percent, u.note),
        },
    );

    let result = match result {
        Ok(r) => r,
        Err(err) => {
            job.status = JobStatus::Failed;
            let _ = job.save(&ws);
            eprintln!("ERROR: {err}");
            return ExitCode::FAILURE;
        }
    };

    // 6. Write stems + Other as WAV inside the workspace (containment).
    let mut written: Vec<String> = Vec::new();
    for (category, stem) in &result.stems {
        let bytes =
            match eris_export::wav::wav_bytes_16bit(&stem.samples, stem.sample_rate, stem.channels)
            {
                Ok(b) => b,
                Err(err) => {
                    eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
                    return ExitCode::FAILURE;
                }
            };
        let rel = PathBuf::from("stems").join(format!("{}.wav", category.as_str()));
        match ws.write_file(&rel, &bytes) {
            Ok(path) => {
                println!("wrote {}", path.display());
                written.push(format!("{category}"));
            }
            Err(err) => {
                eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
                return ExitCode::FAILURE;
            }
        }
    }
    if let Some(other) = &result.other
        && let Ok(bytes) =
            eris_export::wav::wav_bytes_16bit(&other.samples, other.sample_rate, other.channels)
        && let Ok(path) = ws.write_file(Path::new("stems/other.wav"), &bytes)
    {
        println!("wrote {}", path.display());
        written.push("other".to_string());
    }

    // 7. Report + job state finalization.
    match result.report.save(&ws) {
        Ok(path) => println!("report: {}", path.display()),
        Err(err) => eprintln!("WARNING: report not saved: {err}"),
    }
    job.status = JobStatus::Completed;
    job.stages_done = plan.stages.len();
    let _ = job.save(&ws);

    // 8. Summary.
    let _ = logger.log(
        "info",
        "run",
        &format!("separation run completed: {}", result.report.run_id),
    );
    println!(
        "done: run {} | fidelity {:.2e} | stems: {} | other: {}",
        result.report.run_id,
        result.fidelity,
        written.join(", "),
        if result.other.is_some() { "yes" } else { "no" }
    );
    for limitation in &result.report.limitations {
        println!("note: {limitation}");
    }
    ExitCode::SUCCESS
}

/// Mixes multi-channel samples down to mono (analysis operates on mono).
fn mix_to_mono(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// Runs the baseline musical analysis on an audio file and records the
/// result (with honest estimation labels) as a report inside the
/// workspace.
fn analyze_cmd(args: &[String]) -> ExitCode {
    let parsed = parse_args(args);
    let get = |key: &str| {
        parsed
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };

    let (Some(workspace), Some(input)) = (get("--workspace"), get("--input")) else {
        eprintln!("usage: analyze --workspace <dir> --input <audio>");
        return ExitCode::FAILURE;
    };

    // 1. Workspace.
    let ws = match eris_core::workspace::Workspace::open(Path::new(&workspace)) {
        Ok(ws) => ws,
        Err(err) => {
            eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
            return ExitCode::FAILURE;
        }
    };

    // 1b. Rotating logs + startup recovery (observability spec).
    let mut logger = eris_core::logging::RotatingLogger::open(&ws);
    if let Ok(recovered) = eris_separation::recovery::recover_stale_jobs(&ws) {
        for run_id in &recovered {
            let _ = logger.log(
                "warn",
                "recovery",
                &format!("stale job recovered: {run_id}"),
            );
        }
    }
    let _ = logger.log("info", "analysis", "analysis started");

    // 2. Decode the input.
    let decoded = match eris_audio::decoder::decode_file(Path::new(&input)) {
        Ok(d) => d,
        Err(err) => {
            let _ = logger.log("error", err.class(), &err.user_message());
            eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
            return ExitCode::FAILURE;
        }
    };
    let mono = mix_to_mono(&decoded.samples, decoded.channels as usize);
    println!(
        "input: {} ({} Hz, {} ch, {} frames)",
        input,
        decoded.sample_rate,
        decoded.channels,
        mono.len()
    );

    // 3. Analyze (baseline DSP; every attribute is an estimate).
    let result = match eris_analysis::analyze(&mono, decoded.sample_rate) {
        Ok(r) => r,
        Err(err) => {
            let _ = logger.log("error", err.class(), &err.user_message());
            eprintln!("ERROR [{}]: {}", err.class(), err.user_message());
            return ExitCode::FAILURE;
        }
    };

    // 4. Report JSON inside the workspace (containment).
    let run_id = format!(
        "analysis-{}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
        std::process::id()
    );
    let report = serde_json::json!({
        "run_id": run_id,
        "generated_unix": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
        "result": result,
    });
    let rel = PathBuf::from(".eris/reports").join(format!("{run_id}.json"));
    match ws.write_file(
        &rel,
        serde_json::to_string_pretty(&report)
            .unwrap_or_default()
            .as_bytes(),
    ) {
        Ok(path) => println!("report: {}", path.display()),
        Err(err) => eprintln!("WARNING: report not saved: {err}"),
    }

    // 5. Summary with honest labeling.
    const NOTE_NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    println!(
        "method: {} | tempo: {:.1} BPM | beats: {} | meter: {}/{} (heuristic)",
        result.method,
        result.tempo_bpm,
        result.beats.len(),
        result.meter.beats_per_bar,
        result.meter.beat_type
    );
    println!(
        "key: {} {} (confidence {:.2}, estimate)",
        NOTE_NAMES[result.key.tonic_class as usize % 12],
        match result.key.mode {
            eris_analysis::Mode::Major => "major",
            eris_analysis::Mode::Minor => "minor",
        },
        result.key.confidence
    );
    println!(
        "chords: {} segments | sections: {}",
        result.chords.len(),
        result.sections.len()
    );
    for s in &result.sections {
        println!(
            "  section [{:.2}s - {:.2}s]: {} (estimate)",
            s.start_sec,
            s.end_sec,
            s.label.as_str()
        );
    }
    println!("modulations: {} (estimates)", result.modulations.len());
    for note in result.report_notes() {
        println!("note: {note}");
    }
    let _ = logger.log("info", "analysis", "analysis completed");
    ExitCode::SUCCESS
}

/// CLI entry point.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("audio-check") => audio_check(),
        Some("verify-separation") => verify_separation(&args[1..]),
        Some("analyze") => analyze_cmd(&args[1..]),
        _ => {
            print_usage();
            ExitCode::SUCCESS
        }
    }
}
