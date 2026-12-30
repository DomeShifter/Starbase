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

/// A one-page PDF (300 x 200 pt) with this page content.
fn pdf(content: &str) -> Vec<u8> {
    page((300, 200), content, None)
}

/// A one-page PDF of this size in points; `picture` is the page's object `/Scan`.
fn page((w, h): (u32, u32), content: &str, picture: Option<Vec<u8>>) -> Vec<u8> {
    let resources = if picture.is_some() { "/XObject << /Scan 5 0 R >>" } else { "" };
    let mut objs = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents 4 0 R /Resources << {resources} >> >>").into_bytes(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()).into_bytes(),
    ];
    objs.extend(picture);
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut at = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        at.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        out.extend(o);
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    let mut end = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for o in at {
        let _ = writeln!(end, "{o:010} 00000 n ");
    }
    let _ = write!(end, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
    out.extend(end.into_bytes());
    out
}

/// What the program answers for one PDF, with the least memory it is ever given: its JSON line, and the picture.
fn drawn(input: &[u8]) -> (serde_json::Value, Option<RgbaImage>) {
    let memory = (512u64 << 20).to_string();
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

#[test]
fn a_page_is_drawn_and_nonsense_is_refused() {
    near(middle(&pdf("1 0 0 rg 0 0 300 200 re f")), RED);
    near(middle(&pdf("")), [255, 255, 255]);
    let (head, img) = drawn(b"%PDF-1.4 nothing here");
    assert!(head["ok"] == false && img.is_none(), "{head}");
}

/// When memory runs short, the reader of a photo or a PDF is the one to end, set before it reads the file.
#[cfg(target_os = "linux")]
#[test]
fn the_reader_gives_way_when_memory_is_short() {
    for job in ["{}", r#"{"pdf": true}"#] {
        let mut reader = Server(
            Command::new(env!("CARGO_BIN_EXE_starsheets-server"))
                .args(["photo-worker", &(512u64 << 20).to_string(), job])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        );
        let score = || std::fs::read_to_string(format!("/proc/{}/oom_score_adj", reader.0.id())).unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        while score().trim() != "1000" {
            assert!(Instant::now() < end, "{job}: {}", score());
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(reader.0.try_wait().unwrap().is_none(), "{job}: still waiting for its file");
    }
}

/// A page of `size` points that is one scanned picture of `w` x `h` dots.
fn scan(size: (u32, u32), (w, h): (u32, u32), kind: &str, data: &[u8]) -> Vec<u8> {
    let head = format!(
        "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /BitsPerComponent 8 /ColorSpace {kind} /Length {} >>\nstream\n",
        data.len()
    );
    let picture = [head.as_bytes(), data, b"\nendstream"].concat();
    page(size, &format!("q {} 0 0 {} 0 0 cm /Scan Do Q", size.0, size.1), Some(picture))
}

/// A page scanned in colour at 600 dots an inch, as an office scanner writes it: 4960 x 7016 in one JPEG.
#[test]
fn a_big_scan_is_drawn() {
    let (w, h) = (4960, 7016);
    let paper = image::RgbImage::from_fn(w, h, |x, y| if y < h / 2 { image::Rgb([255, 0, 0]) } else { image::Rgb([(x % 251) as u8, 200, 90]) });
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85).encode_image(&paper).unwrap();
    near(middle(&scan((595, 842), (w, h), "/DeviceRGB /Filter /DCTDecode", &jpeg)), RED);
}

/// A running program, ended with the test.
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
        // What a photo gets in a small container.
        .env("STARBASE_PHOTOS_CHILD_MB", "512")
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
        std::fs::write(data.join(name), pdf("1 0 0 rg 0 0 300 200 re f")).unwrap();
    }
    std::fs::write(data.join("Damaged.pdf"), "%PDF-1.4 nothing here").unwrap();
    // An A3 page scanned for print, 600 dots an inch in four colours: needs more memory than a photo gets here.
    let mut dots = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    let line = [0u8, 255, 255, 0].repeat(7016);
    for _ in 0..9921 {
        dots.write_all(&line).unwrap();
    }
    let print = scan((842, 1191), (7016, 9921), "/DeviceCMYK /Filter /FlateDecode", &dots.finish().unwrap());
    std::fs::write(data.join("Print.pdf"), print).unwrap();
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
    let [r, g, b] = picture("Print.pdf").unwrap();
    assert!(r > 180 && g < 90 && b < 90, "{r} {g} {b}");
    std::fs::remove_file(&exe).unwrap();
    assert_eq!(picture("Two.pdf"), Err(404), "nobody to draw it");
    near(picture("One.pdf").unwrap(), RED);
    // That was not the file's fault: drawn as soon as somebody can.
    std::fs::copy(env!("CARGO_BIN_EXE_starsheets-server"), &exe).unwrap();
    near(picture("Two.pdf").unwrap(), RED);
}
