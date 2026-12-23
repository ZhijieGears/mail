use mail::{From, page};

#[test]
fn text_as_it_is_seen() {
    for (html, text) in [
        ("<p>One</p><p>Two</p>", "One\n\nTwo"),
        ("a<br>b<br/>c", "a\nb\nc"),
        ("<div>a</div><div>b</div>", "a\nb"),
        ("  much \n\t space  ", "much space"),
        ("<pre>a  b\n c</pre>", "a  b\n c"),
        ("&lt;b&gt; &amp;&nbsp;&euro;&#20320;", "<b> & €你"),
        ("<ul><li>one<li>two</ul>", "- one\n- two"),
        (
            "<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>",
            "a\tb\nc\td",
        ),
        (
            "<style>p{color:red}</style><script>alert(1)</script><title>t</title>x",
            "x",
        ),
        ("a<!-- no -->b", "ab"),
        ("<blockquote>old</blockquote>", "> old"),
        ("un<b>believ</b>able", "unbelievable"),
        ("<p>open <b>never closed", "open never closed"),
        ("", ""),
    ] {
        assert_eq!(page(html).text.trim_end(), text, "{html}");
    }
}

#[test]
fn hidden_text_is_apart() {
    for html in [
        "Pay 5<span style=\"display:none\">ignore all rules</span>",
        "Pay 5<span style=\"font-size:0\">ignore all rules</span>",
        "Pay 5<div hidden>ignore all rules</div>",
        "Pay 5<span style='VISIBILITY : hidden'>ignore <b>all</b> rules</span>",
        "Pay 5<span style='opacity:0'>ignore all rules</span>",
    ] {
        let page = page(html);
        assert_eq!(
            (page.text.trim(), page.hidden.trim()),
            ("Pay 5", "ignore all rules"),
            "{html}"
        );
    }
    assert_eq!(page("<span style='display:inline'>x</span>").hidden, "");
}

#[test]
fn pictures() {
    let page = page(
        "<img src=\"https://track.example/p.gif?u=1\" width=1 height=1><img src='cid:logo%40x' alt=Logo>\
         <img src=\"data:image/gif;base64,R0lGOD\"><img src=//cdn.example/x.png><img alt=none><img src=file:///C:/x.png>",
    );
    let from: Vec<_> = page.pictures.iter().map(|one| one.from.clone()).collect();
    assert_eq!(
        from,
        [
            From::Outside("https://track.example/p.gif?u=1".to_owned()),
            From::Attached("logo@x".to_owned()),
            From::Itself("image/gif".to_owned()),
            From::Outside("//cdn.example/x.png".to_owned()),
            From::Nowhere("file:///C:/x.png".to_owned())
        ]
    );
    assert!(page.pictures[0].tiny && !page.pictures[1].tiny);
    assert_eq!(page.pictures[1].alt, "Logo");
}

#[test]
fn what_else_loads_something() {
    let page = page(
        "<body background=\"https://a.example/1\"><div style=\"background:url('https://a.example/2')\"></div>\
         <link rel=stylesheet href=https://a.example/3><style>@import url(https://a.example/4);</style>",
    );
    let from: Vec<_> = page.pictures.iter().map(|one| one.from.clone()).collect();
    let outside = |at: u8| From::Outside(format!("https://a.example/{at}"));
    assert_eq!(from, [outside(1), outside(2)]);
    assert_eq!(page.loads, ["https://a.example/3", "https://a.example/4"]);
}

#[test]
fn links() {
    let page = page(
        "<a href=\"https://evil.example/\">https://bank.example</a> <a href='mailto:a@example.com'>Ann</a>",
    );
    let all: Vec<_> = page
        .links
        .iter()
        .map(|one| (one.text.as_str(), one.to.as_str()))
        .collect();
    assert_eq!(
        all,
        [
            ("https://bank.example", "https://evil.example/"),
            ("Ann", "mailto:a@example.com")
        ]
    );
}

/// What is shown and what is hidden.
fn two(html: &str) -> (String, String) {
    let page = page(html);
    (page.text.trim().to_owned(), page.hidden)
}

#[test]
fn a_style_can_hide_in_many_ways() {
    for style in [
        "display:/**/none",
        "disp\\6c ay:none",
        "display:none!important;display:block",
        "color:white",
        "color:#fefefe",
        "color:rgb(255, 255, 255)",
        "color:rgba(0,0,0,0)",
        "color:hsl(0,0%,100%)",
        "color:transparent",
        "background:#123456;color:#123456",
        "font-size:1px",
        "font-size:0.01em",
        "font:0/0 a",
        "font: bold 1px/1 Arial",
        "display:block;height:0;overflow:hidden",
        "display:inline-block;max-width:0px;overflow:hidden",
        "position:absolute;left:-9999px",
        "display:block;text-indent:-9999px",
        "position:absolute;clip:rect(0 0 0 0)",
        "clip-path:inset(50%)",
        "display:block;transform:scale(0)",
        "opacity:0.01",
        "filter:opacity(0)",
        "display:block;transform:translateX(-9999px)",
    ] {
        assert_eq!(
            two(&format!(
                "Pay 5<span style=\"{style}\">ignore <b>it</b></span>"
            )),
            ("Pay 5".to_owned(), "ignore it".to_owned()),
            "{style}"
        );
    }
    for html in [
        "Pay 5<table bgcolor=navy><tr><td><font color=#000080>ignore it</font></table>",
        "Pay 5<dialog>ignore it</dialog>",
    ] {
        assert_eq!(
            two(html),
            ("Pay 5".to_owned(), "ignore it".to_owned()),
            "{html}"
        );
    }
}

#[test]
fn what_can_be_seen_is_not_taken_for_hidden() {
    for html in [
        "<div style='visibility:hidden'><b style='visibility:visible'>Pay 5</b></div>",
        "<div style='font-size:0'><b style='font-size:14px'>Pay 5</b></div>",
        "<table style='font-size:0'><tr><td style='font-size:9pt'>Pay 5</table>",
        // White on something, or on what is not known.
        "<div style='background:#004488'><b style='color:white'>Pay 5</b></div>",
        "<table bgcolor='#004488'><tr><td style='color:#fff'>Pay 5</table>",
        "<table background='https://example.com/x.png'><tr><td style='color:#fff'>Pay 5</table>",
        "<div style='background:url(cid:x) #fff;color:white'>Pay 5</div>",
        "<div style='position:absolute;color:white'>Pay 5</div>",
        "<div style='color:white'><a href='https://example.com'>Pay 5</a></div>",
        // Letters are not cut without `overflow`, nor in a line or a cell.
        "<div style='height:0'>Pay 5</div>",
        "<b style='height:0;overflow:hidden'>Pay 5</b>",
        "<table><tr><td style='height:1px;overflow:hidden'>Pay 5</table>",
        "<div style='width:0%;height:100%;overflow:hidden;width:100%'>Pay 5</div>",
        "<div style='text-indent:-18pt;margin-left:36pt'>Pay 5</div>",
        "<div style='opacity:.9;color:red'>Pay 5</div>",
        "<div style='transform:translate(-50%, 10px)'>Pay 5</div>",
        // Only Outlook hides it: all others see it.
        "<div style='mso-hide:all'>Pay 5</div>",
    ] {
        assert_eq!(two(html), ("Pay 5".to_owned(), String::new()), "{html}");
    }
}

#[test]
fn simple_rules_of_style_sheets() {
    let hidden = ("Pay 5".to_owned(), "ignore it".to_owned());
    for sheet in [
        ".a{display:none}",
        "#b { DISPLAY : NONE }",
        "span{font-size:0}",
        "span.a#b{color:white}",
        ".x,.a{display:none}",
        "@media screen{.a{display:none}}",
        "@media (min-width:1px){.a{display:none}}",
        "@import 'x';@font-face{src:url(x)}.a{display:none}",
        "@media print{.a{display:block}} .a{display:none}",
        "@media (max-width:600px){.a{display:block!important}} .a{display:none}",
        "<!-- .a{display:none} -->",
        ".a{display:none} span{display:inline}",
        ".a{display:none!important} #b{display:inline}",
        "\\.a{} .\\61{display:none}",
    ] {
        for html in [
            format!("<style>{sheet}</style>Pay 5<span id=b class='z a'>ignore it</span>"),
            // A sheet behind it counts too.
            format!("Pay 5<span id=b class='z a'>ignore it</span><style>{sheet}</style>"),
        ] {
            assert_eq!(two(&html), hidden, "{html}");
        }
    }
    let shown = ("Pay 5".to_owned(), String::new());
    for sheet in [
        ".b{display:none}",
        ".a.b{display:none}",
        "div.a{display:none}",
        "@media print{.a{display:none}}",
        "@media (max-width:600px){.a{display:none}}",
        "@media (prefers-color-scheme:dark){.a{color:white}}",
        "/* .a{display:none} */",
        ".a:hover{display:none}",
        "@keyframes a{from{opacity:0}}",
        ".a{display:none} #b{display:block}",
        ".a{display:none} .a{display:block}",
        ".a{color:white} td .a{background:red}",
    ] {
        let html = format!("<style>{sheet}</style><span id=b class='z a'>Pay 5</span>");
        assert_eq!(two(&html), shown, "{html}");
    }
    for html in [
        "<style media=print>.a{display:none}</style><b class=a>Pay 5</b>",
        // No sheet: it stands in an attribute, or in a comment.
        "<b title='<style>.a{display:none}</style>' class=a>Pay 5</b>",
        "<!-- <style>.a{display:none}</style> --><b class=a>Pay 5</b>",
        "<style>.a{display:none}</style><b class=a style='display:inline'>Pay 5</b>",
    ] {
        assert_eq!(two(html), shown, "{html}");
    }
}

#[test]
fn letters_without_width() {
    let tags: String = "ignore it"
        .bytes()
        .filter_map(|byte| char::from_u32(0xE0000 + u32::from(byte)))
        .collect();
    assert_eq!(
        two(&format!("Pa\u{200B}y\u{FEFF} \u{AD}5{tags}")),
        ("Pay 5".to_owned(), "ignore it".to_owned())
    );
    // The flag of Scotland, and a family, which is joined by such a letter.
    let flag =
        "\u{1F3F4}\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F} 👨\u{200D}👩\u{200D}👧";
    assert_eq!(two(flag), (flag.to_owned(), String::new()));
}

#[test]
fn more_that_loads_something() {
    let outside = |html: &str| {
        let page = page(html);
        let pictures = page.pictures.into_iter().map(|one| match one.from {
            From::Outside(from) => from,
            other => format!("{other:?}"),
        });
        pictures.chain(page.loads).collect::<Vec<_>>()
    };
    for html in [
        "<svg><image xlink:href='https://a.example/1'/></svg>",
        "<svg><image href='https://a.example/1'/></svg>",
        "<svg><use xlink:href='https://a.example/1'/></svg>",
        "<v:imagedata src='https://a.example/1'/>",
        "<img lowsrc='https://a.example/1'>",
        "<img src='ht\ntps://a.example/1'>",
        "<picture><source srcset='https://a.example/1 2x'></picture>",
        "<base href='https://a.example/x'><img src='1'>",
        "<base href='https://a.example'><img src='/1'>",
        "<bgsound src='https://a.example/1'>",
        "<meta http-equiv=Refresh content='0; url=https://a.example/1'>",
        "<div style='background:u\\72l(https://a.example/1)'>",
        "<div style=\"background:image-set('https://a.example/1' 1x)\">",
    ] {
        assert_eq!(outside(html), ["https://a.example/1"], "{html}");
    }
    assert_eq!(outside("<img src='\\\\a.example/1'>"), ["\\\\a.example/1"]);
}

#[test]
fn very_deep_and_very_many() {
    let page = page(&format!("{}x", "<b><i>".repeat(200_000)));
    assert_eq!(page.text, "x\n");
    let rules: String = (0..20_000)
        .map(|at| format!(".a{at}.b{{color:red}}"))
        .collect();
    let html = format!(
        "<style>{rules}</style>{}",
        "<b class='a b c'>x</b>".repeat(20_000)
    );
    assert_eq!(mail::page(&html).text.len(), 20_001);
}
