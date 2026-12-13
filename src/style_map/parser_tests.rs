//! Ported from python-mammoth's `tests/styles/parser/*`.

use super::*;

// ---- Tokeniser ----

fn assert_tokens(input: &str, expected: &[(TokenType, &str)]) {
    let mut expected: Vec<Token> = expected
        .iter()
        .map(|(token_type, value)| Token {
            token_type: *token_type,
            value: value.to_string(),
        })
        .collect();
    expected.push(Token {
        token_type: TokenType::End,
        value: String::new(),
    });
    assert_eq!(tokenise(input), expected, "tokenising {input:?}");
}

use TokenType::{Identifier, Integer, Symbol, Unknown, UnterminatedString, Whitespace};

#[test]
fn single_tokens() {
    assert_tokens("~", &[(Unknown, "~")]);
    assert_tokens("", &[]);
    assert_tokens(" \t\t  ", &[(Whitespace, " \t\t  ")]);
    assert_tokens("Overture", &[(Identifier, "Overture")]);
    assert_tokens(r"\:", &[(Identifier, r"\:")]);
    assert_tokens("123", &[(Integer, "123")]);
    assert_tokens("'Tristan'", &[(TokenType::String, "'Tristan'")]);
    assert_tokens(r"'Tristan\''", &[(TokenType::String, r"'Tristan\''")]);
    assert_tokens(r"'Tristan\\'", &[(TokenType::String, r"'Tristan\\'")]);
    assert_tokens("'Tristan", &[(UnterminatedString, "'Tristan")]);
    assert_tokens(r"'Tristan\'", &[(UnterminatedString, r"'Tristan\'")]);
    assert_tokens("'Tristan\\", &[(UnterminatedString, "'Tristan\\")]);
    let many_escapes = format!("'{}", "\\a".repeat(50));
    assert_tokens(&many_escapes, &[(UnterminatedString, &many_escapes)]);
}

#[test]
fn symbols() {
    assert_tokens("=>=>", &[(Symbol, "=>"), (Symbol, "=>")]);
    for symbol in [".", ":", ">", "=", "(", ")", "[", "]", "|", "!"] {
        assert_tokens(&symbol.repeat(2), &[(Symbol, symbol), (Symbol, symbol)]);
    }
    assert_tokens("^=", &[(Symbol, "^=")]);
}

#[test]
fn multiple_tokens() {
    assert_tokens(
        "The Magic Position",
        &[
            (Identifier, "The"),
            (Whitespace, " "),
            (Identifier, "Magic"),
            (Whitespace, " "),
            (Identifier, "Position"),
        ],
    );
}

// ---- Token parsing ----

#[test]
fn escape_sequences_are_decoded() {
    assert_eq!(decode_escape_sequences(r"\n"), "\n");
    assert_eq!(decode_escape_sequences(r"\r"), "\r");
    assert_eq!(decode_escape_sequences(r"\t"), "\t");
    assert_eq!(decode_escape_sequences(r"\\"), "\\");
    assert_eq!(decode_escape_sequences(r"\:"), ":");

    let mut tokens = TokenIterator::new(tokenise(r"\:"));
    assert_eq!(parse_identifier(&mut tokens).unwrap(), ":");
    let mut tokens = TokenIterator::new(tokenise(r"'\n'"));
    assert_eq!(parse_string(&mut tokens).unwrap(), "\n");
}

// ---- Document matchers ----

fn matcher(input: &str) -> Result<DocumentMatcher> {
    parse_document_matcher(&mut TokenIterator::new(tokenise(input)))
}

fn paragraph(style: StyleMatcher, numbering: Option<NumberingLevel>) -> DocumentMatcher {
    DocumentMatcher::Paragraph(ParagraphMatcher { style, numbering })
}

fn by_id(id: &str) -> StyleMatcher {
    StyleMatcher {
        style_id: Some(id.into()),
        style_name: None,
    }
}

fn by_name(matcher: StringMatcher) -> StyleMatcher {
    StyleMatcher {
        style_id: None,
        style_name: Some(matcher),
    }
}

fn equal_to(value: &str) -> StringMatcher {
    StringMatcher::EqualTo(value.into())
}

fn error(message: &str) -> Result<DocumentMatcher> {
    Err(ParseError(message.into()))
}

#[test]
fn paragraph_matchers() {
    assert_eq!(matcher("x"), error("Unrecognised document element: x"));
    assert_eq!(matcher("p"), Ok(paragraph(StyleMatcher::any(), None)));
    assert_eq!(
        matcher("p.Heading1"),
        Ok(paragraph(by_id("Heading1"), None))
    );
    assert_eq!(
        matcher("p[style-name='Heading 1']"),
        Ok(paragraph(by_name(equal_to("Heading 1")), None))
    );
    assert_eq!(
        matcher("p[style-name^='Heading']"),
        Ok(paragraph(
            by_name(StringMatcher::StartsWith("Heading".into())),
            None
        ))
    );
    assert_eq!(
        matcher("p[style-name*='Heading']"),
        error("Unrecognised string matcher: *")
    );
    let level = |is_ordered| {
        Some(NumberingLevel {
            level_index: "1".into(),
            is_ordered,
        })
    };
    assert_eq!(
        matcher("p:ordered-list(2)"),
        Ok(paragraph(StyleMatcher::any(), level(true)))
    );
    assert_eq!(
        matcher("p:unordered-list(2)"),
        Ok(paragraph(StyleMatcher::any(), level(false)))
    );
    assert_eq!(matcher("p:blah"), error("Unrecognised list type: blah"));
}

#[test]
fn run_and_table_matchers() {
    assert_eq!(matcher("r"), Ok(DocumentMatcher::Run(StyleMatcher::any())));
    assert_eq!(
        matcher("r.Emphasis"),
        Ok(DocumentMatcher::Run(by_id("Emphasis")))
    );
    assert_eq!(
        matcher("r[style-name='Emphasis']"),
        Ok(DocumentMatcher::Run(by_name(equal_to("Emphasis"))))
    );
    assert_eq!(
        matcher("table"),
        Ok(DocumentMatcher::Table(StyleMatcher::any()))
    );
    assert_eq!(
        matcher("table.TableNormal"),
        Ok(DocumentMatcher::Table(by_id("TableNormal")))
    );
    assert_eq!(
        matcher("table[style-name='Normal Table']"),
        Ok(DocumentMatcher::Table(by_name(equal_to("Normal Table"))))
    );
}

#[test]
fn formatting_matchers() {
    assert_eq!(matcher("b"), Ok(DocumentMatcher::Bold));
    assert_eq!(matcher("i"), Ok(DocumentMatcher::Italic));
    assert_eq!(matcher("u"), Ok(DocumentMatcher::Underline));
    assert_eq!(matcher("strike"), Ok(DocumentMatcher::Strikethrough));
    assert_eq!(matcher("all-caps"), Ok(DocumentMatcher::AllCaps));
    assert_eq!(matcher("small-caps"), Ok(DocumentMatcher::SmallCaps));
    assert_eq!(
        matcher("highlight"),
        Ok(DocumentMatcher::Highlight { color: None })
    );
    assert_eq!(
        matcher("highlight[color='yellow']"),
        Ok(DocumentMatcher::Highlight {
            color: Some("yellow".into())
        })
    );
    assert_eq!(
        matcher("comment-reference"),
        Ok(DocumentMatcher::CommentReference)
    );
}

#[test]
fn break_matchers() {
    assert_eq!(
        matcher("br[type='line']"),
        Ok(DocumentMatcher::Break(BreakType::Line))
    );
    assert_eq!(
        matcher("br[type='page']"),
        Ok(DocumentMatcher::Break(BreakType::Page))
    );
    assert_eq!(
        matcher("br[type='column']"),
        Ok(DocumentMatcher::Break(BreakType::Column))
    );
    assert_eq!(
        matcher("br[type='unknownBreakType']"),
        error("Unrecognised break type: unknownBreakType")
    );
}

// ---- HTML paths ----

fn path(input: &str) -> HtmlPath {
    parse_html_path(&mut TokenIterator::new(tokenise(input))).unwrap()
}

fn tag(names: &[&str], attributes: &[(&str, &str)], fresh: bool, separator: Option<&str>) -> Tag {
    Tag {
        tag_names: names.iter().map(|name| name.to_string()).collect(),
        attributes: attributes
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        collapsible: !fresh,
        separator: separator.map(str::to_string),
    }
}

#[test]
fn html_paths() {
    assert_eq!(path(""), HtmlPath::empty());
    assert_eq!(
        path("p"),
        HtmlPath::Elements(vec![tag(&["p"], &[], false, None)])
    );
    assert_eq!(
        path("ul|ol"),
        HtmlPath::Elements(vec![tag(&["ul", "ol"], &[], false, None)])
    );
    assert_eq!(
        path("ul|ol|p"),
        HtmlPath::Elements(vec![tag(&["ul", "ol", "p"], &[], false, None)])
    );
    assert_eq!(
        path("ul > li"),
        HtmlPath::Elements(vec![
            tag(&["ul"], &[], false, None),
            tag(&["li"], &[], false, None)
        ])
    );
    assert_eq!(
        path("p.tip"),
        HtmlPath::Elements(vec![tag(&["p"], &[("class", "tip")], false, None)])
    );
    assert_eq!(
        path("p.tip.help"),
        HtmlPath::Elements(vec![tag(&["p"], &[("class", "tip help")], false, None)])
    );
    assert_eq!(
        path("p[lang='fr']"),
        HtmlPath::Elements(vec![tag(&["p"], &[("lang", "fr")], false, None)])
    );
    assert_eq!(
        path("p[lang='fr'][data-x='y']"),
        HtmlPath::Elements(vec![tag(
            &["p"],
            &[("lang", "fr"), ("data-x", "y")],
            false,
            None
        )])
    );
    assert_eq!(
        path("p:fresh"),
        HtmlPath::Elements(vec![tag(&["p"], &[], true, None)])
    );
    assert_eq!(
        path("p:separator('x')"),
        HtmlPath::Elements(vec![tag(&["p"], &[], false, Some("x"))])
    );
    assert_eq!(path("!"), HtmlPath::Ignore);
}

// ---- Whole mappings ----

#[test]
fn document_matcher_is_mapped_to_html_path_using_fat_arrow() {
    assert_eq!(
        parse_style_mapping("p => h1"),
        Ok(StyleMapping::new(
            paragraph(StyleMatcher::any(), None),
            HtmlPath::Elements(vec![tag(&["h1"], &[], false, None)])
        ))
    );
}

#[test]
fn whole_style_map_skips_comments_and_warns_on_bad_lines() {
    let result = parse_style_map("# comment\n\n  p => h1  \n!!!!\nr => \n");
    assert_eq!(result.value.len(), 2);
    assert_eq!(result.value[1].html_path, HtmlPath::empty());
    assert_eq!(
        result.messages,
        vec![Message::warning(
            "Did not understand this style mapping, so ignored it: !!!!"
        )]
    );
}

#[test]
fn default_style_map_parses_cleanly() {
    let parsed = parse_style_map(crate::style_map::DEFAULT_STYLE_MAP);
    assert!(parsed.messages.is_empty());
    assert_eq!(parsed.value.len(), 45);
}
