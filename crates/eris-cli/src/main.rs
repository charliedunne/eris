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
    println!("commands:");
    println!(
        "  audio-check                                   Check the default audio output device"
    );
    println!("  verify-separation --workspace <dir> --input <audio>");
    println!("      Headless verification run: decodes the input, separates with");
    println!("      deterministic verification stages, writes stems + report.");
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

    // 2. Decode the input into a working mix.
    let decoded = match eris_audio::decoder::decode_file(Path::new(&input)) {
        Ok(d) => d,
        Err(err) => {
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

/// CLI entry point.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("audio-check") => audio_check(),
        Some("verify-separation") => verify_separation(&args[1..]),
        _ => {
            print_usage();
            ExitCode::SUCCESS
        }
    }
}
