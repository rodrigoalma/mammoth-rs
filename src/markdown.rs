//! Markdown output. Port of mammoth's `writers/markdown.py`.
//!
//! Mammoth itself marks Markdown output as deprecated in favour of HTML plus
//! a dedicated HTML-to-Markdown converter; it's ported here for parity and
//! because it's handy for quick, dependency-free output.

use crate::html::{self, Attributes, Writer};

#[derive(Debug, Clone)]
struct ListState {
    ordered: bool,
    count: usize,
    indentation: usize,
}

/// What to emit when an element closes.
#[derive(Debug)]
enum End {
    Text(String),
    List(String),
    ListItem,
}

#[derive(Debug, Default)]
pub struct MarkdownWriter {
    out: String,
    element_stack: Vec<End>,
    list_state: Option<ListState>,
    list_state_stack: Vec<Option<ListState>>,
    list_item_has_closed: bool,
}

impl MarkdownWriter {
    fn write_anchor(&mut self, attributes: &Attributes) {
        if let Some(id) = attributes.get("id").filter(|id| !id.is_empty()) {
            let mut anchor = Attributes::new();
            anchor.insert("id".into(), id.clone());
            self.out
                .push_str(&html::write(&[html::element("a", anchor, vec![])]));
        }
    }

    /// Returns (start text, end action, whether the anchor goes before the start text).
    fn open(&mut self, name: &str, attributes: &Attributes) -> (String, End, bool) {
        let wrapped =
            |start: &str, end: &str| (start.to_string(), End::Text(end.to_string()), false);
        match name {
            "p" => wrapped("", "\n\n"),
            "br" => wrapped("", "  \n"),
            "strong" => wrapped("__", "__"),
            "em" => wrapped("*", "*"),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level: usize = name[1..].parse().unwrap_or(1);
                wrapped(&format!("{} ", "#".repeat(level)), "\n\n")
            }
            "a" => match attributes.get("href").filter(|href| !href.is_empty()) {
                Some(href) => (
                    "[".to_string(),
                    End::Text(format!("]({})", escape_markdown(href))),
                    true,
                ),
                None => wrapped("", ""),
            },
            "img" => {
                let src = attributes.get("src").map(String::as_str).unwrap_or("");
                let alt = attributes.get("alt").map(String::as_str).unwrap_or("");
                if src.is_empty() && alt.is_empty() {
                    wrapped("", "")
                } else {
                    wrapped(
                        &format!("![{}]({})", escape_markdown(alt), escape_markdown(src)),
                        "",
                    )
                }
            }
            "ul" | "ol" => {
                let (start, end_text, indentation) = match &self.list_state {
                    None => ("", "\n", 0),
                    Some(state) => ("\n", "", state.indentation + 1),
                };
                self.list_state_stack.push(self.list_state.take());
                self.list_state = Some(ListState {
                    ordered: name == "ol",
                    count: 0,
                    indentation,
                });
                (start.to_string(), End::List(end_text.to_string()), false)
            }
            "li" => {
                self.list_item_has_closed = false;
                // An item outside any list gets a throwaway unordered state.
                let mut temporary = ListState {
                    ordered: false,
                    count: 0,
                    indentation: 0,
                };
                let state = self.list_state.as_mut().unwrap_or(&mut temporary);
                state.count += 1;
                let bullet = if state.ordered {
                    format!("{}.", state.count)
                } else {
                    "-".to_string()
                };
                (
                    format!("{}{bullet} ", "\t".repeat(state.indentation)),
                    End::ListItem,
                    false,
                )
            }
            _ => wrapped("", ""),
        }
    }
}

impl Writer for MarkdownWriter {
    fn text(&mut self, text: &str) {
        self.out.push_str(&escape_markdown(text));
    }

    fn start(&mut self, name: &str, attributes: &Attributes) {
        let (start, end, anchor_before_start) = self.open(name, attributes);
        self.element_stack.push(end);
        if anchor_before_start {
            self.write_anchor(attributes);
        }
        self.out.push_str(&start);
        if !anchor_before_start {
            self.write_anchor(attributes);
        }
    }

    fn end(&mut self, _name: &str) {
        let text = match self.element_stack.pop() {
            Some(End::Text(text)) => text,
            Some(End::List(text)) => {
                self.list_state = self.list_state_stack.pop().flatten();
                text
            }
            Some(End::ListItem) => {
                if self.list_item_has_closed {
                    String::new()
                } else {
                    self.list_item_has_closed = true;
                    "\n".to_string()
                }
            }
            None => String::new(),
        };
        self.out.push_str(&text);
    }

    fn self_closing(&mut self, name: &str, attributes: &Attributes) {
        self.start(name, attributes);
        self.end(name);
    }

    fn finish(self) -> String {
        self.out
    }
}

/// Backslash-escape characters with meaning in Markdown (and HTML).
fn escape_markdown(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if matches!(
            c,
            '\\' | '`'
                | '*'
                | '_'
                | '{'
                | '}'
                | '['
                | ']'
                | '('
                | ')'
                | '#'
                | '+'
                | '-'
                | '.'
                | '!'
                | '<'
                | '>'
                | '&'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
#[path = "markdown_tests.rs"]
mod tests;
