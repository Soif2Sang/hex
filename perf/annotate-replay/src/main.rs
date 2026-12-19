use std::{env, fs, path::PathBuf, thread, time::Instant};

use anyhow::{Context, Result, ensure};
use scrawl_capture::{autocrop, contact_sheet, handoff, pipeline, render, windows::ActivityLog};

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let source = PathBuf::from(args.next().context("missing source capture directory")?);
    let output = PathBuf::from(args.next().context("missing output directory")?);
    ensure!(!output.exists(), "choose a new output directory");
    let (source, bundle) = handoff::load_bundle(&source)?;
    let video = source.join(bundle.video.as_deref().context("capture has no video")?);
    let offset = bundle.video_offset_ms;
    let settings = autocrop::Settings::from_engine_config(&handoff::engine_config());
    let activity = ActivityLog {
        windows: bundle.windows,
        cursor: bundle.cursor,
        ..ActivityLog::default()
    };
    let times: Vec<_> = bundle.keyframes.iter().map(|frame| frame.t).collect();
    let baseline = pipeline::movie_frames_at(&video, &[offset], offset, 480)?
        .pop()
        .context("missing first candidate frame")?;

    fs::create_dir(&output)?;
    fs::create_dir(output.join("frames"))?;
    println!(
        "run,decode_ms,crop_and_annotate_ms,render_sheet_ms,parallel_encode_ms,webp_ms,slowest_png_ms,write_ms,total_ms"
    );
    for run in 1..=3 {
        let started = Instant::now();
        let decoded = pipeline::movie_frames_at(&video, &times, offset, 0)?;
        ensure!(
            decoded.len() == times.len(),
            "could not decode all keyframes"
        );
        let decoded_at = Instant::now();

        // Hex keeps the decoded frames shared unless marks alone fill its budget.
        let _decode_cache = decoded.clone();
        let selected = bundle.keyframes.iter().cloned().zip(decoded).collect();
        let (annotated, _) = autocrop::annotate_and_crop(
            selected,
            Some(&baseline),
            settings.as_ref(),
            &bundle.target,
            bundle.duration_ms,
            &bundle.strokes,
            &bundle.marks,
            &bundle.events,
            &activity.windows,
            &activity.cursor,
        );
        let annotated_at = Instant::now();
        let sheet = render::render_contact_sheet_for_duration(bundle.duration_ms, &annotated);
        let rendered_at = Instant::now();

        // Match Hex's scheduling: the WebP runs alongside one PNG worker per keyframe.
        let (webp, webp_ms, pngs) = thread::scope(|scope| -> Result<_> {
            let workers: Vec<_> = annotated
                .into_iter()
                .enumerate()
                .map(|(index, (keyframe, frame))| {
                    scope.spawn(move || -> Result<_> {
                        let start = Instant::now();
                        let png = render::encode_stamped_keyframe_png(frame, &keyframe)?;
                        Ok((index + 1, png, start.elapsed().as_millis()))
                    })
                })
                .collect();
            let start = Instant::now();
            let webp = contact_sheet::encode(&sheet)?;
            let webp_ms = start.elapsed().as_millis();
            let pngs = workers
                .into_iter()
                .map(|worker| worker.join().expect("PNG worker panicked"))
                .collect::<Result<Vec<_>>>()?;
            Ok((webp, webp_ms, pngs))
        })?;
        let encoded_at = Instant::now();
        fs::write(output.join("contact-sheet.webp"), webp)?;
        for (index, png, _) in &pngs {
            fs::write(output.join(format!("frames/frame-{index:02}.png")), png)?;
        }
        let done = Instant::now();
        println!(
            "{run},{},{},{},{},{webp_ms},{},{},{}",
            (decoded_at - started).as_millis(),
            (annotated_at - decoded_at).as_millis(),
            (rendered_at - annotated_at).as_millis(),
            (encoded_at - rendered_at).as_millis(),
            pngs.iter().map(|(_, _, ms)| *ms).max().unwrap_or_default(),
            (done - encoded_at).as_millis(),
            (done - started).as_millis(),
        );
    }
    Ok(())
}
