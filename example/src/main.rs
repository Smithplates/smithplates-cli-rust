pub mod cli;

use cli::{Handler, PreviewNoteInput, PreviewNoteOutput};

struct Preview;

impl Handler for Preview {
    fn preview_note(&mut self, input: PreviewNoteInput) -> Result<PreviewNoteOutput, String> {
        let title = input.title.trim();
        if title.is_empty() {
            return Err("title cannot be blank".into());
        }
        let prefix = if input.urgent == Some(true) { "! " } else { "" };
        Ok(PreviewNoteOutput {
            headline: format!("{prefix}{title}"),
            tags: input.tags,
            detail: input.detail,
            attachment_bytes: input.attachment.map(|bytes| bytes.len() as i64),
        })
    }
}

fn main() -> std::process::ExitCode {
    cli::run_env(&mut Preview)
}

#[cfg(test)]
mod tests;
