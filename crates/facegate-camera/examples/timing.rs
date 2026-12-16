//! Measure camera start-up: `timing [/dev/videoN]` (default: first IR camera).
use std::time::Instant;

fn main() {
    let t0 = Instant::now();
    let dev = match std::env::args().nth(1) {
        Some(d) => d.into(),
        None => facegate_camera::find_ir().unwrap().expect("no IR camera").device,
    };
    println!("{:>7.1?} device chosen: {}", t0.elapsed(), dev.display());
    let mut cam = facegate_camera::capture::Camera::open(&dev).unwrap();
    println!("{:>7.1?} stream on", t0.elapsed());
    for i in 0..20 {
        let f = cam.frame().unwrap();
        println!("{:>7.1?} frame {i:>2} mean {:>5.1}", t0.elapsed(), f.mean());
    }
}
