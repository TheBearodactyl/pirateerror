use anyhow::{Context, Result};
use clap::Parser;
use jwalk::WalkDir;
use regex::Regex;
use reqwest::Client;
use std::fs;
use std::path::PathBuf;

#[derive(Parser, Debug)]
struct Args {
    /// Directory to search for Go files (defaults to current directory)
    #[arg(short, long, default_value = ".")]
    directory: PathBuf,

    /// Backup file extension (e.g., "bak" will create .go.bak files)
    #[arg(short, long)]
    backup_extension: Option<String>,

    /// Print translated files to stdout instead of modifying files
    #[arg(short = 's', long)]
    stdout: bool,
}

#[derive(Debug)]
struct ErrorMatch {
    file_path: PathBuf,
    line_number: usize,
    _original_line: String,
    error_text: String,
    _start_pos: usize,
    _end_pos: usize,
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    println!("Starting pirate error message translator...");

    let go_files = find_go_files(&args.directory)?;
    println!("Found {} Go files", go_files.len());

    let error_matches = find_error_messages(&go_files)?;
    println!("Found {} error messages to translate", error_matches.len());

    if error_matches.is_empty() {
        println!("No error messages found to translate!");
        return Ok(());
    }

    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .context("Failed to create HTTP client")?;

    if args.stdout {
        print_translated_files(&client, error_matches).await?;
    } else {
        translate_and_replace_errors(&client, error_matches, args.backup_extension.as_deref())
            .await?;
    }

    println!("Translation complete!");
    Ok(())
}

fn find_go_files(root_dir: &PathBuf) -> Result<Vec<PathBuf>> {
    let mut go_files = Vec::new();

    for entry in WalkDir::new(root_dir)
        .skip_hidden(false)
        .follow_links(false)
    {
        let entry = entry.context("Failed to read directory entry")?;
        let path = entry.path();

        if path.is_file() && path.extension().is_some_and(|ext| ext == "go") {
            go_files.push(path.to_path_buf());
        }
    }

    Ok(go_files)
}

fn find_error_messages(files: &[PathBuf]) -> Result<Vec<ErrorMatch>> {
    let mut matches = Vec::new();

    let patterns = vec![
        Regex::new(r#"fmt\.Println\s*\(\s*"([^"]+)"\s*,"#)?,
        Regex::new(r#"fmt\.Errorf\s*\(\s*"([^"]+)""#)?,
        Regex::new(r#"errors\.New\s*\(\s*"([^"]+)""#)?,
        Regex::new(r#"log\.(Fatal|Fatalf|Error|Errorf|Print|Printf|Println)\s*\(\s*"([^"]+)""#)?,
    ];

    for file_path in files {
        let content = fs::read_to_string(file_path)
            .with_context(|| format!("Failed to read file: {}", file_path.display()))?;

        for (line_number, line) in content.lines().enumerate() {
            for pattern in &patterns {
                if let Some(captures) = pattern.captures(line) {
                    let capture_group_idx = if pattern.captures_len() == 3 { 2 } else { 1 };

                    if let Some(matched) = captures.get(capture_group_idx) {
                        let error_text = matched.as_str();

                        if !error_text.trim().is_empty() && !error_text.contains('%') {
                            matches.push(ErrorMatch {
                                file_path: file_path.clone(),
                                line_number: line_number + 1,
                                _original_line: line.to_string(),
                                error_text: error_text.to_string(),
                                _start_pos: matched.start(),
                                _end_pos: matched.end(),
                            });
                        }
                    }
                }
            }
        }
    }

    Ok(matches)
}

fn preprocess_error_text(text: &str) -> String {
    let error_re = Regex::new(r"(?i)\berror\b").unwrap();
    let text = error_re
        .replace_all(text, |caps: &regex::Captures| {
            let matched = &caps[0];
            if matched.chars().next().unwrap().is_uppercase() {
                "Blunder".to_string()
            } else {
                "blunder".to_string()
            }
        })
        .to_string();

    let oh_no_re = Regex::new(r"(?i)\boh\s+no\b").unwrap();
    let text = oh_no_re
        .replace_all(&text, |caps: &regex::Captures| {
            let matched = &caps[0];
            if matched.chars().next().unwrap().is_uppercase() {
                "Shiver me timbers".to_string()
            } else {
                "shiver me timbers".to_string()
            }
        })
        .to_string();

    text
}

async fn print_translated_files(client: &Client, error_matches: Vec<ErrorMatch>) -> Result<()> {
    use std::collections::HashMap;

    let mut file_translations: HashMap<PathBuf, Vec<(String, String)>> = HashMap::new();

    for error_match in error_matches {
        let preprocessed_text = preprocess_error_text(&error_match.error_text);

        let pirate_translation = translate_to_pirate(client, &preprocessed_text)
            .await
            .with_context(|| format!("Failed to translate: '{}'", preprocessed_text))?;

        file_translations
            .entry(error_match.file_path.clone())
            .or_default()
            .push((error_match.error_text.clone(), pirate_translation));
    }

    for (file_path, replacements) in file_translations {
        let mut content = fs::read_to_string(&file_path)
            .with_context(|| format!("Failed to read file: {}", file_path.display()))?;

        for (original, translated) in replacements {
            content = content.replace(&original, &translated);
        }

        println!("\n{:<80}\nFile: {}\n{:<80}", "=", file_path.display(), "=");
        println!("{}", content);
    }

    Ok(())
}

async fn translate_and_replace_errors(
    client: &Client,
    error_matches: Vec<ErrorMatch>,
    backup_extension: Option<&str>,
) -> Result<()> {
    use std::collections::HashMap;

    let mut file_modifications: HashMap<PathBuf, Vec<(String, String)>> = HashMap::new();

    for error_match in error_matches {
        println!(
            "Translating: '{}' from {}:{}",
            error_match.error_text,
            error_match.file_path.display(),
            error_match.line_number
        );

        let preprocessed_text = preprocess_error_text(&error_match.error_text);

        if preprocessed_text != error_match.error_text {
            println!("  Preprocessed to: '{}'", preprocessed_text);
        }

        let pirate_translation = translate_to_pirate(client, &preprocessed_text)
            .await
            .with_context(|| format!("Failed to translate: '{}'", preprocessed_text))?;

        println!("  -> '{}'", pirate_translation);

        file_modifications
            .entry(error_match.file_path.clone())
            .or_default()
            .push((error_match.error_text.clone(), pirate_translation));
    }

    for (file_path, replacements) in file_modifications {
        if let Some(ext) = backup_extension {
            let backup_path = file_path.with_extension(format!(
                "{}.{}",
                file_path.extension().and_then(|e| e.to_str()).unwrap_or(""),
                ext
            ));
            fs::copy(&file_path, &backup_path)
                .with_context(|| format!("Failed to create backup: {}", backup_path.display()))?;
            println!("Created backup: {}", backup_path.display());
        }

        let mut content = fs::read_to_string(&file_path)
            .with_context(|| format!("Failed to read file: {}", file_path.display()))?;

        for (original, translated) in replacements {
            content = content.replace(&original, &translated);
        }

        fs::write(&file_path, content)
            .with_context(|| format!("Failed to write file: {}", file_path.display()))?;

        println!("Updated: {}", file_path.display());
    }

    Ok(())
}

async fn translate_to_pirate(client: &Client, text: &str) -> Result<String> {
    let url = "https://pirate.monkeyness.com/api/translate";

    let response = client
        .get(url)
        .query(&[("english", text)])
        .send()
        .await
        .context("Failed to send translation request")?;

    if !response.status().is_success() {
        anyhow::bail!(
            "Translation API returned error status: {}",
            response.status()
        );
    }

    let pirate_text = response
        .text()
        .await
        .context("Failed to read translation response")?;

    Ok(pirate_text.trim().to_string())
}
