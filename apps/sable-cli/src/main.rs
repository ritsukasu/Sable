//! `sable-cli` — headless batch processing.
//!
//! The CLI builds the same [`Command`](sable_core::command::Command)
//! values the desktop app builds and runs them through the same engine, so a
//! batch job and a hand edit give byte-identical results.

mod ops;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use sable_core::prelude::*;
use sable_io as pio;
use std::path::{Path, PathBuf};

#[derive(Parser, Debug)]
#[command(
    name = "sable-cli",
    version,
    about = "Headless image editing with the Sable engine",
    after_help = "Run `sable-cli ops` for the list of operations."
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand, Debug)]
enum Cmd {
    /// Print what is inside an image or project file.
    Info {
        /// File to inspect.
        file: PathBuf,
        /// Print machine-readable JSON instead of a table.
        #[arg(long)]
        json: bool,
    },
    /// List every operation accepted by --op.
    Ops,
    /// Apply operations to one file.
    Apply {
        input: PathBuf,
        /// Where to write the result. Defaults to overwriting the input.
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// An operation, e.g. blur:radius=4. Repeat for a pipeline.
        #[arg(long = "op", value_name = "OP", required = true)]
        ops: Vec<String>,
        /// JPEG quality, 1-100.
        #[arg(long, default_value_t = 90)]
        quality: u8,
        /// Colour to composite transparency onto for formats without alpha.
        #[arg(long, default_value = "#ffffff")]
        matte: String,
        /// Report what would happen without writing anything.
        #[arg(long)]
        dry_run: bool,
    },
    /// Apply the same operations to many files.
    Batch {
        /// Files to process.
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Directory to write results into. It is created if missing.
        #[arg(short, long)]
        out_dir: PathBuf,
        #[arg(long = "op", value_name = "OP")]
        ops: Vec<String>,
        /// A recorded action: a JSON array of commands, run after any --op.
        #[arg(long)]
        script: Option<PathBuf>,
        /// Convert everything to this extension, e.g. webp.
        #[arg(long)]
        format: Option<String>,
        #[arg(long, default_value_t = 90)]
        quality: u8,
        #[arg(long, default_value = "#ffffff")]
        matte: String,
        /// Keep going when one file fails.
        #[arg(long)]
        keep_going: bool,
    },
    /// Run a JSON script of commands: the control channel an agent would use.
    Run {
        input: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        /// A file holding a JSON array of commands. Use - for stdin.
        #[arg(long)]
        script: PathBuf,
        #[arg(long, default_value = "#ffffff")]
        matte: String,
    },
    /// Write a project's slices and artboards out as separate images.
    ExportRegions {
        input: PathBuf,
        /// Directory to write into. It is created if missing.
        #[arg(short, long)]
        out_dir: PathBuf,
        /// What to export: slices, artboards or all.
        #[arg(long, default_value = "all")]
        what: String,
        /// Image format (png, jpg, webp, tif, bmp).
        #[arg(long, default_value = "png")]
        format: String,
        #[arg(long, default_value = "#ffffff")]
        matte: String,
    },
    /// Write one of the built-in sample pictures out as an image, or list them.
    Sample {
        /// Sample name, for example "Sunset Lake". Leave out to list them.
        name: Option<String>,
        /// Image to write (the extension picks the format).
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Convert between formats without editing anything.
    Convert {
        input: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 90)]
        quality: u8,
        #[arg(long, default_value = "#ffffff")]
        matte: String,
    },
}

fn main() {
    if let Err(e) = run() {
        // `{:#}` prints the whole anyhow context chain, which is what makes a
        // failure in a 500-file batch actually diagnosable.
        eprintln!("sable-cli: {e:#}");
        std::process::exit(1);
    }
}

fn parse_matte(s: &str) -> Result<Rgba> {
    Rgba::from_hex(s).with_context(|| format!("{s:?} is not a hex colour like #ffffff"))
}

fn run() -> Result<()> {
    match Cli::parse().command {
        Cmd::Ops => {
            print!("{}", ops::catalog_help());
            Ok(())
        }
        Cmd::Info { file, json } => info(&file, json),
        Cmd::Apply {
            input,
            output,
            ops,
            quality,
            matte,
            dry_run,
        } => {
            let out = output.unwrap_or_else(|| input.clone());
            let cmds = parse_ops(&ops)?;
            if dry_run {
                println!("{} -> {}", input.display(), out.display());
                for c in &cmds {
                    println!("  {}", c.label());
                }
                return Ok(());
            }
            let n = cmds.len();
            process(&input, &out, &cmds, quality, parse_matte(&matte)?)?;
            println!(
                "{} -> {} ({n} operation{})",
                input.display(),
                out.display(),
                plural(n)
            );
            Ok(())
        }
        Cmd::Batch {
            inputs,
            out_dir,
            ops,
            script,
            format,
            quality,
            matte,
            keep_going,
        } => {
            let mut cmds = parse_ops(&ops)?;
            if let Some(path) = &script {
                let text = std::fs::read_to_string(path)
                    .with_context(|| format!("reading {}", path.display()))?;
                cmds.extend(
                    serde_json::from_str::<Vec<Command>>(&text)
                        .context("the script should be a JSON array of commands")?,
                );
            }
            if cmds.is_empty() {
                bail!("give at least one --op or a --script");
            }
            let matte = parse_matte(&matte)?;
            std::fs::create_dir_all(&out_dir)
                .with_context(|| format!("creating {}", out_dir.display()))?;
            let (mut ok, mut failed) = (0usize, 0usize);
            for input in &inputs {
                let name = input
                    .file_name()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("output"));
                let mut out = out_dir.join(name);
                if let Some(ext) = &format {
                    out.set_extension(ext);
                }
                // Refuse to write over the file being read: a batch that
                // clobbers its own inputs is unrecoverable.
                if same_file(input, &out) {
                    let msg = format!("{} would overwrite its own input", input.display());
                    if !keep_going {
                        bail!(msg);
                    }
                    eprintln!("skipped: {msg}");
                    failed += 1;
                    continue;
                }
                match process(input, &out, &cmds, quality, matte) {
                    Ok(()) => {
                        ok += 1;
                        println!("{} -> {}", input.display(), out.display());
                    }
                    Err(e) if keep_going => {
                        failed += 1;
                        eprintln!("failed: {}: {e:#}", input.display());
                    }
                    Err(e) => return Err(e.context(format!("processing {}", input.display()))),
                }
            }
            println!("{ok} succeeded, {failed} failed");
            if failed > 0 && !keep_going {
                bail!("{failed} file(s) failed");
            }
            Ok(())
        }
        Cmd::Run {
            input,
            output,
            script,
            matte,
        } => {
            let text = if script == Path::new("-") {
                std::io::read_to_string(std::io::stdin())
                    .context("reading the script from stdin")?
            } else {
                std::fs::read_to_string(&script)
                    .with_context(|| format!("reading {}", script.display()))?
            };
            let cmds: Vec<Command> = serde_json::from_str(&text)
                .context("the script should be a JSON array of commands")?;
            let n = cmds.len();
            process(&input, &output, &cmds, 90, parse_matte(&matte)?)?;
            println!(
                "{} -> {} ({n} command{})",
                input.display(),
                output.display(),
                plural(n)
            );
            Ok(())
        }
        Cmd::ExportRegions {
            input,
            out_dir,
            what,
            format,
            matte,
        } => {
            let fmt = pio::ExportFormat::from_path(Path::new(&format!("x.{format}")))
                .with_context(|| format!("{format:?} is not an image format Sable writes"))?;
            let n = export_regions_of(&input, &out_dir, &what, fmt, parse_matte(&matte)?)?;
            println!("{n} image{} written to {}", plural(n), out_dir.display());
            Ok(())
        }
        Cmd::Sample { name, output } => {
            let (Some(name), Some(output)) = (name, output) else {
                for n in sable_core::samples::SAMPLE_NAMES {
                    println!("{n}");
                }
                return Ok(());
            };
            let doc = sable_core::samples::sample(&name).with_context(|| {
                format!("no sample called {name:?}; run `sable-cli sample` to list them")
            })?;
            let fmt = pio::ExportFormat::from_path(&output).with_context(|| {
                format!("{} is not an image format Sable writes", output.display())
            })?;
            pio::export_document(&doc, &output, fmt, Rgba::WHITE)?;
            println!("{name} -> {}", output.display());
            Ok(())
        }
        Cmd::Convert {
            input,
            output,
            quality,
            matte,
        } => {
            process(&input, &output, &[], quality, parse_matte(&matte)?)?;
            println!("{} -> {}", input.display(), output.display());
            Ok(())
        }
    }
}

/// Exports a file's slices and/or artboards. Returns how many images.
fn export_regions_of(
    input: &Path,
    out_dir: &Path,
    what: &str,
    format: pio::ExportFormat,
    matte: Rgba,
) -> Result<usize> {
    let doc = pio::open_any(input).with_context(|| format!("opening {}", input.display()))?;
    let regions: Vec<_> = match what {
        "slices" => doc.slices.clone(),
        "artboards" => doc.artboards.clone(),
        "all" => doc.artboards.iter().chain(&doc.slices).cloned().collect(),
        other => bail!("--what should be slices, artboards or all, not {other:?}"),
    };
    if regions.is_empty() {
        bail!("{} has no {what} to export", input.display());
    }
    Ok(pio::export_regions(&doc, &regions, out_dir, format, matte)?.len())
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn parse_ops(specs: &[String]) -> Result<Vec<Command>> {
    specs
        .iter()
        .map(|s| ops::parse_op(s).with_context(|| format!("in --op {s:?}")))
        .collect()
}

/// Two paths that resolve to the same file. Falls back to a plain comparison
/// when either path does not exist yet, which is the normal case for outputs.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

fn process(input: &Path, output: &Path, cmds: &[Command], quality: u8, matte: Rgba) -> Result<()> {
    let mut doc = pio::open_any(input).with_context(|| format!("opening {}", input.display()))?;
    for c in cmds {
        c.apply(&mut doc)
            .with_context(|| format!("applying {}", c.label()))?;
    }
    write_doc(&doc, output, quality, matte)
}

fn write_doc(doc: &Document, output: &Path, quality: u8, matte: Rgba) -> Result<()> {
    if let Some(parent) = output.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).ok();
        }
    }
    if pio::is_project_path(output) {
        pio::save_project(doc, output).with_context(|| format!("writing {}", output.display()))?;
        return Ok(());
    }
    let format = pio::ExportFormat::from_path(output)
        .with_context(|| format!("{} has no format Sable can write", output.display()))?;
    // Honour --quality for JPEG; other formats ignore it.
    let format = match format {
        pio::ExportFormat::Jpeg(_) => pio::ExportFormat::Jpeg(quality),
        other => other,
    };
    pio::export_document(doc, output, format, matte)
        .with_context(|| format!("writing {}", output.display()))?;
    Ok(())
}

fn info(file: &Path, json: bool) -> Result<()> {
    let doc = pio::open_any(file).with_context(|| format!("opening {}", file.display()))?;
    let bytes = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    if json {
        let v = serde_json::json!({
            "path": file.display().to_string(),
            "width": doc.width,
            "height": doc.height,
            "bytes": bytes,
            "layers": doc.flattened().iter().map(|(l, depth)| serde_json::json!({
                "id": l.id.0,
                "depth": depth,
                "kind": l.kind.label().to_lowercase(),
                "name": l.name,
                "blend": l.blend.id(),
                "opacity": l.opacity,
                "visible": l.visible,
                "locked": l.locked,
                "clipped": l.clipped,
                "has_mask": l.mask.is_some(),
            })).collect::<Vec<_>>(),
            "has_selection": doc.selection.is_some(),
        });
        println!("{}", serde_json::to_string_pretty(&v)?);
        return Ok(());
    }
    println!("{}", file.display());
    println!("  size     {} x {} px", doc.width, doc.height);
    println!("  on disk  {bytes} bytes");
    println!("  layers   {}", doc.layer_count());
    // Top of the stack first, groups indented, as the Layers panel shows them.
    for (l, depth) in doc.flattened() {
        let indent = "  ".repeat(depth);
        println!(
            "    {}{:<22} {:<16} {:>4}%{}{}{}{}",
            indent,
            truncate(&l.name, 22_usize.saturating_sub(depth * 2)),
            l.blend.label(),
            (l.opacity * 100.0).round(),
            if l.visible { "" } else { "  hidden" },
            if l.locked { "  locked" } else { "" },
            if l.mask.is_some() { "  masked" } else { "" },
            match &l.kind {
                sable_core::layer::LayerKind::Group { .. } => "  group",
                sable_core::layer::LayerKind::Adjustment { .. } => "  adjustment",
                sable_core::layer::LayerKind::Shape { .. } => "  shape",
                sable_core::layer::LayerKind::Smart { .. } => "  smart",
                sable_core::layer::LayerKind::Raster => "",
            },
        );
    }
    if doc.selection.is_some() {
        println!("  selection present");
    }
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    // Count characters, not bytes, so this cannot split a multi-byte name.
    s.chars().take(n.saturating_sub(1)).collect::<String>() + "…"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        let mut px = Pixmap::filled(16, 16, Rgba::rgb(200, 120, 60)).unwrap();
        px.set(0, 0, Rgba::BLACK);
        pio::save_pixmap(&px, &p, pio::ExportFormat::Png).unwrap();
        p
    }

    #[test]
    fn slices_and_artboards_export_as_separate_files() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path(), "in.png");
        let project = dir.path().join("p.sable");
        let cmds = parse_ops(&[
            "add-slice:name=left,x=0,y=0,width=8,height=16".into(),
            "add-artboard:name=right,x=8,y=0,width=8,height=16".into(),
        ])
        .unwrap();
        process(&input, &project, &cmds, 90, Rgba::WHITE).unwrap();
        let out = dir.path().join("out");
        let n =
            export_regions_of(&project, &out, "all", pio::ExportFormat::Png, Rgba::WHITE).unwrap();
        assert_eq!(n, 2);
        assert!(out.join("left.png").exists() && out.join("right.png").exists());
        let slices_only = export_regions_of(
            &project,
            &out,
            "slices",
            pio::ExportFormat::Png,
            Rgba::WHITE,
        )
        .unwrap();
        assert_eq!(slices_only, 1);
        assert!(
            export_regions_of(&project, &out, "bogus", pio::ExportFormat::Png, Rgba::WHITE)
                .is_err()
        );
    }

    #[test]
    fn process_applies_a_pipeline_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path(), "in.png");
        let out = dir.path().join("out.png");
        let cmds = parse_ops(&["grayscale".into(), "invert".into()]).unwrap();
        process(&input, &out, &cmds, 90, Rgba::WHITE).unwrap();

        let got = pio::load_pixmap(&out).unwrap();
        // Grey of (200,120,60) is 137; inverted that is 118.
        let p = got.get(8, 8);
        assert_eq!((p.r, p.g, p.b), (118, 118, 118), "got {p:?}");
    }

    #[test]
    fn the_pipeline_order_matters_and_is_respected() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path(), "in.png");
        let a = dir.path().join("a.png");
        let b = dir.path().join("b.png");
        process(
            &input,
            &a,
            &parse_ops(&["threshold:level=100".into(), "blur:radius=3".into()]).unwrap(),
            90,
            Rgba::WHITE,
        )
        .unwrap();
        process(
            &input,
            &b,
            &parse_ops(&["blur:radius=3".into(), "threshold:level=100".into()]).unwrap(),
            90,
            Rgba::WHITE,
        )
        .unwrap();
        assert_ne!(pio::load_pixmap(&a).unwrap(), pio::load_pixmap(&b).unwrap());
    }

    #[test]
    fn convert_changes_format_without_touching_pixels() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path(), "in.png");
        let out = dir.path().join("out.bmp");
        process(&input, &out, &[], 90, Rgba::WHITE).unwrap();
        assert_eq!(
            pio::load_pixmap(&out).unwrap().get(8, 8),
            Rgba::rgb(200, 120, 60)
        );
    }

    #[test]
    fn a_json_script_drives_the_same_engine() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path(), "in.png");
        let out = dir.path().join("out.png");
        let script = r#"[
            {"op":"adjust","adjustment":{"kind":"desaturate"}},
            {"op":"apply-filter","filter":{"kind":"gaussian-blur","radius":1.0}}
        ]"#;
        let cmds: Vec<Command> = serde_json::from_str(script).unwrap();
        process(&input, &out, &cmds, 90, Rgba::WHITE).unwrap();
        let p = pio::load_pixmap(&out).unwrap().get(8, 8);
        assert_eq!(p.r, p.g, "the script should have desaturated the image");
    }

    #[test]
    fn writing_an_unknown_extension_fails_with_a_clear_message() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path(), "in.png");
        let err = process(&input, &dir.path().join("out.psd"), &[], 90, Rgba::WHITE).unwrap_err();
        assert!(format!("{err:#}").contains("format"), "{err:#}");
    }

    #[test]
    fn same_file_detects_an_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let a = sample(dir.path(), "x.png");
        assert!(same_file(&a, &a));
        assert!(!same_file(&a, &dir.path().join("y.png")));
    }

    #[test]
    fn a_project_round_trips_through_the_cli() {
        let dir = tempfile::tempdir().unwrap();
        let input = sample(dir.path(), "in.png");
        let proj = dir.path().join("out.sable");
        process(
            &input,
            &proj,
            &parse_ops(&["sepia".into()]).unwrap(),
            90,
            Rgba::WHITE,
        )
        .unwrap();
        let doc = pio::open_any(&proj).unwrap();
        assert_eq!((doc.width, doc.height), (16, 16));
    }

    #[test]
    fn truncate_counts_characters_not_bytes() {
        assert_eq!(truncate("abc", 10), "abc");
        assert_eq!(truncate("abcdefghij", 5), "abcd…");
        // A multi-byte name must not be split mid-character.
        let s = truncate("ααααααααα", 4);
        assert_eq!(s.chars().count(), 4);
    }

    #[test]
    fn the_cli_argument_parser_is_well_formed() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}

#[cfg(test)]
mod readme {
    use sable_core::command::Command;

    /// The script in README.md, verbatim. If the command shapes change, this
    /// fails rather than leaving the documentation quietly wrong.
    #[test]
    fn documented_script_still_parses() {
        let doc = include_str!("../../../README.md");
        let start = doc
            .find("```json")
            .and_then(|i| doc[i..].find('\n').map(|j| i + j + 1))
            .expect("README has a json block");
        let end = start + doc[start..].find("```").expect("json block closes");

        let script: Vec<Command> =
            serde_json::from_str(doc[start..end].trim()).expect("README script parses");
        assert_eq!(script.len(), 2);
        assert!(matches!(script[0], Command::AddAdjustmentLayer { .. }));
        assert!(matches!(script[1], Command::ApplyFilter { .. }));
    }
}
