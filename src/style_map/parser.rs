//! Parser for mammoth's style map language, e.g.
//!
//! ```text
//! p[style-name='Heading 1'] => h1:fresh
//! r.Emphasis => em
//! p:unordered-list(2) => ul|ol > li > ul > li:fresh
//! table[style-name='Plain'] => table.plain
//! comment-reference => !
//! ```
//!
//! Port of mammoth's `styles/parser`. Each non-blank line not starting with
//! `#` is one mapping; lines that don't parse are skipped with a warning.

use crate::documents::{BreakType, NumberingLevel};
use crate::html::{Attributes, Tag};
use crate::results::{ConversionResult, Message};

use super::{
    DocumentMatcher, HtmlPath, ParagraphMatcher, StringMatcher, StyleMapping, StyleMatcher,
};

/// Parse a whole style map, one mapping per line.
pub fn parse_style_map(text: &str) -> ConversionResult<Vec<StyleMapping>> {
    let mut mappings = Vec::new();
    let mut messages = Vec::new();
    for line in text.split('\n') {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match parse_style_mapping(line) {
            Ok(mapping) => mappings.push(mapping),
            Err(_) => messages.push(Message::warning(format!(
                "Did not understand this style mapping, so ignored it: {line}"
            ))),
        }
    }
    ConversionResult::new(mappings, messages)
}

/// Why a line failed to parse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

type Result<T> = std::result::Result<T, ParseError>;

/// Parse a single mapping line, such as `p.Heading1 => h1:fresh`.
pub fn parse_style_mapping(line: &str) -> Result<StyleMapping> {
    let mut tokens = TokenIterator::new(tokenise(line));
    let document_matcher = parse_document_matcher(&mut tokens)?;
    tokens.skip(TokenType::Whitespace, None)?;
    tokens.skip(TokenType::Symbol, Some("=>"))?;
    tokens.try_skip(TokenType::Whitespace, None);
    let html_path = parse_html_path(&mut tokens)?;
    tokens.skip(TokenType::End, None)?;
    Ok(StyleMapping::new(document_matcher, html_path))
}

// ---- Tokens ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TokenType {
    Identifier,
    Symbol,
    Whitespace,
    String,
    UnterminatedString,
    Integer,
    Unknown,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    pub token_type: TokenType,
    pub value: String,
}

/// Split a line into tokens. Mirrors mammoth's regex tokeniser, trying the
/// same rules in the same order at each position.
pub(crate) fn tokenise(value: &str) -> Vec<Token> {
    let chars: Vec<char> = value.chars().collect();
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < chars.len() {
        let (token_type, end) = identifier(&chars, index)
            .map(|end| (TokenType::Identifier, end))
            .or_else(|| symbol(&chars, index).map(|end| (TokenType::Symbol, end)))
            .or_else(|| whitespace(&chars, index).map(|end| (TokenType::Whitespace, end)))
            .or_else(|| string(&chars, index))
            .or_else(|| integer(&chars, index).map(|end| (TokenType::Integer, end)))
            .unwrap_or((TokenType::Unknown, index + 1));
        tokens.push(Token {
            token_type,
            value: chars[index..end].iter().collect(),
        });
        index = end;
    }

    tokens.push(Token {
        token_type: TokenType::End,
        value: String::new(),
    });
    tokens
}

/// `[a-zA-Z\-_]` or an escape `\\.` (a backslash and any non-newline char).
fn identifier_character(chars: &[char], index: usize, allow_digits: bool) -> Option<usize> {
    let c = *chars.get(index)?;
    if c.is_ascii_alphabetic() || c == '-' || c == '_' || (allow_digits && c.is_ascii_digit()) {
        Some(index + 1)
    } else if c == '\\' && chars.get(index + 1).is_some_and(|next| *next != '\n') {
        Some(index + 2)
    } else {
        None
    }
}

fn identifier(chars: &[char], start: usize) -> Option<usize> {
    let mut index = identifier_character(chars, start, false)?;
    while let Some(next) = identifier_character(chars, index, true) {
        index = next;
    }
    Some(index)
}

fn symbol(chars: &[char], index: usize) -> Option<usize> {
    let c = *chars.get(index)?;
    let next = chars.get(index + 1).copied();
    match c {
        '=' if next == Some('>') => Some(index + 2),
        '^' if next == Some('=') => Some(index + 2),
        ':' | '>' | '=' | '(' | ')' | '[' | ']' | '|' | '!' | '.' => Some(index + 1),
        _ => None,
    }
}

fn whitespace(chars: &[char], start: usize) -> Option<usize> {
    let end = start
        + chars[start..]
            .iter()
            .take_while(|c| c.is_whitespace())
            .count();
    (end > start).then_some(end)
}

/// `'(?:\\(?:.|$)|[^'\\])*'`, falling back to the unterminated form.
fn string(chars: &[char], start: usize) -> Option<(TokenType, usize)> {
    if chars.get(start) != Some(&'\'') {
        return None;
    }
    let mut index = start + 1;
    loop {
        match chars.get(index) {
            None => return Some((TokenType::UnterminatedString, index)),
            Some('\'') => return Some((TokenType::String, index + 1)),
            Some('\\') => match chars.get(index + 1) {
                None => return Some((TokenType::UnterminatedString, index + 1)),
                Some('\n') => return Some((TokenType::UnterminatedString, index)),
                Some(_) => index += 2,
            },
            Some(_) => index += 1,
        }
    }
}

fn integer(chars: &[char], start: usize) -> Option<usize> {
    let end = start
        + chars[start..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
    (end > start).then_some(end)
}

struct TokenIterator {
    tokens: Vec<Token>,
    index: usize,
}

impl TokenIterator {
    fn new(tokens: Vec<Token>) -> Self {
        TokenIterator { tokens, index: 0 }
    }

    fn peek(&self) -> &Token {
        // The last token is always End, so stay on it once reached.
        &self.tokens[self.index.min(self.tokens.len() - 1)]
    }

    fn is_next(&self, token_type: TokenType, value: Option<&str>) -> bool {
        let token = self.peek();
        token.token_type == token_type && value.is_none_or(|value| token.value == value)
    }

    fn try_skip(&mut self, token_type: TokenType, value: Option<&str>) -> bool {
        let matched = self.is_next(token_type, value);
        if matched {
            self.index += 1;
        }
        matched
    }

    fn try_skip_many(&mut self, expected: &[(TokenType, Option<&str>)]) -> bool {
        let start = self.index;
        for (token_type, value) in expected {
            if !self.try_skip(*token_type, *value) {
                self.index = start;
                return false;
            }
        }
        true
    }

    fn skip(&mut self, token_type: TokenType, value: Option<&str>) -> Result<()> {
        if self.try_skip(token_type, value) {
            Ok(())
        } else {
            Err(self.unexpected())
        }
    }

    /// The next token's value, checking its type if given.
    fn next_value(&mut self, token_type: Option<TokenType>) -> Result<String> {
        let token = self.peek().clone();
        if token_type.is_none_or(|expected| token.token_type == expected) {
            self.index += 1;
            Ok(token.value)
        } else {
            Err(self.unexpected())
        }
    }

    fn unexpected(&self) -> ParseError {
        let token = self.peek();
        ParseError(format!(
            "Unexpected {:?} token: {:?}",
            token.token_type, token.value
        ))
    }
}

fn parse_identifier(tokens: &mut TokenIterator) -> Result<String> {
    Ok(decode_escape_sequences(
        &tokens.next_value(Some(TokenType::Identifier))?,
    ))
}

fn parse_string(tokens: &mut TokenIterator) -> Result<String> {
    let value = tokens.next_value(Some(TokenType::String))?;
    Ok(decode_escape_sequences(&value[1..value.len() - 1]))
}

fn try_parse_class_name(tokens: &mut TokenIterator) -> Result<Option<String>> {
    if tokens.try_skip(TokenType::Symbol, Some(".")) {
        parse_identifier(tokens).map(Some)
    } else {
        Ok(None)
    }
}

/// `\n`, `\r` and `\t` are control characters; any other escaped character
/// stands for itself.
pub(crate) fn decode_escape_sequences(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&next) = chars.peek()
            && next != '\n'
        {
            chars.next();
            out.push(match next {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                other => other,
            });
        } else {
            out.push(c);
        }
    }
    out
}

// ---- Document matchers (left-hand side) ----

fn parse_document_matcher(tokens: &mut TokenIterator) -> Result<DocumentMatcher> {
    let identifier =
        |tokens: &mut TokenIterator, name: &str| tokens.try_skip(TokenType::Identifier, Some(name));

    if identifier(tokens, "p") {
        let style = parse_style_matcher(tokens)?;
        let numbering = parse_numbering(tokens)?;
        Ok(DocumentMatcher::Paragraph(ParagraphMatcher {
            style,
            numbering,
        }))
    } else if identifier(tokens, "r") {
        Ok(DocumentMatcher::Run(parse_style_matcher(tokens)?))
    } else if identifier(tokens, "table") {
        Ok(DocumentMatcher::Table(parse_style_matcher(tokens)?))
    } else if identifier(tokens, "b") {
        Ok(DocumentMatcher::Bold)
    } else if identifier(tokens, "i") {
        Ok(DocumentMatcher::Italic)
    } else if identifier(tokens, "u") {
        Ok(DocumentMatcher::Underline)
    } else if identifier(tokens, "strike") {
        Ok(DocumentMatcher::Strikethrough)
    } else if identifier(tokens, "all-caps") {
        Ok(DocumentMatcher::AllCaps)
    } else if identifier(tokens, "small-caps") {
        Ok(DocumentMatcher::SmallCaps)
    } else if identifier(tokens, "highlight") {
        parse_highlight(tokens)
    } else if identifier(tokens, "comment-reference") {
        Ok(DocumentMatcher::CommentReference)
    } else if identifier(tokens, "br") {
        parse_break(tokens)
    } else {
        let value = tokens.next_value(Some(TokenType::Identifier))?;
        Err(ParseError(format!(
            "Unrecognised document element: {value}"
        )))
    }
}

fn parse_style_matcher(tokens: &mut TokenIterator) -> Result<StyleMatcher> {
    let style_id = try_parse_class_name(tokens)?;
    let style_name = if tokens.try_skip(TokenType::Symbol, Some("[")) {
        tokens.skip(TokenType::Identifier, Some("style-name"))?;
        let matcher = parse_string_matcher(tokens)?;
        tokens.skip(TokenType::Symbol, Some("]"))?;
        Some(matcher)
    } else {
        None
    };
    Ok(StyleMatcher {
        style_id,
        style_name,
    })
}

fn parse_string_matcher(tokens: &mut TokenIterator) -> Result<StringMatcher> {
    if tokens.try_skip(TokenType::Symbol, Some("=")) {
        Ok(StringMatcher::EqualTo(parse_string(tokens)?))
    } else if tokens.try_skip(TokenType::Symbol, Some("^=")) {
        Ok(StringMatcher::StartsWith(parse_string(tokens)?))
    } else {
        let value = tokens.next_value(None)?;
        Err(ParseError(format!("Unrecognised string matcher: {value}")))
    }
}

fn parse_numbering(tokens: &mut TokenIterator) -> Result<Option<NumberingLevel>> {
    if !tokens.try_skip(TokenType::Symbol, Some(":")) {
        return Ok(None);
    }
    let list_type = tokens.next_value(Some(TokenType::Identifier))?;
    let is_ordered = match list_type.as_str() {
        "ordered-list" => true,
        "unordered-list" => false,
        other => return Err(ParseError(format!("Unrecognised list type: {other}"))),
    };
    tokens.skip(TokenType::Symbol, Some("("))?;
    let level: i64 = tokens
        .next_value(Some(TokenType::Integer))?
        .parse()
        .map_err(|_| ParseError("list level is too large".into()))?;
    tokens.skip(TokenType::Symbol, Some(")"))?;
    Ok(Some(NumberingLevel {
        level_index: (level - 1).to_string(),
        is_ordered,
    }))
}

fn parse_highlight(tokens: &mut TokenIterator) -> Result<DocumentMatcher> {
    let color = if tokens.try_skip(TokenType::Symbol, Some("[")) {
        tokens.skip(TokenType::Identifier, Some("color"))?;
        tokens.skip(TokenType::Symbol, Some("="))?;
        let color = parse_string(tokens)?;
        tokens.skip(TokenType::Symbol, Some("]"))?;
        Some(color)
    } else {
        None
    };
    Ok(DocumentMatcher::Highlight { color })
}

fn parse_break(tokens: &mut TokenIterator) -> Result<DocumentMatcher> {
    tokens.skip(TokenType::Symbol, Some("["))?;
    tokens.skip(TokenType::Identifier, Some("type"))?;
    tokens.skip(TokenType::Symbol, Some("="))?;
    let type_name = parse_string(tokens)?;
    tokens.skip(TokenType::Symbol, Some("]"))?;
    match type_name.as_str() {
        "line" => Ok(DocumentMatcher::Break(BreakType::Line)),
        "page" => Ok(DocumentMatcher::Break(BreakType::Page)),
        "column" => Ok(DocumentMatcher::Break(BreakType::Column)),
        other => Err(ParseError(format!("Unrecognised break type: {other}"))),
    }
}

// ---- HTML paths (right-hand side) ----

fn parse_html_path(tokens: &mut TokenIterator) -> Result<HtmlPath> {
    if tokens.try_skip(TokenType::Symbol, Some("!")) {
        return Ok(HtmlPath::Ignore);
    }

    let mut elements = Vec::new();
    if tokens.peek().token_type == TokenType::Identifier {
        elements.push(parse_element(tokens)?);
        while tokens.try_skip_many(&[
            (TokenType::Whitespace, None),
            (TokenType::Symbol, Some(">")),
        ]) {
            tokens.skip(TokenType::Whitespace, None)?;
            elements.push(parse_element(tokens)?);
        }
    }
    Ok(HtmlPath::Elements(elements))
}

fn parse_element(tokens: &mut TokenIterator) -> Result<Tag> {
    let mut tag_names = vec![parse_identifier(tokens)?];
    while tokens.try_skip(TokenType::Symbol, Some("|")) {
        tag_names.push(parse_identifier(tokens)?);
    }

    let mut attributes = Attributes::new();
    loop {
        if tokens.is_next(TokenType::Symbol, Some("[")) {
            tokens.skip(TokenType::Symbol, Some("["))?;
            let name = parse_identifier(tokens)?;
            tokens.skip(TokenType::Symbol, Some("="))?;
            let value = parse_string(tokens)?;
            tokens.skip(TokenType::Symbol, Some("]"))?;
            attributes.insert(name, value);
        } else if tokens.is_next(TokenType::Symbol, Some(".")) {
            tokens.skip(TokenType::Symbol, Some("."))?;
            let class_name = parse_identifier(tokens)?;
            match attributes.get_mut("class") {
                Some(existing) if !existing.is_empty() => {
                    existing.push(' ');
                    existing.push_str(&class_name);
                }
                _ => {
                    attributes.insert("class".into(), class_name);
                }
            }
        } else {
            break;
        }
    }

    let fresh = tokens.try_skip_many(&[
        (TokenType::Symbol, Some(":")),
        (TokenType::Identifier, Some("fresh")),
    ]);

    let separator = if tokens.try_skip_many(&[
        (TokenType::Symbol, Some(":")),
        (TokenType::Identifier, Some("separator")),
    ]) {
        tokens.skip(TokenType::Symbol, Some("("))?;
        let value = parse_string(tokens)?;
        tokens.skip(TokenType::Symbol, Some(")"))?;
        Some(value)
    } else {
        None
    };

    Ok(Tag {
        tag_names,
        attributes,
        collapsible: !fresh,
        separator,
    })
}

#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests;
