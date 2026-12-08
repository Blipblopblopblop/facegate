//! Capture lit/dark frame pairs from the IR camera and print liveness features.
//! Usage: `liveness_probe <model_dir> <out_dir> [frames]`. Writes eye crops as PGM.
use std::path::Path;

use facegate_core::frame::GrayFrame;
use facegate_vision::Pipeline;

fn region_mean(f: &GrayFrame, x0: f32, y0: f32, w: f32, h: f32) -> f32 {
    let (mut s, mut n) = (0f64, 0u32);
    for y in y0.max(0.0) as usize..((y0 + h) as usize).min(f.height) {
        for x in x0.max(0.0) as usize..((x0 + w) as usize).min(f.width) {
            s += f64::from(f.data[y * f.width + x]);
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { (s / f64::from(n)) as f32 }
}

fn patch(f: &GrayFrame, cx: f32, cy: f32, r: f32) -> Vec<u8> {
    let mut v = Vec::new();
    for y in (cy - r) as isize..=(cy + r) as isize {
        for x in (cx - r) as isize..=(cx + r) as isize {
            v.push(f.get(x, y));
        }
    }
    v
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = Pipeline::load(Path::new(&a[1])).unwrap();
    let out = Path::new(&a[2]);
    std::fs::create_dir_all(out).unwrap();
    let n: usize = a.get(3).map_or(30, |s| s.parse().unwrap());
    let dev = facegate_camera::find_ir().unwrap().expect("no IR camera").device;
    let mut cam = facegate_camera::capture::Camera::open(&dev).unwrap();
    let frames: Vec<GrayFrame> = (0..n).map(|_| cam.frame().unwrap()).collect();
    drop(cam);
    for i in 1..frames.len() {
        let (cur, prev) = (&frames[i], &frames[i - 1]);
        if cur.mean() < prev.mean() + 15.0 {
            continue; // want lit frame following a dark frame
        }
        let Some(face) = p.locate(cur, None).unwrap() else {
            println!("frame {i}: lit, no face");
            continue;
        };
        let fr = region_mean(cur, face.x, face.y, face.width, face.height)
            - region_mean(prev, face.x, face.y, face.width, face.height);
        let bw = cur.width as f32 * 0.15;
        let bg = (region_mean(cur, 0.0, 0.0, bw, cur.height as f32)
            + region_mean(cur, cur.width as f32 - bw, 0.0, bw, cur.height as f32))
            / 2.0
            - (region_mean(prev, 0.0, 0.0, bw, prev.height as f32)
                + region_mean(prev, prev.width as f32 - bw, 0.0, bw, prev.height as f32))
                / 2.0;
        let (re, le) = (face.landmarks[0], face.landmarks[1]);
        let eye_d = ((re.0 - le.0).powi(2) + (re.1 - le.1).powi(2)).sqrt();
        let r = (eye_d * 0.2).max(3.0);
        let mut glints = Vec::new();
        for (k, e) in [re, le].iter().enumerate() {
            let lit = patch(cur, e.0, e.1, r);
            let dark = patch(prev, e.0, e.1, r);
            let mut sorted = lit.clone();
            sorted.sort_unstable();
            let max = *sorted.last().unwrap();
            let med = sorted[sorted.len() / 2];
            let dmax = *dark.iter().max().unwrap();
            glints.push(format!("max {max} med {med} darkmax {dmax}"));
            let side = (2.0 * r) as usize + 1;
            let mut pgm = format!("P5 {side} {side} 255\n").into_bytes();
            pgm.extend_from_slice(&lit);
            std::fs::write(out.join(format!("f{i:02}_eye{k}.pgm")), pgm).unwrap();
        }
        // Brightest diffuse skin: 99th percentile of the face box excluding eye discs.
        let mut skin = Vec::new();
        for y in face.y.max(0.0) as usize..((face.y + face.height) as usize).min(cur.height) {
            for x in face.x.max(0.0) as usize..((face.x + face.width) as usize).min(cur.width) {
                let near = [re, le]
                    .iter()
                    .any(|e| (x as f32 - e.0).powi(2) + (y as f32 - e.1).powi(2) < (r * 1.5).powi(2));
                if !near {
                    skin.push(cur.data[y * cur.width + x]);
                }
            }
        }
        skin.sort_unstable();
        let p99 = skin[skin.len() * 99 / 100];
        let peaks: Vec<u8> =
            [re, le].iter().map(|e| *patch(cur, e.0, e.1, r).iter().max().unwrap()).collect();
        println!(
            "frame {i}: eye peaks {:?} skin p99 {p99} -> min(eye)-p99 = {}",
            peaks,
            i32::from(*peaks.iter().min().unwrap()) - i32::from(p99)
        );
        println!(
            "frame {i}: score {:.2} box {:.0}x{:.0} eye_d {eye_d:.0} | face_resp {fr:.1} bg_resp {bg:.1} | R-eye {} | L-eye {}",
            face.score, face.width, face.height, glints[0], glints[1]
        );
    }
    let f = &frames[frames.len() / 2];
    let mut pgm = format!("P5 {} {} 255\n", f.width, f.height).into_bytes();
    pgm.extend_from_slice(&f.data);
    std::fs::write(out.join("mid.pgm"), pgm).unwrap();
}
