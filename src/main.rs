//! Command line interface, matching mammoth's:
//!
//! ```text
//! mammoth document.docx [output] [--style-map FILE] [--output-dir DIR] [--output-format html|markdown]
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const USAGE: &str = "usage: mammoth <input.docx> [output] [--style-map FILE] [--output-dir DIR] [--output-format html|markdown]";

struct Args {
    input: PathBuf,
    output: Option<PathBuf>,
    style_map: Option<PathBuf>,
    output_dir: Option<PathBuf>,
    output_format: mammoth::OutputFormat,
}

fn parse_args() -> Result<Args, String> {
    let mut positional = Vec::new();
    let mut style_map = None;
    let mut output_dir = None;
    let mut output_format = mammoth::OutputFormat::Html;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--style-map" => {
                style_map = Some(args.next().ok_or("--style-map needs a file")?.into());
            }
            "--output-dir" => {
                output_dir = Some(args.next().ok_or("--output-dir needs a directory")?.into());
            }
            "--output-format" => {
                output_format = match args.next().as_deref() {
                    Some("html") => mammoth::OutputFormat::Html,
                    Some("markdown") => mammoth::OutputFormat::Markdown,
                    _ => return Err("--output-format must be html or markdown".into()),
                };
            }
            "-h" | "--help" => return Err(USAGE.into()),
            flag if flag.starts_with("--") => {
                return Err(format!("unknown option {flag}\n{USAGE}"));
            }
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    let mut positional = positional.into_iter();
    let input = positional.next().ok_or(USAGE)?;
    let output = positional.next();
    if positional.next().is_some() {
        return Err(USAGE.into());
    }
    if output.is_some() && output_dir.is_some() {
        return Err("give either an output file or --output-dir, not both".into());
    }
    Ok(Args {
        input,
        output,
        style_map,
        output_dir,
        output_format,
    })
}

/// Writes each image to `dir` as 1.png, 2.jpeg, ... and links to it.
fn image_writer(dir: &Path) -> mammoth::ImageConverter {
    let dir = dir.to_path_buf();
    let counter = AtomicUsize::new(1);
    mammoth::images::img_element(move |image| {
        let bytes = image.data.as_ref().map_err(Clone::clone)?;
        let extension = image
            .content_type
            .as_deref()
            .and_then(|content_type| content_type.split(['/', '\\']).nth(1))
            .unwrap_or("None");
        let filename = format!("{}.{extension}", counter.fetch_add(1, Ordering::SeqCst));
        std::fs::write(dir.join(&filename), bytes)
            .map_err(|error| format!("could not write image {filename}: {error}"))?;
        Ok([("src".to_string(), filename)].into())
    })
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };

    let mut options = mammoth::Options {
        output_format: args.output_format,
        ..Default::default()
    };
    if let Some(path) = &args.style_map {
        match std::fs::read_to_string(path) {
            Ok(text) => options.style_map_text = text,
            Err(error) => {
                eprintln!(
                    "error: could not read style map {}: {error}",
                    path.display()
                );
                return ExitCode::FAILURE;
            }
        }
    }

    let output = match &args.output_dir {
        Some(dir) => {
            options.convert_image = Arc::clone(&image_writer(dir));
            let stem = args
                .input
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_default();
            Some(dir.join(format!("{stem}.html")))
        }
        None => args.output.clone(),
    };

    let result = match mammoth::convert_file(&args.input, &options) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };

    for mammoth::Message::Warning(message) in &result.messages {
        eprintln!("{message}");
    }

    match output {
        Some(path) => {
            if let Err(error) = std::fs::write(&path, &result.value) {
                eprintln!("error: could not write {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        }
        None => print!("{}", result.value),
    }
    ExitCode::SUCCESS
}
