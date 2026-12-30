//! Card 552: some network shares list a link as the file it points to. A walk takes a file it knows as the
//! listing gives it, so a link put in its place keeps the file's id. No way to read or copy a file follows it.

use std::collections::HashMap;
use std::io::Read;

use serde_json::Value;

use super::*;
use crate::contentsearch::tests::docx;
use crate::store::tests::{Listing, set_listing};
use crate::tests::{owned, send};

/// The files that are replaced: a text, a document, a spreadsheet and a picture.
const NAMES: [&str; 4] = ["words.txt", "plan.docx", "sums.csv", "pic.png"];

fn fill(dir: &std::path::Path, word: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("words.txt"), format!("a {word} in the text")).unwrap();
    docx(&dir.join("plan.docx"), &[format!("A {word} in the plan").as_str()]);
    std::fs::write(dir.join("sums.csv"), format!("{word},1\n")).unwrap();
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(20 + word.len() as u32, 10).write_to(&mut png, image::ImageFormat::Png).unwrap();
    std::fs::write(dir.join("pic.png"), png.into_inner()).unwrap();
}

/// What a zip holds, by name.
fn unzipped(bytes: &[u8]) -> HashMap<String, Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
    let names: Vec<String> = z.file_names().map(str::to_string).collect();
    names
        .into_iter()
        .filter(|n| !n.ends_with('/'))
        .map(|n| {
            let mut out = Vec::new();
            z.by_name(&n).unwrap().read_to_end(&mut out).unwrap();
            (n, out)
        })
        .collect()
}

#[tokio::test]
async fn no_way_to_a_file_follows_a_link_that_took_its_place() {
    let (app, ip, boss) = owned().await;
    let store = &app.store;
    let (dir, outside) = (store.full("boss/Box"), crate::testapp::temp_folder("starsheets-552links"));
    fill(&dir, "wombat");
    fill(&outside, "kangaroo");
    std::fs::write(dir.join("stays.txt"), "a platypus stays").unwrap();
    std::fs::create_dir_all(store.full("boss/To")).unwrap();
    let ids = || -> HashMap<String, String> {
        let _g = crate::store::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        store.synced_folders().unwrap();
        store.synced_index().unwrap().into_iter().map(|(id, p)| (p, id)).collect()
    };
    let before = ids();
    let ask = |method: &'static str, url: String, body: Vec<u8>| {
        let (app, ip, boss) = (app.clone(), ip.clone(), boss.clone());
        async move { send(&app, &ip, method, &url, &boss, &[("origin", "http://192.168.1.5:8080"), ("if-match", "*")], body).await }
    };
    let id = |name: &str| before[&format!("boss/Box/{name}")].clone();
    let ways = |name: &str| {
        let id = id(name);
        let picture = if name == "pic.png" { vec![format!("/api/files/{id}/raw")] } else { vec![] };
        let look = if name == "sums.csv" || name == "plan.docx" { vec![] } else { vec![format!("/api/files/{id}/preview")] };
        [vec![format!("/api/files/{id}"), format!("/api/zip?files={id}")], picture, look].concat()
    };
    let hits = |v: &Value| v.to_string();
    // Each way works on the file itself.
    for name in NAMES {
        for url in ways(name) {
            assert_eq!(ask("GET", url.clone(), vec![]).await.status, 200, "{url} of {name}");
        }
    }
    let found = ask("GET", "/api/content-search?q=wombat".into(), vec![]).await;
    assert!(found.status == 200 && hits(&found.json).contains(&id("words.txt")), "{}", found.json);

    for name in NAMES {
        std::fs::remove_file(dir.join(name)).unwrap();
        std::os::unix::fs::symlink(outside.join(name), dir.join(name)).unwrap();
    }
    set_listing(&store.root, Listing::LinksAsFiles);
    assert_eq!(ids(), before, "on such a share the ids stay");
    let theirs: Vec<Vec<u8>> = NAMES.iter().map(|n| std::fs::read(outside.join(n)).unwrap()).collect();
    let holds = |bytes: &[u8]| theirs.iter().any(|t| bytes.windows(t.len()).any(|w| w == t)) || String::from_utf8_lossy(bytes).contains("kangaroo");

    let list = ask("GET", "/api/files".into(), vec![]).await;
    assert!(list.status == 200 && list.json.to_string().contains("stays.txt"), "{}", list.json);
    for name in NAMES {
        assert!(!list.json["files"].as_array().unwrap().iter().any(|f| f["name"] == name), "{name} is listed");
        for url in ways(name).into_iter().chain([format!("/api/files/{}/thumb", id(name))]) {
            let g = ask("GET", url.clone(), vec![]).await;
            assert!(g.status >= 400 && !holds(&g.bytes), "{url} of {name}: {}", g.status);
        }
        // Not copied, and nothing written through it.
        let g = ask("POST", format!("/api/files/{}/copy?folder=boss/To", id(name)), vec![]).await;
        assert_eq!(g.status, 404, "copy of {name}: {}", g.json);
        let g = ask("PUT", format!("/api/files/{}", id(name)), b"written".to_vec()).await;
        assert!(g.status >= 400, "save of {name}: {}", g.status);
    }
    // Searching inside files.
    for q in ["kangaroo", "wombat"] {
        let g = ask("GET", format!("/api/content-search?q={q}"), vec![]).await;
        assert_eq!(g.status, 200);
        assert!(!NAMES.iter().any(|n| hits(&g.json).contains(&id(n))), "{q}: {}", g.json);
    }
    // The folder as a zip and as a copy: the rest of it, without the links.
    let g = ask("GET", "/api/zip?folders=boss/Box".into(), vec![]).await;
    assert_eq!(g.status, 200, "one link does not cost the whole zip: {}", g.json);
    let zip = unzipped(&g.bytes);
    assert_eq!(zip.keys().collect::<Vec<_>>(), ["Box/stays.txt"]);
    let g = ask("POST", "/api/folders/copy?path=boss/Box&to=boss/To".into(), vec![]).await;
    assert!((200..300).contains(&g.status), "{}", g.json);
    // Several at once: a job, or refused.
    let all: Vec<String> = NAMES.iter().map(|n| id(n)).collect();
    let g = ask("POST", "/api/files/batch".into(), json!({"op": "copy", "folder": "boss/To", "ids": all}).to_string().into_bytes()).await;
    if let Some(job) = g.json["job"].as_str() {
        let t = std::time::Instant::now();
        while ask("GET", format!("/api/files/batch/{job}"), vec![]).await.json["state"] == "running" {
            assert!(t.elapsed().as_secs() < 60, "the copy never ends");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }
    let there = |folder: &str| -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(store.full(folder)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    };
    assert_eq!(there("boss/To"), ["Box"], "no copy of a link, no empty file");
    assert_eq!(there("boss/To/Box"), ["stays.txt"]);
    for (name, was) in NAMES.iter().zip(&theirs) {
        assert_eq!(&std::fs::read(outside.join(name)).unwrap(), was, "{name} outside is as it was");
    }
    let _ = std::fs::remove_dir_all(&store.root);
    let _ = std::fs::remove_dir_all(&outside);
}
