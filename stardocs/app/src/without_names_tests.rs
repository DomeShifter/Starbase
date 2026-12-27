//! Card 628: the copy without names. One file has another made-up name in every place we know of; the finished copy is
//! unpacked and searched for all of them. `Zq…` must be gone, `Kx…` stays on purpose (the window says so).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing, reason = "tests")]

use super::*;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
const CT: &str = "application/vnd.openxmlformats-officedocument";
/// A picture of 4 by 2 dots.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x04\0\0\0\x02\x08\x02\0\0\0\xf0\xca\xea4\0\0\0\x12IDATx\x9cc\xf8\xcf\xc0\0G\x08\xd6\x7f\x06\x06\0o\xaa\x07\xf9B\xfd\xdd\xad\0\0\0\0IEND\xaeB`\x82";

/// Places from which an ordinary download brings the name along: the search would find it.
const IN_AN_ORDINARY_ONE: &str = "ZqCreator ZqLastSaved ZqDescription ZqCategory ZqCustom ZqCompany ZqManager ZqTemplate ZqTemplatePath \
    ZqComment ZqReply ZqInitials ZqInsert ZqDelete ZqMoveFrom ZqMoveTo ZqFormat ZqParagraph ZqHeaderChange \
    ZqFooterChange ZqNoteChange ZqStore ZqVariable ZqMailData ZqQuickPart ZqEditor ZqBinding ZqSchema ZqTheme zqphoto ZqBudget \
    ZqShownAuthor ZqShownSaver ZqShownCompany ZqShownManager ZqShownUser ZqShownHead";
/// What stays: the texts a person sees, and what the window tells to check.
const STAYS: &str = "KxBody KxTitle KxSubject KxKeyword KxCommentWords KxHeader KxFooter KxNote KxLink KxField KxBookmark KxAltText KxPropertyText KxStyle KxInserted \
    KxHidden KxTableTitle KxTableText KxProject";

fn change(tag: &str, id: u32, who: &str, inside: &str) -> String {
    format!(r#"<w:{tag} w:id="{id}" w:author="{who}" w:date="2026-12-01T10:00:00Z">{inside}</w:{tag}>"#)
}

fn run(words: &str) -> String {
    format!("<w:r><w:t>{words}</w:t></w:r>")
}

/// A field as Word writes it: its code, and the text it last showed.
fn field(code: &str, shows: &str) -> String {
    let mark = |kind| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let code = format!(r#"<w:r><w:instrText xml:space="preserve"> {code} </w:instrText></w:r>"#);
    [mark("begin"), code, mark("separate"), shows.to_owned(), mark("end")].concat()
}

fn rel(id: &str, kind: &str, target: &str, more: &str) -> String {
    let kind = if kind.contains("://") { kind.to_owned() } else { format!("{OFFICE}/{kind}") };
    format!(r#"<Relationship Id="{id}" Type="{kind}" Target="{target}"{more}/>"#)
}

fn rels(all: &[String]) -> String {
    format!(r#"<Relationships xmlns="{PACKAGE}/relationships">{}</Relationships>"#, all.concat())
}

fn body() -> String {
    let comment = |id: u32, over: &str| {
        format!(r#"<w:commentRangeStart w:id="{id}"/>{over}<w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r>"#)
    };
    let picture = r#"<w:r><w:drawing><wp:inline><wp:extent cx="400000" cy="200000"/><wp:docPr id="7" name="zqphoto.png" descr="KxAltText"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="7" name="zqphoto.png"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="rPic"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="400000" cy="200000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#;
    let object = r#"<w:r><w:object w:dxaOrig="1440" w:dyaOrig="1440"><v:shape id="s1" style="width:72pt;height:72pt"><v:imagedata r:id="rPic2" o:title=""/></v:shape><o:OLEObject Type="Embed" ProgID="Excel.Sheet.12" ShapeID="s1" DrawAspect="Content" ObjectID="_1" r:id="rObj"/></w:object></w:r>"#;
    let control = r#"<w:sdt><w:sdtPr><w:id w:val="5"/><w:dataBinding w:prefixMappings="xmlns:n='ZqBinding'" w:xpath="/n:a" w:storeItemID="{6C3C8BC8-F283-45AE-878A-BAB7291924A1}"/><w:text/></w:sdtPr><w:sdtContent><w:r><w:t>KxPropertyText</w:t></w:r></w:sdtContent></w:sdt>"#;
    let paragraphs = [
        comment(1, &run("KxBody")) + &comment(2, &run(" words")) + "<w:r><w:rPr><w:vanish/></w:rPr><w:t>KxHidden</w:t></w:r>",
        change("ins", 11, "ZqInsert", &run("KxInserted")) + &change("del", 12, "ZqDelete", "<w:r><w:delText>gone</w:delText></w:r>"),
        format!(
            r#"<w:moveFromRangeStart w:id="13" w:author="ZqMoveFrom" w:date="2026-12-01T10:00:00Z" w:name="move1"/>{}<w:moveFromRangeEnd w:id="13"/>"#,
            change("moveFrom", 14, "ZqMoveFrom", &run("moved"))
        ),
        format!(
            r#"<w:moveToRangeStart w:id="15" w:author="ZqMoveTo" w:date="2026-12-01T10:00:00Z" w:name="move1"/>{}<w:moveToRangeEnd w:id="15"/>"#,
            change("moveTo", 16, "ZqMoveTo", &run("moved"))
        ),
        format!(
            "<w:pPr><w:jc w:val=\"center\"/>{}</w:pPr><w:r><w:rPr><w:b/>{}</w:rPr><w:t>bold</w:t></w:r>",
            change("pPrChange", 17, "ZqParagraph", "<w:pPr/>"),
            change("rPrChange", 18, "ZqFormat", "<w:rPr/>")
        ),
        format!(
            r#"<w:bookmarkStart w:id="30" w:name="KxBookmark"/>{}<w:bookmarkEnd w:id="30"/><w:hyperlink r:id="rLink">{}</w:hyperlink>"#,
            run("here"),
            run("link")
        ),
        format!(
            r#"<w:fldSimple w:instr=" QUOTE KxField ">{}</w:fldSimple><w:hyperlink w:anchor="KxBookmark">{}</w:hyperlink>"#,
            run("field"),
            run("inside")
        ),
        r#"<w:fldSimple w:instr=" AUTHOR "/>"#.into(),
        field(r"AUTHOR  \* Upper  \* MERGEFORMAT", &run("ZqShownAuthor")) + &field("LASTSAVEDBY", &run("ZqShownSaver")),
        field("DOCPROPERTY  Company", &run("ZqShownCompany")) + &field(r#"DOCPROPERTY "Manager" \* MERGEFORMAT"#, &run("ZqShownManager")),
        // With a picture in it the engine keeps the text as ordinary content.
        field("USERNAME", &(run("ZqShownUser") + picture)) + &field("DOCPROPERTY Project", &run("KxProject")),
        format!(r#"<w:permStart w:id="40" w:ed="ZqEditor"/>{}<w:permEnd w:id="40"/>{control}"#, run("free")),
        format!(r#"<w:pPr><w:pStyle w:val="Own"/></w:pPr>{picture}{object}<w:r><w:footnoteReference w:id="2"/></w:r>"#),
    ];
    let row = format!(
        r#"<w:tr><w:trPr>{}</w:trPr><w:tc><w:p>{}</w:p></w:tc></w:tr>"#,
        r#"<w:ins w:id="19" w:author="ZqRow" w:date="2026-12-01T10:00:00Z"/>"#,
        run("cell")
    );
    let paragraphs: String = paragraphs.iter().map(|p| format!("<w:p>{p}</w:p>")).collect();
    format!(
        r#"{paragraphs}<w:tbl><w:tblPr><w:tblCaption w:val="KxTableTitle"/><w:tblDescription w:val="KxTableText"/></w:tblPr><w:tblGrid><w:gridCol w:w="3000"/></w:tblGrid>{row}</w:tbl><w:p/><w:sectPr><w:headerReference w:type="default" r:id="rHead"/><w:footerReference w:type="default" r:id="rFoot"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    )
}

fn full_of_names() -> Vec<u8> {
    file_with("ZqBudget%20plan.xlsx", b"PK-not-a-table")
}

/// The file with a name in every place; `inside`: the attached file.
fn file_with(inside: &str, bytes: &[u8]) -> Vec<u8> {
    let ns = format!(
        r#"xmlns:w="{W}" xmlns:r="{OFFICE}" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml""#
    );
    let story = |tag: &str, inside: &str| format!("<w:{tag} {ns}>{inside}</w:{tag}>");
    let margin = |tag: &str, id, who: &str, words: &str| story(tag, &format!("<w:p>{}{}</w:p>", run(words), change("ins", id, who, &run("new"))));
    let comment = |id, who: &str, initials: &str, para: &str, words: &str| {
        format!(
            r#"<w:comment w:id="{id}" w:author="{who}" w:initials="{initials}" w:date="2026-12-01T10:00:00Z"><w:p w14:paraId="{para}">{}</w:p></w:comment>"#,
            run(words)
        )
    };
    let kinds: String = [
        ("/word/document.xml", "wordprocessingml.document.main+xml"),
        ("/word/comments.xml", "wordprocessingml.comments+xml"),
        ("/word/commentsExtended.xml", "wordprocessingml.commentsExtended+xml"),
        ("/word/people.xml", "wordprocessingml.people+xml"),
        ("/word/settings.xml", "wordprocessingml.settings+xml"),
        ("/word/styles.xml", "wordprocessingml.styles+xml"),
        ("/word/footnotes.xml", "wordprocessingml.footnotes+xml"),
        ("/word/header1.xml", "wordprocessingml.header+xml"),
        ("/word/footer1.xml", "wordprocessingml.footer+xml"),
        ("/word/glossary/document.xml", "wordprocessingml.document.glossary+xml"),
        ("/word/theme/theme1.xml", "theme+xml"),
        ("/docProps/app.xml", "extended-properties+xml"),
        ("/docProps/custom.xml", "custom-properties+xml"),
        ("/customXml/itemProps1.xml", "customXmlProperties+xml"),
    ]
    .iter()
    .map(|(part, kind)| format!(r#"<Override PartName="{part}" ContentType="{CT}.{kind}"/>"#))
    .collect();
    let external = r#" TargetMode="External""#;
    let quick = format!(
        r#"<w:docParts><w:docPart><w:docPartPr><w:name w:val="ZqQuickPart"/><w:category><w:name w:val="General"/><w:gallery w:val="docParts"/></w:category><w:behaviors><w:behavior w:val="content"/></w:behaviors><w:guid w:val="{{11111111-2222-3333-4444-555555555555}}"/></w:docPartPr><w:docPartBody><w:p>{}</w:p></w:docPartBody></w:docPart></w:docParts>"#,
        run("ZqQuickPart signs")
    );
    let settings = r#"<w:attachedTemplate r:id="rTpl"/><w:mailMerge><w:mainDocumentType w:val="formLetters"/><w:dataType w:val="textFile"/><w:connectString w:val="C:\Users\ZqMailData\list.csv"/></w:mailMerge><w:trackRevisions/><w:defaultTabStop w:val="700"/><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat><w:docVars><w:docVar w:name="who" w:val="ZqVariable"/></w:docVars><w:attachedSchema w:val="ZqSchema"/>"#;
    let xml: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", format!(r#"<Types xmlns="{PACKAGE}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="xlsx" ContentType="{CT}.spreadsheetml.sheet"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>{kinds}</Types>"#)),
        ("_rels/.rels", rels(&[
            rel("rId1", "officeDocument", "word/document.xml", ""),
            rel("rId2", &format!("{PACKAGE}/relationships/metadata/core-properties"), "docProps/core.xml", ""),
            rel("rId3", "extended-properties", "docProps/app.xml", ""),
            rel("rId4", "custom-properties", "docProps/custom.xml", ""),
        ])),
        ("docProps/core.xml", format!(r#"<cp:coreProperties xmlns:cp="{PACKAGE}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:title>KxTitle</dc:title><dc:subject>KxSubject</dc:subject><dc:creator>ZqCreator &amp; Son</dc:creator><cp:keywords>KxKeyword</cp:keywords><dc:description>ZqDescription</dc:description><cp:lastModifiedBy>ZqLastSaved</cp:lastModifiedBy><cp:category>ZqCategory</cp:category><cp:contentStatus>ZqStatus</cp:contentStatus><dcterms:created xsi:type="dcterms:W3CDTF">2026-11-02T09:00:00Z</dcterms:created><dcterms:modified xsi:type="dcterms:W3CDTF">2026-12-02T09:00:00Z</dcterms:modified></cp:coreProperties>"#)),
        ("docProps/app.xml", r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Template>ZqTemplate.dotx</Template><Application>Microsoft Office Word</Application><Manager>ZqManager</Manager><Company>ZqCompany</Company><HyperlinkBase>file:///C:/ZqBase</HyperlinkBase></Properties>"#.into()),
        ("docProps/custom.xml", r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes"><property fmtid="{D5CDD505-2E9C-101B-9397-08002B2CF9AE}" pid="2" name="Checked by"><vt:lpwstr>ZqCustom</vt:lpwstr></property></Properties>"#.into()),
        ("word/document.xml", story("document", &format!("<w:body>{}</w:body>", body()))),
        ("word/_rels/document.xml.rels", rels(&[
            rel("rCom", "comments", "comments.xml", ""),
            rel("rComEx", "http://schemas.microsoft.com/office/2011/relationships/commentsExtended", "commentsExtended.xml", ""),
            rel("rPeople", "http://schemas.microsoft.com/office/2011/relationships/people", "people.xml", ""),
            rel("rSet", "settings", "settings.xml", ""),
            rel("rSty", "styles", "styles.xml", ""),
            rel("rNote", "footnotes", "footnotes.xml", ""),
            rel("rHead", "header", "header1.xml", ""),
            rel("rFoot", "footer", "footer1.xml", ""),
            rel("rGlo", "glossaryDocument", "glossary/document.xml", ""),
            rel("rTheme", "theme", "theme/theme1.xml", ""),
            rel("rXml", "customXml", "../customXml/item1.xml", ""),
            rel("rPic", "image", "media/zqphoto.png", ""),
            rel("rPic2", "image", "media/image2.png", ""),
            rel("rObj", "package", &format!("embeddings/{inside}"), ""),
            rel("rLink", "hyperlink", "mailto:KxLink@example.com", external),
        ])),
        ("word/comments.xml", story("comments", &(comment(1, "ZqComment", "ZqInitials", "0A000001", "KxCommentWords") + &comment(2, "ZqReply", "ZqI2", "0A000002", "answer")))),
        ("word/commentsExtended.xml", format!(r#"<w15:commentsEx {ns}><w15:commentEx w15:paraId="0A000001" w15:done="0"/><w15:commentEx w15:paraId="0A000002" w15:paraIdParent="0A000001" w15:done="0"/></w15:commentsEx>"#)),
        ("word/people.xml", format!(r#"<w15:people {ns}><w15:person w15:author="ZqPeople"><w15:presenceInfo w15:providerId="AD" w15:userId="ZqMail@example.com"/></w15:person></w15:people>"#)),
        ("word/settings.xml", story("settings", settings)),
        ("word/_rels/settings.xml.rels", rels(&[rel("rTpl", "attachedTemplate", "file:///C:/Users/ZqTemplatePath/own.dotx", external)])),
        ("word/styles.xml", story("styles", r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:customStyle="1" w:styleId="Own"><w:name w:val="KxStyle"/><w:basedOn w:val="Normal"/></w:style>"#)),
        ("word/footnotes.xml", story("footnotes", &format!(r#"<w:footnote w:id="2"><w:p><w:r><w:footnoteRef/></w:r>{}{}</w:p></w:footnote>"#, run("KxNote"), change("ins", 21, "ZqNoteChange", &run("new"))))),
        ("word/header1.xml", margin("hdr", 22, "ZqHeaderChange", "KxHeader").replace("</w:p>", &(field("INFO Author", &run("ZqShownHead")) + "</w:p>"))),
        ("word/footer1.xml", margin("ftr", 23, "ZqFooterChange", "KxFooter")),
        ("word/glossary/document.xml", story("glossaryDocument", &quick)),
        ("word/theme/theme1.xml", r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="ZqTheme"><a:themeElements><a:clrScheme name="Office"/><a:fontScheme name="Office"><a:majorFont><a:latin typeface="Arial"/></a:majorFont><a:minorFont><a:latin typeface="Arial"/></a:minorFont></a:fontScheme></a:themeElements></a:theme>"#.into()),
        ("customXml/item1.xml", r#"<a xmlns="ZqBinding">ZqStore</a>"#.into()),
        ("customXml/_rels/item1.xml.rels", rels(&[rel("rId1", "customXmlProps", "itemProps1.xml", "")])),
        ("customXml/itemProps1.xml", r#"<ds:datastoreItem ds:itemID="{11111111-2222-3333-4444-555555555556}" xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml"/>"#.into()),
    ];
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for (name, text) in xml {
        z.start_file(name, options).unwrap();
        z.write_all(format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>{text}"#).as_bytes()).unwrap();
    }
    for (name, bytes) in [("word/media/zqphoto.png", PNG), ("word/media/image2.png", PNG), (&*format!("word/embeddings/{inside}"), bytes)] {
        z.start_file(name, options).unwrap();
        z.write_all(bytes).unwrap();
    }
    z.finish().unwrap().into_inner()
}

pub(crate) fn opened() -> Document {
    io::open_bytes("names.docx", &full_of_names()).unwrap()
}

/// One that holds a part in an encoding that isn't read: nobody can say whether a name is in it.
pub(crate) fn unreadable() -> Document {
    io::open_bytes("names.docx", &file_with("ZqBudget.xml", b"\xFF\xFE<\0a\0/\0>\0")).unwrap()
}

pub(crate) fn ordinary(doc: &Document) -> Vec<u8> {
    io::save_bytes_with("a.docx", doc, None, &ExportOptions::default()).unwrap()
}

pub(crate) fn copy_of(doc: &Document) -> Vec<u8> {
    without_names(doc, &ExportOptions::default()).unwrap()
}

/// All there is in a file: each part's name and its bytes, as they are and with `&…;` read, in small letters.
pub(crate) fn everything(file: &[u8]) -> Vec<(String, String)> {
    let mut z = zip::ZipArchive::new(Cursor::new(file)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut part = z.by_index(i).unwrap();
            let name = part.name().to_owned();
            let mut bytes = Vec::new();
            part.read_to_end(&mut bytes).unwrap();
            let raw = String::from_utf8_lossy(&bytes).into_owned();
            let read = quick_xml::escape::unescape(&raw).map(|s| s.into_owned()).unwrap_or_default();
            (name.clone(), format!("{name}\n{raw}\n{read}").to_lowercase())
        })
        .collect()
}

fn parts_with(file: &[(String, String)], word: &str) -> Vec<String> {
    file.iter().filter(|(_, t)| t.contains(&word.to_lowercase())).map(|(n, _)| n.clone()).collect()
}

fn part(file: &[u8], name: &str) -> String {
    let mut parts = Parts::open(file, MAX_TOTAL).unwrap();
    String::from_utf8(parts.read(name).unwrap()).unwrap()
}

#[test]
fn no_name_from_any_place_is_left_and_what_the_window_tells_stays() {
    let doc = opened();
    let before = everything(&ordinary(&doc));
    for word in IN_AN_ORDINARY_ONE.split_whitespace().filter(|w| *w != "ZqTemplate" && *w != "ZqFooterChange") {
        assert!(!parts_with(&before, word).is_empty(), "the search finds {word} in an ordinary download");
    }
    let after = everything(&copy_of(&doc));
    for (name, text) in &after {
        let at = text.find("zq").map(|i| text.get(i.saturating_sub(60)..).unwrap_or_default().chars().take(140).collect::<String>());
        assert_eq!(at, None, "{name}");
    }
    for word in STAYS.split_whitespace() {
        assert!(!parts_with(&after, word).is_empty(), "{word}");
    }
}

#[test]
fn the_document_itself_is_only_read() {
    let doc = opened();
    let before = (doc.core.clone(), doc.settings.clone(), doc.custom_props.len(), doc.glossary.len(), doc.passthrough.len(), ordinary(&doc));
    copy_of(&doc);
    let after = (doc.core.clone(), doc.settings.clone(), doc.custom_props.len(), doc.glossary.len(), doc.passthrough.len(), ordinary(&doc));
    assert!(before == after);
}

#[test]
fn the_copy_is_the_same_document_and_differs_only_in_its_names() {
    let doc = opened();
    let made = copy_of(&doc);
    let copy = io::open_bytes("copy.docx", &made).unwrap();
    let mut plain = io::open_bytes("plain.docx", &ordinary(&doc)).unwrap();
    // What its fields showed is gone from the copy, and nothing else: tested by its words above.
    for story in super::fields_with_names(&plain) {
        super::empty_fields(&mut plain, story);
    }
    for story in std::iter::once(wordcraft_doc::StoryRef::Body).chain(plain.parts.keys().map(|k| wordcraft_doc::StoryRef::Part(*k))) {
        assert_eq!(copy.plain_text(story), plain.plain_text(story), "{story:?}");
    }
    assert_eq!(copy.comments.len(), 2);
    assert_eq!(
        copy.comments.values().map(|c| (&c.parent, &c.date, c.resolved)).collect::<Vec<_>>(),
        plain.comments.values().map(|c| (&c.parent, &c.date, c.resolved)).collect::<Vec<_>>()
    );
    // The engine keeps one entry for changes with the same kind, date and author: here all are of one "Author".
    let changes = |d: &Document| {
        let mut all: Vec<String> = d.revisions.iter().map(|r| format!("{:?} {} {:?}", r.kind, r.date, r.move_name)).collect();
        all.sort();
        all.dedup();
        all
    };
    assert_eq!(changes(&copy), changes(&plain));
    assert!(copy.styles == plain.styles && copy.last_section.page_w == plain.last_section.page_w);
    assert_eq!((copy.media.len(), copy.settings.track_changes, copy.settings.default_tab), (plain.media.len(), true, plain.settings.default_tab));
    assert_eq!((&copy.core.title, &copy.core.created, &copy.core.modified), (&plain.core.title, &plain.core.created, &plain.core.modified));
    assert!(!copy.settings.remove_personal_info, "whoever goes on with the copy keeps their names");
    // Part by part: only these are other bytes than in an ordinary download.
    let (a, b): (BTreeMap<_, _>, BTreeMap<_, _>) = (everything(&ordinary(&doc)).into_iter().collect(), everything(&made).into_iter().collect());
    let other: Vec<&String> = b.iter().filter(|(n, t)| a.get(*n) != Some(*t)).map(|(n, _)| n).collect();
    for n in &other {
        let known = [
            "[Content_Types].xml",
            "_rels/.rels",
            "docProps/",
            "word/document.xml",
            "word/_rels/",
            "word/comments.xml",
            "word/settings.xml",
            "word/header",
            "word/footer",
            "word/footnotes.xml",
            "word/theme/",
            "word/media/file",
            "word/embeddings/file",
        ];
        assert!(known.iter().any(|k| n.starts_with(k)), "{n} differs too");
    }
}

#[test]
fn a_picture_and_a_file_inside_are_found_under_their_new_names() {
    let made = copy_of(&opened());
    let links = part(&made, "word/_rels/document.xml.rels");
    let mut parts = Parts::open(&made, MAX_TOTAL).unwrap();
    for (folder, end, bytes) in [("media", "png", PNG), ("embeddings", "xlsx", b"PK-not-a-table".as_slice())] {
        let name = parts.names.iter().find(|n| n.starts_with(&format!("word/{folder}/file")) && n.ends_with(end)).expect(folder).clone();
        assert!(links.contains(&format!("{folder}/{}", last(&name))), "{links}");
        assert_eq!(parts.read(&name).unwrap(), bytes);
    }
}

/// What the engine passes on as it stands in the file, and the ways a name can be written in it.
#[test]
fn names_in_what_is_passed_on_as_it_was_go_too() {
    let mut rules =
        Rules { renamed: BTreeMap::from([("word/media/jane doe.png".to_owned(), "word/media/file1.png".to_owned())]), ..Rules::default() };
    let mut out = |part: &str, xml: &str| rules.scrub(part, xml.as_bytes()).unwrap().map(|b| String::from_utf8(b).unwrap());
    let ns = format!(r#"xmlns:q="{W}" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:v="urn:schemas-microsoft-com:vml""#);
    let signature = format!(
        r#"<v:shape {ns}><v:imagedata o:title="Zq"/><o:signatureline o:suggestedsigner="Zq" o:suggestedsigner2="Zq" o:suggestedsigneremail="Zq" o:signinginstructions="Zq" issignatureline="t"/></v:shape>"#
    );
    assert_eq!(out("word/x.xml", &signature).unwrap(), format!(r#"<v:shape {ns}><v:imagedata/><o:signatureline issignatureline="t"/></v:shape>"#));
    let other_prefix = format!(
        "<q:p {ns}><!-- Zq --><?Zq?><q:ins q:id='1' q:author='Z\"q' /><q:smartTag><q:smartTagPr><q:attr q:val=\"Zq\"/></q:smartTagPr><q:r/></q:smartTag></q:p>"
    );
    assert_eq!(
        out("word/x.xml", &other_prefix).unwrap(),
        format!(r#"<q:p {ns}><q:ins q:id="1" q:author="Author"/><q:smartTag><q:r/></q:smartTag></q:p>"#)
    );
    let ink = r#"<ink xmlns="http://www.w3.org/2003/InkML"><annotation type="author">Zq</annotation><trace>1 2</trace></ink>"#;
    assert_eq!(out("word/ink/ink1.xml", ink).unwrap(), r#"<ink xmlns="http://www.w3.org/2003/InkML"><trace>1 2</trace></ink>"#);
    // Three ways to write where a part is; an address outside the file is nobody's part.
    for (part, target, new) in [
        ("word/_rels/document.xml.rels", "media/jane%20doe.png", Some("media/file1.png")),
        ("word/_rels/document.xml.rels", "/word/media/jane doe.png", Some("/word/media/file1.png")),
        ("word/charts/_rels/chart1.xml.rels", "../media/jane doe.png", Some("../media/file1.png")),
        ("_rels/.rels", "media/jane doe.png", None),
    ] {
        let rels = |t: &str, more: &str| {
            format!(
                r#"<Relationships xmlns="{PACKAGE}/relationships"><Relationship Id="r" Type="{OFFICE}/image" Target="{t}"{more}/></Relationships>"#
            )
        };
        assert_eq!(out(part, &rels(target, "")), new.map(|n| rels(n, "")), "{target}");
        assert_eq!(out(part, &rels(target, r#" TargetMode="External""#)), None, "{target}");
    }
    assert_eq!(out("word/x.xml", &format!(r#"<q:p {ns}><q:ins q:author="Author"/><q:r a='1'/></q:p>"#)), None, "nothing to do: the bytes stay");
}

#[test]
fn a_file_that_cannot_be_read_through_gives_no_copy() {
    let scrub = |xml: &[u8]| Rules::default().scrub("word/x.xml", xml);
    assert!(scrub(b"\xFF\xFE<\0a\0/\0>\0").is_err(), "another encoding");
    assert!(scrub(b"<!DOCTYPE a [<!ENTITY n 'Zq'>]><a>&n;</a>").is_err());
    // Each part by itself is within this limit, all of them together are not.
    let made = copy_of(&opened());
    let sizes = |limit: u64| {
        let mut parts = Parts::open(&made, limit).unwrap();
        parts.names.clone().iter().map(|n| parts.read(n).map(|b| b.len() as u64)).collect::<Result<Vec<_>, _>>()
    };
    let all = sizes(MAX_TOTAL).unwrap();
    let (largest, sum) = (*all.iter().max().unwrap(), all.iter().sum::<u64>());
    assert!(largest < sum && sizes(largest).is_err());
    assert!(sizes(sum).is_ok());
}

/// The check by itself: it finds each kind of name in a file that wasn't cleaned.
#[test]
fn the_check_finds_a_name_that_is_left() {
    let clean_one = || {
        let mut d = Document::from_text("words");
        d.settings.theme_name = wordcraft_doc::Settings::default().theme_name;
        d
    };
    assert_eq!(check(&copy_of(&clean_one())), Ok(()));
    assert!(check(&ordinary(&opened())).is_err());
    type Plant = fn(&mut Document);
    let plants: [(&str, Plant); 6] = [
        ("creator", |d| d.core.creator = "Zq".into()),
        ("last saved by", |d| d.core.last_modified_by = "Zq".into()),
        ("description", |d| d.core.description = "Zq".into()),
        ("category", |d| d.core.category = "Zq".into()),
        ("mark", |d| d.settings.remove_personal_info = true),
        ("template", |d| d.settings.attached_template = Some("file:///C:/Zq.dotx".into())),
    ];
    for (what, plant) in plants {
        let mut d = clean_one();
        plant(&mut d);
        assert!(check(&ordinary(&d)).is_err(), "{what}");
    }
}

/// A large document with many pictures: how long it takes (`--ignored --nocapture`).
#[test]
#[ignore = "a measurement"]
fn how_long_a_large_document_takes() {
    let mut doc = opened();
    let words = "Tea is on the long table and the soil is by the gate. ".repeat(12);
    let long = Document::from_text(&vec![words; 6000].join("\n"));
    doc.body.extend(long.body.iter().cloned());
    for i in 0..200u32 {
        // Bytes that don't pack.
        let mut x = u64::from(i) + 1;
        let noise = std::iter::repeat_with(|| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .take(400_000);
        doc.media.insert(format!("word/media/image{}.png", i + 10), std::sync::Arc::new(PNG.iter().copied().chain(noise).collect()));
    }
    let t = std::time::Instant::now();
    let plain = ordinary(&doc).len();
    let one = t.elapsed();
    let made = copy_of(&doc).len();
    println!("MEASURED ordinary {one:?} ({plain} bytes), without names {:?} ({made} bytes)", t.elapsed() - one);
}
