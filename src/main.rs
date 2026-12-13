use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, output) = match args.as_slice() {
        [input] => (input, None),
        [input, output] => (input, Some(output)),
        _ => {
            eprintln!("usage: mammoth <input.docx> [output.html]");
            return ExitCode::from(2);
        }
    };

    let result = match mammoth::convert_file_to_html(input, &mammoth::Options::default()) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };

    for message in &result.messages {
        eprintln!("{message}");
    }

    match output {
        Some(path) => {
            if let Err(error) = std::fs::write(path, &result.value) {
                eprintln!("error: could not write {path}: {error}");
                return ExitCode::FAILURE;
            }
        }
        None => println!("{}", result.value),
    }
    ExitCode::SUCCESS
}
