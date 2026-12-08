//! Run detection + embedding on raw 8-bit gray images and print pairwise similarity.
//! Usage: `faces <model_dir> <file.raw>:<width>:<height>...`
use std::path::Path;

use facegate_core::frame::GrayFrame;
use facegate_vision::Pipeline;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("model dir");
    let t = std::time::Instant::now();
    let p = Pipeline::load(Path::new(&dir)).expect("load");
    println!("models loaded in {:?}", t.elapsed());
    let mut embs = Vec::new();
    for a in args {
        let parts: Vec<&str> = a.split(':').collect();
        let (w, h): (usize, usize) = (parts[1].parse().unwrap(), parts[2].parse().unwrap());
        let frame = GrayFrame::new(w, h, std::fs::read(parts[0]).unwrap()).expect("size");
        let t = std::time::Instant::now();
        let faces = p.detector.detect(&frame).unwrap();
        let sample = p.process(&frame).unwrap();
        println!(
            "{}: {} face(s) {:?} in {:?}",
            parts[0],
            faces.len(),
            faces
                .iter()
                .map(|f| (f.x as i32, f.y as i32, f.width as i32, f.height as i32, (f.score * 100.0) as i32))
                .collect::<Vec<_>>(),
            t.elapsed()
        );
        embs.push((parts[0].rsplit('/').next().unwrap().to_owned(), sample.map(|s| s.embedding)));
    }
    for i in 0..embs.len() {
        for j in i + 1..embs.len() {
            if let (Some(a), Some(b)) = (&embs[i].1, &embs[j].1) {
                println!("sim {} vs {} = {:.3}", embs[i].0, embs[j].0, a.similarity(b).unwrap());
            }
        }
    }
}
