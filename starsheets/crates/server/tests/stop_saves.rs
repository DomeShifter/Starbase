//! Card 419: the real server program, stopped the way a release stops it (SIGTERM) while someone
//! types in a spreadsheet. The file then holds exactly the changes the tab was told were applied:
//! nothing accepted is lost, and nothing unanswered is in it (the tab sends those again after
//! reconnecting, so they would be there twice).
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use gridcraft_engine::Session;
use serde_json::{Value, json};
use starsheets_sync::{self as sync, Change, ToClient, ToServer};

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn start(root: &Path, port: u16) -> Server {
    let child = Command::new(env!("CARGO_BIN_EXE_starsheets-server"))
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
    server
}

/// A minimal WebSocket client (whole frames only, which is what the server sends).
struct Tab {
    sock: TcpStream,
    session: Session,
    seq: u64,
    cseq: u64,
}

impl Tab {
    fn open(port: u16, file: &str) -> Tab {
        let mut sock = TcpStream::connect(("127.0.0.1", port)).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        write!(
            sock,
            "GET /api/live HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        )
        .unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut b = [0u8];
            sock.read_exact(&mut b).unwrap();
            head.push(b[0]);
        }
        assert!(head.starts_with(b"HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
        let mut t = Tab { sock, session: Session::new(), seq: 0, cseq: 0 };
        t.send(&ToServer::Hello {
            file: file.into(),
            build: String::new(),
            client: "tab".into(),
            protocol: sync::PROTOCOL,
            have: None,
            page: None,
            last: None,
        })
        .unwrap();
        loop {
            if let ToClient::Welcome { seq, workbook, .. } = t.next().expect("a welcome") {
                t.session.execute("file.new", json!({})).unwrap();
                sync::set_workbook(&mut t.session, sync::workbook_from_json(&workbook.unwrap(), None).unwrap());
                t.session.sync_log = Some(Vec::new());
                t.seq = seq;
                return t;
            }
        }
    }

    fn send(&mut self, m: &ToServer) -> std::io::Result<()> {
        let body = serde_json::to_vec(m).unwrap();
        // A client's frames must be masked; a mask of zeros leaves the bytes as they are.
        let mut frame = vec![0x81, 0x80 | 126];
        frame.extend(u16::try_from(body.len()).expect("a small message").to_be_bytes());
        frame.extend([0; 4]);
        frame.extend(body);
        self.sock.write_all(&frame)
    }

    /// The next message; `None` once the server has said goodbye properly (a Close frame).
    fn next(&mut self) -> Option<ToClient> {
        loop {
            let mut h = [0u8; 2];
            self.sock.read_exact(&mut h).expect("the connection ends with a Close frame, never cut off");
            let len = match h[1] & 0x7f {
                126 => {
                    let mut b = [0u8; 2];
                    self.sock.read_exact(&mut b).unwrap();
                    usize::from(u16::from_be_bytes(b))
                }
                127 => {
                    let mut b = [0u8; 8];
                    self.sock.read_exact(&mut b).unwrap();
                    usize::try_from(u64::from_be_bytes(b)).unwrap()
                }
                n => usize::from(n),
            };
            let mut body = vec![0u8; len];
            self.sock.read_exact(&mut body).unwrap();
            match h[0] & 0x0f {
                1 => return Some(serde_json::from_slice(&body).unwrap()),
                2 => return Some(serde_json::from_str(&sync::unpack(&body).unwrap()).unwrap()),
                8 => {
                    assert_eq!(body, sync::ALL_ANSWERED.to_be_bytes(), "it says that every answer was sent");
                    return None;
                }
                _ => {}
            }
        }
    }

    /// Types into a cell and sends it, as the web app does; the change's number.
    fn type_in(&mut self, cell: &str, text: &str) -> std::io::Result<u64> {
        self.session.execute("cell.set", json!({"cell": cell, "input": text})).unwrap();
        let st = self.session.sync_log.replace(Vec::new()).unwrap().pop().unwrap();
        let fp = sync::change_fingerprint(&st.before, &st.after);
        let change = Change::Cmd { sheet: st.sheet, sel: st.selection, id: st.id, params: st.params, locale: sync::InputLocale::current(), fp };
        self.cseq += 1;
        self.send(&ToServer::Change { cseq: self.cseq, base: self.seq, made: Some(self.seq), change })?;
        Ok(self.cseq)
    }

    fn wait_applied(&mut self, want: u64) {
        loop {
            if let ToClient::Applied { cseq, .. } = self.next().expect("the answer")
                && cseq == want
            {
                return;
            }
        }
    }
}

#[test]
fn a_stopped_server_keeps_exactly_what_it_accepted() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    for name in ["one.csv", "two.csv"] {
        std::fs::write(data.join(name), "a,b\n1,2\n").unwrap();
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut server = start(root.path(), port);
    let list: Value =
        serde_json::from_str(&ureq::get(format!("http://127.0.0.1:{port}/api/files")).call().unwrap().body_mut().read_to_string().unwrap()).unwrap();
    let id = |name: &str| -> String {
        let files = list["files"].as_array().unwrap_or_else(|| panic!("{list}"));
        files.iter().find(|f| f["name"] == name).unwrap_or_else(|| panic!("{list}"))["id"].as_str().unwrap().to_string()
    };
    let (one_id, two_id) = (id("one.csv"), id("two.csv"));
    let (mut one, mut two) = (Tab::open(port, &one_id), Tab::open(port, &two_id));
    let n = one.type_in("C1", "typed-one").unwrap();
    one.wait_applied(n);
    let n = two.type_in("C1", "typed-two").unwrap();
    two.wait_applied(n);

    // Stopped at once, with the first person still typing.
    let stopped = Instant::now();
    assert!(Command::new("kill").arg("-TERM").arg(server.0.id().to_string()).status().unwrap().success());
    let mut sent = Vec::new();
    for k in 1..=60u64 {
        let text = format!("late-{k:02}");
        let Ok(cseq) = one.type_in(&format!("D{k}"), &text) else { break };
        sent.push((cseq, text));
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut applied = Vec::new();
    while let Some(m) = one.next() {
        if let ToClient::Applied { cseq, .. } = m {
            applied.push(cseq);
        }
    }
    while two.next().is_some() {}
    let status = server.0.wait().unwrap();
    assert!(status.success(), "{status}");
    assert!(stopped.elapsed() < Duration::from_secs(9), "inside Docker's 10 s: {:?}", stopped.elapsed());

    let read = |name: &str| std::fs::read_to_string(data.join(name)).unwrap();
    assert!(read("two.csv").contains("typed-two"), "{}", read("two.csv"));
    let file = read("one.csv");
    assert!(file.contains("typed-one"), "{file}");
    for (cseq, text) in &sent {
        assert_eq!(file.contains(text.as_str()), applied.contains(cseq), "{text}: in the file exactly when it was answered\n{file}");
    }

    // Reconnecting shows it all.
    let _again = start(root.path(), port);
    let t = Tab::open(port, &one_id);
    let cell = gridcraft_engine::core::CellRef::parse("C1").unwrap();
    assert_eq!(t.session.active().unwrap().wb.sheets[0].value(cell), gridcraft_engine::core::Value::Text("typed-one".into()));
}
