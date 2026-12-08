//! Compare detector input sizes on a raw gray frame: `bench <model_dir> <file.raw> <w> <h>`.
use std::path::Path;
use std::time::Instant;

use facegate_core::frame::GrayFrame;
use facegate_vision::{DETECTOR_FILE, EMBEDDER_FILE, align, detect::YuNet, embed::SFace};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = Path::new(&a[1]);
    let frame =
        GrayFrame::new(a[3].parse().unwrap(), a[4].parse().unwrap(), std::fs::read(&a[2]).unwrap()).unwrap();
    let sface = SFace::load(&dir.join(EMBEDDER_FILE)).unwrap();
    let mut reference = None;
    for size in [640] {
        let det = YuNet::load_with_size(&dir.join(DETECTOR_FILE), size).unwrap();
        det.detect(&frame).unwrap();
        let t = Instant::now();
        let faces = det.detect(&frame).unwrap();
        let dt = t.elapsed();
        let Some(f) = faces.first() else {
            println!("{size}: no face in {dt:?}");
            continue;
        };
        let t = Instant::now();
        let e = sface.embed(&align::align(&frame, &f.landmarks)).unwrap().unwrap();
        let et = t.elapsed();
        let sim = reference.get_or_insert_with(|| e.clone()).similarity(&e).unwrap();
        println!(
            "{size}: detect {dt:?}, embed {et:?}, box ({:.0},{:.0},{:.0}x{:.0}) score {:.2}, sim vs 640 {sim:.3}",
            f.x, f.y, f.width, f.height, f.score
        );
    }
}
