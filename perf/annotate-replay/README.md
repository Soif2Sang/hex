# Annotate visual replay

On Windows, run from a Visual Studio Developer PowerShell with a saved
`.hexannotation` bundle that includes its original video:

```powershell
$capture = 'C:\path\to\recorded.hexannotation'
Remove-Item Env:HEX_ANNOTATE_GPU_DECODE -ErrorAction SilentlyContinue
cargo run --release --locked --manifest-path perf/annotate-replay/Cargo.toml -- $capture "$env:TEMP\hex-replay-cpu"
$env:HEX_ANNOTATE_GPU_DECODE = '1'
cargo run --release --locked --manifest-path perf/annotate-replay/Cargo.toml -- $capture "$env:TEMP\hex-replay-gpu"
```

Use fresh output directory names for each invocation. The input bundle is read
in place. Recreated keyframe PNGs and a WebP contact sheet go into the output
directory, and three rounds of stage timings go to stdout as CSV.

The replay uses the bundle's saved keyframe timestamps, annotations, and window
and cursor metadata. It decodes a baseline image before timing starts, then
times decoding, cropping, annotation, rendering, encoding, and writing.
Audio transcription, keyframe selection, and routing are outside this timing.
The GPU path preserves the video's variable-rate timestamps. Its RGB conversion
can change pixel values and affect automatic crop boundaries. The software
decoder is used if the hardware path fails or returns an incomplete set of frames.
