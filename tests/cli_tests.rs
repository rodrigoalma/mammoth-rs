//! Ported from python-mammoth's `tests/cli_tests.py`.

use std::path::PathBuf;
use std::process::Command;

fn test_data(name: &str) -> String {
    format!("{}/tests/test-data/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mammoth-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn mammoth(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_mammoth"))
        .args(args)
        .output()
        .expect("run mammoth")
}

#[test]
fn html_is_printed_to_stdout_if_output_file_is_not_set() {
    let output = mammoth(&[&test_data("single-paragraph.docx")]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "<p>Walking on imported air</p>"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn html_is_written_to_file_if_output_file_is_set() {
    let dir = temp_dir("output-file");
    let output_path = dir.join("output.html");
    let output = mammoth(&[
        &test_data("single-paragraph.docx"),
        output_path.to_str().unwrap(),
    ]);
    assert!(output.stdout.is_empty());
    assert_eq!(
        std::fs::read_to_string(&output_path).unwrap(),
        "<p>Walking on imported air</p>"
    );
}

#[test]
fn inline_images_are_included_in_output_if_writing_to_single_file() {
    let output = mammoth(&[&test_data("tiny-picture.docx")]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        r#"<p><img src="data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAIAAAACUFjqAAAAAXNSR0IArs4c6QAAAAlwSFlzAAAOvgAADr4B6kKxwAAAABNJREFUKFNj/M+ADzDhlWUYqdIAQSwBE8U+X40AAAAASUVORK5CYII=" /></p>"#
    );
}

#[test]
fn images_are_written_to_separate_files_if_output_dir_is_set() {
    let dir = temp_dir("output-dir");
    mammoth(&[
        &test_data("tiny-picture.docx"),
        "--output-dir",
        dir.to_str().unwrap(),
    ]);
    assert_eq!(
        std::fs::read_to_string(dir.join("tiny-picture.html")).unwrap(),
        r#"<p><img src="1.png" /></p>"#
    );
    assert_eq!(
        std::fs::read(dir.join("1.png")).unwrap(),
        std::fs::read(test_data("tiny-picture.png")).unwrap()
    );
}

#[test]
fn style_map_is_used_if_set() {
    let dir = temp_dir("style-map");
    let style_map = dir.join("style-map");
    std::fs::write(&style_map, "p => span:fresh").unwrap();
    let output = mammoth(&[
        &test_data("single-paragraph.docx"),
        "--style-map",
        style_map.to_str().unwrap(),
    ]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "<span>Walking on imported air</span>"
    );
}

#[test]
fn output_format_markdown_option_generates_markdown_output() {
    let output = mammoth(&[
        &test_data("single-paragraph.docx"),
        "--output-format",
        "markdown",
    ]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "Walking on imported air\n\n"
    );
}

#[test]
fn bad_arguments_exit_with_usage() {
    let output = mammoth(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8(output.stderr).unwrap().contains("usage"));
}
