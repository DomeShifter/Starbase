use super::*;
use crate::note::Note;

/// On failure the filtered test log keeps only lines naming "panicked", so say both sides there.
macro_rules! same {
    ($got:expr, $want:expr) => {{
        let (g, w) = ($got, $want);
        if g != w {
            eprintln!("panicked line {}: got {:?} want {:?}", line!(), g, w);
        }
        assert_eq!(g, w);
    }};
}

fn md(html: &str) -> String {
    Note::from_blocks(blocks_from_html(html)).to_markdown()
}

#[test]
fn each_allowed_tag() {
    same!(md("<h1>One</h1>"), "# One");
    same!(md("<h2>Two</h2>"), "## Two");
    same!(md("<h3>Three</h3><h4>Four</h4><h6>Six</h6>"), "### Three\n### Four\n### Six");
    same!(md("<p>Plain words</p>"), "Plain words");
    same!(md("<p>a<br>b</p>"), "a\nb");
    same!(md("<p><b>bold</b> <strong>strong</strong></p>"), "**bold** **strong**");
    same!(md("<p><i>it</i> <em>em</em></p>"), "*it* *em*");
    same!(md("<p><s>gone</s> <del>del</del></p>"), "~~gone~~ ~~del~~");
    same!(md("<p>use <code>cargo test</code> now</p>"), "use `cargo test` now");
    same!(md("<pre><code class=\"language-rust\">fn main() {}\n</code></pre>"), "```rust\nfn main() {}\n```");
    same!(md("<p>see <a href=\"https://example.com/x\">the page</a></p>"), "see [the page](https://example.com/x)");
    same!(md("<a href=\"mailto:a@b.co\">mail</a>"), "[mail](mailto:a@b.co)");
    same!(md("<ul><li>one</li><li>two</li></ul>"), "- one\n- two");
    same!(md("<ol><li>one</li><li>two</li></ol>"), "1. one\n2. two");
    same!(md("<ol start=\"4\"><li>four</li><li>five</li></ol>"), "4. four\n5. five");
    same!(md("<ul><li><input type=\"checkbox\"> todo</li><li><input type=\"checkbox\" checked> done</li></ul>"), "- [ ] todo\n- [x] done");
    same!(md("<blockquote>quoted</blockquote>"), "> quoted");
    same!(md("<p>a</p><hr><p>b</p>"), "a\n\n---\n\nb");
    assert!(md("<table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>").starts_with("| A | B |\n| --- | --- |\n| 1 | 2 |"));
}

#[test]
fn nesting() {
    same!(md("<ul><li>a<ul><li>b<ul><li>c</li></ul></li></ul></li><li>d</li></ul>"), "- a\n   - b\n      - c\n- d");
    same!(md("<p><b>bold <i>both</i></b> <a href=\"https://e.co\"><b>link</b></a></p>"), "**bold** ***both*** [**link**](https://e.co)");
    same!(md("<blockquote><p>one</p><p>two</p></blockquote>"), "> one\n\n> two");
    let n = Note::parse(&md("<ul><li>a<ul><li>b</li></ul></li></ul>"));
    assert_eq!(n.blocks().len(), 2);
    assert!(matches!(n.blocks()[1].kind, Kind::Bullet { indent: 3, .. }));
}

#[test]
fn result_survives_save_and_reload() {
    for h in [
        "<h2>Head</h2><p>text <b>b</b> <a href=\"https://e.co/a_b\">l</a></p><ul><li>x</li></ul><ol><li>y</li></ol>",
        "<p>*not italic* # not heading > not quote snake_case_name</p>",
    ] {
        let once = md(h);
        assert_eq!(Note::parse(&once).to_markdown(), once, "panicked: {h}");
    }
    // Symbols in pasted text stay symbols.
    let n = Note::parse(&md("<p>*not italic* # not heading</p>"));
    assert_eq!(n.blocks()[0].text(), "*not italic* # not heading");
    assert!(matches!(n.blocks()[0].kind, Kind::Paragraph));
}

#[test]
fn hostile_page_is_stripped() {
    let h = r##"<html><head><title>x</title><style>body{background:url(http://evil/x)}</style><script>alert(1)</script></head>
<body onload="steal()"><p onclick="x()" style="color:red;font-family:Comic Sans">Hello <a href="javascript:alert(1)">click</a>
<a href="JaVaScRiPt:alert(2)">two</a> <a href="  java&#x09;script:alert(3)">three</a> <a href="data:text/html;base64,PHNjcmlwdD4=">four</a>
<a href="vbscript:x">five</a> <a href="https://ok.example/p?a=1&amp;b=2" onmouseover="bad()">fine</a></p>
<img src="http://evil/pixel.gif" onerror="alert(4)"><svg onload="alert(5)"><script>alert(6)</script></svg>
<iframe src="http://evil"></iframe><script>
document.write("<b>no</b>")</script><p>after</p><object data="x"></object><input type="text" value="secret"></body></html>"##;
    let out = md(h);
    assert!(out.contains("Hello"), "panicked: {out:?}");
    assert!(out.contains("[fine](https://ok.example/p?a=1&b=2)"), "panicked: {out:?}");
    for bad in [
        "script",
        "alert",
        "onerror",
        "onclick",
        "onload",
        "javascript",
        "JaVaScRiPt",
        "vbscript",
        "data:",
        "evil",
        "<",
        "style",
        "color",
        "secret",
        "steal",
        "document.write",
    ] {
        assert!(!out.contains(bad), "{bad} survived: {out}");
    }
    assert!(out.contains("click") && out.contains("after"), "text of dropped links stays: {out}");
    for b in blocks_from_html(h) {
        for r in b.runs {
            if let Some(l) = r.link {
                assert!(crate::note::safe_link(&l.url), "{}", l.url);
            }
        }
    }
}

#[test]
fn unknown_tags_become_text() {
    same!(md("<p>a <marquee>moving</marquee> <blink>b</blink> <o:p>c</o:p></p>"), "a moving b c");
    same!(blocks_from_html("1 &lt; 2 &amp;&amp; 3 &gt; 2 &#169; &#x41;")[0].text(), "1 < 2 && 3 > 2 \u{a9} A");
    same!(blocks_from_html("a < b")[0].text(), "a < b");
    same!(md("<p>unclosed <b>bold"), "unclosed **bold**");
}

#[test]
fn email_style_sample() {
    // Gmail: divs for lines, a quoted reply, a signature with a link.
    let h = r#"<div dir="ltr">Hi Sam,<div><br></div><div>The van is booked for <b>Friday</b>.</div><div><br></div><div>Thanks,<br>James</div>
<div class="gmail_quote"><blockquote class="gmail_quote" style="margin:0px 0px 0px 0.8ex;border-left:1px solid rgb(204,204,204)"><div dir="ltr">Can you book it?</div></blockquote></div>
<div><a href="https://starbase.life">starbase</a></div></div>"#;
    let out = md(h);
    assert!(out.starts_with("Hi Sam,"), "panicked: {out:?}");
    assert!(out.contains("The van is booked for **Friday**."), "panicked: {out:?}");
    assert!(out.contains("Thanks,\nJames"), "panicked: {out:?}");
    assert!(out.contains("> Can you book it?"), "panicked: {out:?}");
    assert!(out.contains("[starbase](https://starbase.life)"), "panicked: {out:?}");
    assert!(!out.contains("gmail") && !out.contains("margin") && !out.contains("rgb"), "panicked: {out:?}");
}

#[test]
fn google_docs_sample() {
    let h = r#"<meta charset='utf-8'><meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1234"><h1 dir="ltr" style="line-height:1.38;margin-top:20pt;"><span style="font-size:20pt;font-family:Arial,sans-serif;color:#000000;font-weight:400;">Trip plan</span></h1>
<p dir="ltr" style="line-height:1.38"><span style="font-size:11pt;font-family:Arial;font-weight:700;">Bold start</span><span style="font-size:11pt;font-weight:400;"> then plain, </span><span style="font-style:italic;font-weight:400;">italic</span><span style="text-decoration:line-through;font-weight:400"> struck</span></p>
<ul style="margin-top:0;"><li dir="ltr" style="list-style-type:disc;"><p dir="ltr" role="presentation"><span style="font-size:11pt;">Pack bags</span></p></li><li dir="ltr"><p dir="ltr"><span>Book <a href="https://example.com/ferry" style="text-decoration:none"><span style="color:#1155cc;text-decoration:underline;">ferry</span></a></span></p></li></ul>
<img src="https://lh3.googleusercontent.com/x" width="10"></b>"#;
    let out = md(h);
    same!(
        out,
        "# Trip plan\n**Bold start** then plain, *italic*~~ struck~~\n\n- Pack bags\n- Book [ferry](https://example.com/ferry)"
            .replace("\n**Bold", "\n\n**Bold")
    );
}

#[test]
fn word_style_sample() {
    let h = "<html xmlns:o=\"urn:schemas-microsoft-com:office:office\"><head><!--[if gte mso 9]><xml><o:OfficeDocumentSettings/></xml><![endif]--></head><body lang=EN-GB><!--StartFragment--><p class=MsoNormal>Line <b style='mso-bidi-font-weight:normal'>one</b><o:p></o:p></p><p class=MsoNormal><span style='font-size:12.0pt'>Line two</span></p><![if !supportLists]><![endif]><!--EndFragment--></body></html>";
    same!(md(h), "Line **one**\n\nLine two");
}

#[test]
fn claude_ai_sample() {
    let h = "<div class=\"grid\"><h2>Summary</h2><p>Two <strong>things</strong>:</p><ol><li><p>First <code>a_b</code></p></li><li><p>Second</p></li></ol><pre class=\"code\"><code class=\"language-bash\">ls -la\ncd ..\n</code></pre></div>";
    same!(md(h), "## Summary\nTwo **things**:\n\n1. First `a_b`\n2. Second\n\n```bash\nls -la\ncd ..\n```");
}

#[test]
fn empty_and_huge() {
    assert!(blocks_from_html("").is_empty());
    assert!(blocks_from_html("<script>x</script><style>y</style>").is_empty());
    assert!(blocks_from_html("   \n  ").is_empty());
    let big = format!("<p>{}</p>", "x".repeat(3_000_000));
    let out = blocks_from_html(&big);
    assert!(out[0].text().len() <= 2_000_000);
}

#[test]
fn copy_html_has_strong_and_ul() {
    let n = Note::parse("a **bold** word\n\n- one\n- two\n  - deep\n\n1. n\n- [x] done\n");
    let h = blocks_to_html(n.blocks());
    assert!(h.contains("<strong>bold</strong>"), "panicked: {h}");
    assert!(h.contains("<ul><li>one</li><li>two<ul><li>deep</li></ul></li></ul>"), "panicked: {h}");
    assert!(h.contains("<ol><li>n</li></ol>"), "panicked: {h}");
    assert!(h.contains("<input type=\"checkbox\" disabled checked>"), "panicked: {h}");
    // Escaping: nothing typed in a note becomes markup.
    let n = Note::parse("<b>x</b> & \"q\" [bad](javascript:1)");
    let h = blocks_to_html(n.blocks());
    assert!(!h.contains("<b>x"), "panicked: {h}");
    assert!(!h.contains("href"), "panicked: {h}");
}

#[test]
fn copy_then_paste_round_trips() {
    let src = "## Head\n\nsome **bold** and [a link](https://e.co)\n\n- one\n- [ ] two\n\n1. first\n";
    let n = Note::parse(src);
    let back = Note::from_blocks(blocks_from_html(&blocks_to_html(n.blocks()))).to_markdown();
    assert_eq!(Note::parse(&back).blocks().iter().filter(|b| !matches!(b.kind, Kind::Blank)).count(), 5, "panicked: {back:?}");
    assert!(back.contains("some **bold** and [a link](https://e.co)"), "panicked: {back:?}");
    assert!(back.contains("- one"), "panicked: {back:?}");
}
