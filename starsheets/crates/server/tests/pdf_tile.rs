//! The Drive's picture of a PDF: drawn by `starsheets-server photo-worker` (src/photos/decode.rs), apart from
//! the server, as a photo's thumbnails are.
#![cfg(unix)]

use std::fmt::Write as _;
use std::io::Write as _;
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use image::RgbaImage;

/// A one-page PDF (300 x 200 pt) with this page content, these resources, and these objects from number 5 on.
fn pdf(content: &str, resources: &str, more: &[String]) -> Vec<u8> {
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Resources << {resources} >> >>"),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
    ];
    objs.extend_from_slice(more);
    let mut out = "%PDF-1.7\n".to_string();
    let mut at = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        at.push(out.len());
        let _ = write!(out, "{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for o in at {
        let _ = writeln!(out, "{o:010} 00000 n ");
    }
    let _ = write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
    out.into_bytes()
}

/// What the program answers for one PDF: its JSON line, and the picture.
fn drawn(input: &[u8]) -> (serde_json::Value, Option<RgbaImage>) {
    let memory = (1536u64 << 20).to_string();
    let mut child = Command::new(env!("CARGO_BIN_EXE_starsheets-server"))
        .args(["photo-worker", &memory, r#"{"pdf": true}"#])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{}", out.status);
    let nl = out.stdout.iter().position(|&b| b == b'\n').unwrap();
    let head: serde_json::Value = serde_json::from_slice(&out.stdout[..nl]).unwrap();
    let png = &out.stdout[nl + 1..];
    if head["ok"] == true {
        assert_eq!(head["thumbs"][0][2].as_u64(), Some(png.len() as u64), "{head}");
    }
    (head, image::load_from_memory(png).ok().map(|i| i.to_rgba8()))
}

/// The colour in the middle of the page's picture (360 x 240).
fn middle(input: &[u8]) -> [u8; 3] {
    let (head, img) = drawn(input);
    let img = img.unwrap_or_else(|| panic!("{head}"));
    assert_eq!((img.width(), img.height()), (360, 240));
    let [r, g, b, _] = img.get_pixel(180, 120).0;
    [r, g, b]
}

fn near(got: [u8; 3], want: [u8; 3]) {
    assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 12), "{got:?}, not {want:?}");
}

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];

#[test]
fn a_page_is_drawn_and_nonsense_is_refused() {
    near(middle(&pdf("1 0 0 rg 0 0 300 200 re f", "", &[])), RED);
    near(middle(&pdf("", "", &[])), [255, 255, 255]);
    let (head, img) = drawn(b"%PDF-1.4 nothing here");
    assert!(head["ok"] == false && img.is_none(), "{head}");
}

/// Colours that lead from one to the next, as drawing programs write them: spot colours whose shade comes from
/// a list of functions, each holding the next, and patterns based on colour spaces.
#[test]
fn colours_that_lead_to_other_colours_are_drawn() {
    // Tint 1 is `end`, through `n` functions, each one the only part of the one before.
    let spot = |n: usize, end: &str| {
        let mut more = vec!["[/Separation /Spot /DeviceRGB 6 0 R]".to_string()];
        more.extend((0..n).map(|i| format!("<< /FunctionType 3 /Domain [0 1] /Functions [{} 0 R] /Bounds [] /Encode [0 1] >>", 7 + i)));
        more.push(format!("<< /FunctionType 2 /Domain [0 1] /C0 [1 1 1] /C1 [{end}] /N 1 >>"));
        pdf("/Spot cs 1 scn 0 0 300 200 re f", "/ColorSpace << /Spot 5 0 R >>", &more)
    };
    for n in [0, 1, 20] {
        near(middle(&spot(n, "1 0 0")), RED);
        near(middle(&spot(n, "0 1 0")), GREEN);
    }
    // A list of colours over a spot colour over RGB: the second one of the list.
    let listed = |end: &str| {
        let more = [
            "[/Indexed 6 0 R 1 <00FF>]".to_string(),
            "[/Separation /Spot /DeviceRGB 7 0 R]".to_string(),
            format!("<< /FunctionType 2 /Domain [0 1] /C0 [1 1 1] /C1 [{end}] /N 1 >>"),
        ];
        pdf("/List cs 1 sc 0 0 300 200 re f", "/ColorSpace << /List 5 0 R >>", &more)
    };
    near(middle(&listed("1 0 0")), RED);
    near(middle(&listed("0 1 0")), GREEN);
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(exe: &Path, root: &Path) -> (Server, String) {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = Command::new(exe)
        .env("STORE", root.join("data"))
        .env("STARBASE_PHOTOS_CACHE", root.join("cache"))
        .env("STARBASE_AUTH", "off")
        .env("PORT", port.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let server = Server(child);
    let end = Instant::now() + Duration::from_secs(60);
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < end, "the server did not start");
        std::thread::sleep(Duration::from_millis(50));
    }
    (server, format!("http://127.0.0.1:{port}/api/files"))
}

/// The real server gives the picture, and draws it with a second start of its own program: once that is gone,
/// a PDF without a picture yet gets its icon, and the ones drawn before keep theirs.
#[test]
fn the_server_has_it_drawn_by_its_own_program() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    for name in ["One.pdf", "Two.pdf"] {
        std::fs::write(data.join(name), pdf("1 0 0 rg 0 0 300 200 re f", "", &[])).unwrap();
    }
    std::fs::write(data.join("Damaged.pdf"), "%PDF-1.4 nothing here").unwrap();
    let exe = root.path().join("server");
    std::fs::copy(env!("CARGO_BIN_EXE_starsheets-server"), &exe).unwrap();
    let (_server, files) = start(&exe, root.path());
    let list: serde_json::Value = serde_json::from_str(&ureq::get(&files).call().unwrap().body_mut().read_to_string().unwrap()).unwrap();
    let picture = |name: &str| -> Result<[u8; 3], u16> {
        let id = list["files"].as_array().unwrap().iter().find(|f| f["name"] == name).unwrap()["id"].as_str().unwrap();
        match ureq::get(format!("{files}/{id}/thumb")).call() {
            Ok(mut r) => {
                let img = image::load_from_memory(&r.body_mut().read_to_vec().unwrap()).unwrap().to_rgba8();
                let [r, g, b, _] = img.get_pixel(180, 120).0;
                Ok([r, g, b])
            }
            Err(ureq::Error::StatusCode(s)) => Err(s),
            Err(e) => panic!("{e}"),
        }
    };
    near(picture("One.pdf").unwrap(), RED);
    assert_eq!(picture("Damaged.pdf"), Err(404));
    std::fs::remove_file(&exe).unwrap();
    assert_eq!(picture("Two.pdf"), Err(404), "nobody to draw it");
    near(picture("One.pdf").unwrap(), RED);
}
