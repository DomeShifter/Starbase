#!/usr/bin/env python3
"""Card 130 mockup gate: live shots of Drive Settings, Sheets Settings and the music bar at 1280x800, 960x720 and
640x480, light and dark, for a mockup | live side-by-side, plus MEASURED edges (ALIGN_CHECK) printed as JSON lines.
Run: card130_mockup_gate.py http://<host>:<port> --browser chromium|firefox
Uploads a 20 s tone (tone1.wav, made with the stdlib) into the account's folder 'Music c130' for the bar.
Shots: shots/<browser>-g130-<what>-<theme>-<width>.png. Missing targets FAIL (no silent passes)."""
import json, os, sys, time
from urllib.parse import quote
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

SIZES = ((1280, 800), (960, 720), (640, 480))


def rect(r):
    if isinstance(r, dict):
        return [r["x"], r["y"], r.get("w", r.get("width", 0)), r.get("h", r.get("height", 0))]
    return list(r[:4])


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    bad = []
    S = ui.Session(br, base=base); S.sign_in("ada")
    def tg(): return S.snapshot().get("targets", {})
    def need(name):
        t = tg()
        if name not in t: bad.append(name); print("FAIL missing target", name, flush=True); return None
        return rect(t[name])
    import io, math, struct, wave
    buf = io.BytesIO()
    with wave.open(buf, "wb") as wf:
        wf.setnchannels(1); wf.setsampwidth(2); wf.setframerate(44100)
        wf.writeframes(b"".join(struct.pack("<h", int(8000 * math.sin(2 * math.pi * 440 * i / 44100))) for i in range(44100 * 20)))
    data = buf.getvalue()
    S.open("drive", path="/?test"); time.sleep(2)
    import base64
    r = S.pg.evaluate("""async (b64) => {
      const f = await (await fetch('/api/folders?name=Music%20c130', {method: 'POST'})).json();
      const bin = Uint8Array.from(atob(b64), c => c.charCodeAt(0));
      const u = await fetch('/api/files?folder=' + encodeURIComponent(f.path) + '&name=tone1.wav&as_is=1', {method: 'POST', body: bin});
      return [f.path, u.status];
    }""", base64.b64encode(data).decode())
    folder = r[0]; print("upload", r, flush=True)
    # Does THIS browser have an audio sink? Unmuted play of a data: URI, then 3 s later look for an error (Firefox without
    # an audio device reports error code 3 OnMediaSinkAudioError after "playing"). No sink = SKIP the play assertion.
    sink = S.pg.evaluate("""(b64) => new Promise(res => {
      const a = new Audio(); const t = setTimeout(() => res('timeout'), 10000);
      a.addEventListener('playing', () => setTimeout(() => { clearTimeout(t); res(a.error ? 'error ' + a.error.code + ' ' + a.error.message : 'ok'); }, 3000));
      a.addEventListener('error', () => { clearTimeout(t); res('error ' + a.error.code + ' ' + a.error.message); });
      a.src = 'data:audio/wav;base64,' + b64; a.play().catch(e => { clearTimeout(t); res('reject ' + e.name); });
    })""", base64.b64encode(data).decode())
    has_sink = sink == "ok"
    print("AUDIO_SINK", sink, "" if has_sink else "SKIP: no audio device in this test browser; the play assertion is skipped", flush=True)
    for dark in ((False,) if "--quick" in a else (False, True)):
        th = "dark" if dark else "light"
        # The look lives in the ACCOUNT (Settings > Appearance > Save); the localStorage key is ignored.
        S.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
        S.open("drive", path="/?test"); time.sleep(3)
        S.click_text("account:avatar", button=3)
        if S.wait_for(lambda: "settings:window" in tg(), secs=10):
            S.click_text("settings:tab:Appearance"); time.sleep(1)
            S.click_text(f"appearance:scheme:{th}"); time.sleep(1)
            S.click_text("settings:save"); time.sleep(2)
            S.open("drive", path="/?test"); time.sleep(3)
            px = S.pg.screenshot(clip={"x": 700, "y": 300, "width": 1, "height": 1})
            from PIL import Image; import io
            lum = sum(Image.open(io.BytesIO(px)).convert("RGB").getpixel((0, 0))) / 3
            print("LOOK", th, "page lum", lum, flush=True)
            if (lum < 100) != dark: bad.append("look not applied " + th)
        else:
            bad.append("set look " + th)
        for (w, h) in (SIZES[:1] if "--quick" in a else SIZES):
            S.pg.set_viewport_size({"width": w, "height": h})
            def shot(n): S.pg.screenshot(path=f"shots/{br}-g130-{n}-{th}-{w}.png")
            out = {"browser": br, "theme": th, "vw": w, "vh": h}
            S.open("drive", path="/?test"); time.sleep(3)
            S.click_text("account:avatar", button=3)
            if S.wait_for(lambda: "settings:window" in tg(), secs=10):
                t = tg()
                out["drive"] = {k: rect(v) for k, v in t.items() if k.startswith("settings:") and not k.startswith("settings:folders:server:row")}
                shot("drive-settings")
                S.click_text("settings:cancel"); time.sleep(0.5)
            else:
                bad.append(f"drive settings {th} {w}")
            S.open("sheets"); time.sleep(4)
            S.click_text("menu:File"); time.sleep(0.5)
            S.click_text("Settings")
            if S.wait_for(lambda: "settings:tab:This spreadsheet" in tg(), secs=10):
                t = tg()
                out["sheets"] = {k: rect(v) for k, v in t.items() if k.startswith("settings:")}
                shot("sheets-settings")
                S.click_text("settings:cancel"); time.sleep(0.5)
            else:
                bad.append(f"sheets settings {th} {w}")
            S.open("drive", path=f"/?test&dir={quote(folder)}"); time.sleep(3)
            try:
                S.double_click_text("item:tone1.wav")
            except Exception as e:
                print("FAIL open song", e, [k for k in tg() if k.startswith("item:")][:8], flush=True); bad.append("song")
            if S.wait_for(lambda: "music_bar" in tg(), secs=15):
                t = tg(); out["bar"] = {k: rect(v) for k, v in t.items() if k.startswith("music_")}
                time.sleep(3)
                bar_err = S.snapshot("home.musicBar.error")
                if has_sink and bar_err:
                    bad.append(f"music bar error {th} {w}"); print("FAIL music bar shows an error although the browser can play audio", flush=True)
                elif not has_sink:
                    print("SKIP play assertion (no audio sink); bar error flag =", bar_err, flush=True)
                shot("music")
            else:
                bad.append(f"music bar {th} {w}")
            print("MEASURE " + json.dumps(out), flush=True)
    print("RESULT", "FAIL " + str(bad) if bad else "ok", flush=True)
    sys.exit(1 if bad else 0)


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/g130", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


if __name__ == "__main__":
    launcher() if "--remote" not in sys.argv else main()
