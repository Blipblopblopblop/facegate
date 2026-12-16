//! Benchmark the pipeline on a raw gray frame: `bench <model_dir> <file.raw> <w> <h>`.
//! Compares single-pass 640 detection with the two-stage 320 pipeline.
use std::path::Path;
use std::time::Instant;

use facegate_core::frame::GrayFrame;
use facegate_vision::{DETECTOR_FILE, EMBEDDER_FILE, Pipeline, align, detect::YuNet, embed::SFace};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = Path::new(&a[1]);
    let frame =
        GrayFrame::new(a[3].parse().unwrap(), a[4].parse().unwrap(), std::fs::read(&a[2]).unwrap()).unwrap();

    let sface = SFace::load(&dir.join(EMBEDDER_FILE)).unwrap();
    let big = YuNet::load_with_size(&dir.join(DETECTOR_FILE), 640).unwrap();
    let f = big.detect(&frame).unwrap()[0];
    let t = Instant::now();
    big.detect(&frame).unwrap();
    let reference = sface.embed(&align::align(&frame, &f.landmarks)).unwrap().unwrap();
    println!("640 single pass: {:?}", t.elapsed());

    let p = Pipeline::load(dir).unwrap();
    p.process(&frame).unwrap();
    let t = Instant::now();
    let s = p.process(&frame).unwrap().unwrap();
    println!(
        "320 two-stage:   {:?}, sim vs 640 = {:.3}",
        t.elapsed(),
        s.embedding.similarity(&reference).unwrap()
    );
    let t = Instant::now();
    let face = p.locate(&frame, Some(&s.detection)).unwrap().unwrap();
    let s2 = p.embed(&frame, face).unwrap().unwrap();
    println!(
        "tracked frame:   {:?}, sim vs 640 = {:.3}",
        t.elapsed(),
        s2.embedding.similarity(&reference).unwrap()
    );
}
