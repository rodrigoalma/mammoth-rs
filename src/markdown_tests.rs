//! Ported from python-mammoth's `tests/writers/markdown_tests.py`.

use super::*;

enum E<'a> {
    Start(&'a str, &'a [(&'a str, &'a str)]),
    Text(&'a str),
    End(&'a str),
    Void(&'a str, &'a [(&'a str, &'a str)]),
}

use E::{End as Close, Start as Open, Text, Void};

fn write(events: &[E]) -> String {
    let attrs = |pairs: &[(&str, &str)]| -> Attributes {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    let mut writer = MarkdownWriter::default();
    for event in events {
        match event {
            Open(name, pairs) => writer.start(name, &attrs(pairs)),
            Text(text) => writer.text(text),
            Close(name) => writer.end(name),
            Void(name, pairs) => writer.self_closing(name, &attrs(pairs)),
        }
    }
    writer.finish()
}

fn wrapped(name: &str, attrs: &[(&str, &str)], text: &str) -> String {
    write(&[Open(name, attrs), Text(text), Close(name)])
}

#[test]
fn text_and_simple_elements() {
    assert_eq!(write(&[Text(r"\*")]), r"\\\*");
    assert_eq!(wrapped("blah", &[], "Hello"), "Hello");
    assert_eq!(wrapped("p", &[], "Hello"), "Hello\n\n");
    assert_eq!(wrapped("h1", &[], "Hello"), "# Hello\n\n");
    assert_eq!(wrapped("h6", &[], "Hello"), "###### Hello\n\n");
    assert_eq!(write(&[Text("Hello"), Void("br", &[])]), "Hello  \n");
    assert_eq!(
        write(&[
            Text("Hello "),
            Open("strong", &[]),
            Text("World"),
            Close("strong")
        ]),
        "Hello __World__"
    );
    assert_eq!(
        write(&[Text("Hello "), Open("em", &[]), Text("World"), Close("em")]),
        "Hello *World*"
    );
}

#[test]
fn links_and_anchors() {
    assert_eq!(
        wrapped("a", &[("href", "http://example.com")], "Hello"),
        r"[Hello](http://example\.com)"
    );
    assert_eq!(
        wrapped("a", &[("href", "http://example.com)Oops")], "Hello"),
        r"[Hello](http://example\.com\)Oops)"
    );
    assert_eq!(wrapped("a", &[], "Hello"), "Hello");
    assert_eq!(
        wrapped("h1", &[("id", "start")], "Hello"),
        "# <a id=\"start\"></a>Hello\n\n"
    );
    assert_eq!(
        wrapped("h1", &[("id", "\"start\"")], "Hello"),
        "# <a id=\"&quot;start&quot;\"></a>Hello\n\n"
    );
    assert_eq!(
        wrapped(
            "a",
            &[("href", "http://example.com"), ("id", "start")],
            "Hello"
        ),
        r#"<a id="start"></a>[Hello](http://example\.com)"#
    );
}

#[test]
fn images() {
    let src = ("src", "http://example.com/image.jpg");
    assert_eq!(
        write(&[Void("img", &[src, ("alt", "Alt Text")])]),
        r"![Alt Text](http://example\.com/image\.jpg)"
    );
    assert_eq!(
        write(&[Void("img", &[src, ("alt", "Alt Text]Oops")])]),
        r"![Alt Text\]Oops](http://example\.com/image\.jpg)"
    );
    assert_eq!(
        write(&[Void(
            "img",
            &[
                ("src", "http://example.com/image.jpg)Oops"),
                ("alt", "Alt Text")
            ]
        )]),
        r"![Alt Text](http://example\.com/image\.jpg\)Oops)"
    );
    assert_eq!(
        write(&[Void("img", &[src])]),
        r"![](http://example\.com/image\.jpg)"
    );
    assert_eq!(
        write(&[Void("img", &[("alt", "Alt Text")])]),
        "![Alt Text]()"
    );
    assert_eq!(write(&[Void("img", &[])]), "");
}

#[test]
fn lists() {
    assert_eq!(wrapped("li", &[], "Fruit"), "- Fruit\n");

    let two_items = |list: &'static str| {
        write(&[
            Open(list, &[]),
            Open("li", &[]),
            Text("Fruit"),
            Close("li"),
            Open("li", &[]),
            Text("Condiments"),
            Close("li"),
            Close(list),
        ])
    };
    assert_eq!(two_items("ol"), "1. Fruit\n2. Condiments\n\n");
    assert_eq!(two_items("ul"), "- Fruit\n- Condiments\n\n");

    assert_eq!(
        write(&[
            Open("ol", &[]),
            Open("li", &[]),
            Text("Fruit"),
            Open("ol", &[]),
            Open("li", &[]),
            Text("Apple"),
            Close("li"),
            Open("li", &[]),
            Text("Banana"),
            Close("li"),
            Close("ol"),
            Close("li"),
            Open("li", &[]),
            Text("Condiments"),
            Close("li"),
            Close("ol"),
        ]),
        "1. Fruit\n\t1. Apple\n\t2. Banana\n2. Condiments\n\n"
    );
}

#[test]
fn html_characters_are_escaped() {
    assert_eq!(escape_markdown("<br/>"), r"\<br/\>");
    assert_eq!(escape_markdown("&amp;"), r"\&amp;");
}
