//! A picture of any egui UI without a GPU, for tests: run the UI for a few frames, then fill its
//! triangles into an RGBA buffer on the CPU (textures sampled nearest, premultiplied alpha). Good
//! enough to LOOK at a page in a test (layout, colours, text), not a pixel-exact renderer.

use egui::{Color32, Context, Pos2, Rect, TextureId, Ui, Vec2};
use std::collections::HashMap;

/// An RGBA picture, `width` × `height`, rows top to bottom.
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Runs `ui_fn` in a central panel of `size` points (1 pixel per point) for `frames` frames on
/// `ctx` (set its fonts and look first), then draws the last frame.
pub fn render(ctx: &Context, size: Vec2, frames: usize, mut ui_fn: impl FnMut(&mut Ui)) -> Shot {
    let mut textures: HashMap<TextureId, (usize, usize, Vec<Color32>)> = HashMap::new();
    let mut last = None;
    for _ in 0..frames.max(1) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, &mut ui_fn);
        });
        for (id, delta) in out.textures_delta.set.iter().flat_map(|(id, ds)| ds.iter().map(move |d| (id, d))) {
            #[allow(unreachable_patterns)]
            let img = match &delta.image {
                egui::ImageData::Color(img) => img.clone(),
                _ => continue,
            };
            let [w, h] = img.size;
            match delta.pos {
                None => {
                    textures.insert(*id, (w, h, img.pixels.clone()));
                }
                Some([x0, y0]) => {
                    if let Some((tw, _, px)) = textures.get_mut(id) {
                        for y in 0..h {
                            for x in 0..w {
                                px[(y0 + y) * *tw + x0 + x] = img.pixels[y * w + x];
                            }
                        }
                    }
                }
            }
        }
        out.textures_delta.clear();
        last = Some(out.shapes);
    }
    let (width, height) = (size.x as usize, size.y as usize);
    let mut px = vec![[0.0f32; 4]; width * height];
    for clipped in ctx.tessellate(last.unwrap_or_default(), 1.0) {
        let egui::epaint::Primitive::Mesh(mesh) = clipped.primitive else { continue };
        let clip = clipped.clip_rect.intersect(Rect::from_min_size(Pos2::ZERO, size));
        let tex = textures.get(&mesh.texture_id);
        for tri in mesh.indices.as_chunks::<3>().0 {
            let v = [&mesh.vertices[tri[0] as usize], &mesh.vertices[tri[1] as usize], &mesh.vertices[tri[2] as usize]];
            fill_triangle(&mut px, width, clip, v, tex);
        }
    }
    let rgba = px.iter().flat_map(|p| p.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)).collect();
    Shot { width: width as u32, height: height as u32, rgba }
}

fn fill_triangle(px: &mut [[f32; 4]], width: usize, clip: Rect, v: [&egui::epaint::Vertex; 3], tex: Option<&(usize, usize, Vec<Color32>)>) {
    let edge = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let area = edge(v[0].pos, v[1].pos, v[2].pos);
    if area.abs() < 1e-6 {
        return;
    }
    let lo = |f: fn(&Pos2) -> f32| v.iter().map(|v| f(&v.pos)).fold(f32::MAX, f32::min);
    let hi = |f: fn(&Pos2) -> f32| v.iter().map(|v| f(&v.pos)).fold(f32::MIN, f32::max);
    let (x0, x1) = (lo(|p| p.x).max(clip.left()).floor() as i64, hi(|p| p.x).min(clip.right()).ceil() as i64);
    let (y0, y1) = (lo(|p| p.y).max(clip.top()).floor() as i64, hi(|p| p.y).min(clip.bottom()).ceil() as i64);
    for y in y0.max(0)..y1 {
        for x in x0.max(0)..x1 {
            let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            let w = [edge(v[1].pos, v[2].pos, p) / area, edge(v[2].pos, v[0].pos, p) / area, edge(v[0].pos, v[1].pos, p) / area];
            if w.iter().any(|w| *w < 0.0) || x as usize >= width {
                continue;
            }
            let mix = |f: &dyn Fn(&egui::epaint::Vertex) -> f32| w[0] * f(v[0]) + w[1] * f(v[1]) + w[2] * f(v[2]);
            let mut src = [0usize, 1, 2, 3].map(|i| mix(&|v| v.color.to_array()[i] as f32 / 255.0));
            if let Some((tw, th, tp)) = tex {
                let (u, t) = (mix(&|v| v.uv.x), mix(&|v| v.uv.y));
                let tx = ((u * *tw as f32) as usize).min(tw - 1);
                let ty = ((t * *th as f32) as usize).min(th - 1);
                let s = tp[ty * tw + tx].to_array();
                for (i, c) in src.iter_mut().enumerate() {
                    *c *= s[i] as f32 / 255.0;
                }
            }
            let d = &mut px[y as usize * width + x as usize];
            let keep = 1.0 - src[3];
            for (d, s) in d.iter_mut().zip(src) {
                *d = s + *d * keep;
            }
        }
    }
}
