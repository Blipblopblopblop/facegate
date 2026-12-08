//! V4L2 frame capture (memory-mapped streaming).

use std::io;
use std::path::Path;

use facegate_core::frame::GrayFrame;
use v4l::buffer::Type;
use v4l::io::mmap::Stream;
use v4l::io::traits::CaptureStream;
use v4l::video::Capture as _;
use v4l::{Device, FourCC};

/// Pixel formats Facegate can turn into grayscale, in order of preference.
const PREFERRED: [&[u8; 4]; 2] = [b"GREY", b"YUYV"];

/// An open camera that is streaming.
pub struct Camera {
    stream: Stream<'static>,
    width: usize,
    height: usize,
    fourcc: FourCC,
    // Keep the device open for as long as the stream lives.
    _device: Device,
}

impl std::fmt::Debug for Camera {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Camera")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("fourcc", &self.fourcc.str().unwrap_or("?"))
            .finish()
    }
}

fn unsupported(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, msg)
}

impl Camera {
    /// Open `path`, pick a grayscale-capable format and start streaming.
    pub fn open(path: &Path) -> io::Result<Self> {
        let device = Device::with_path(path)?;
        let available: Vec<FourCC> = device.enum_formats()?.into_iter().map(|d| d.fourcc).collect();
        let fourcc = PREFERRED
            .iter()
            .map(|f| FourCC::new(f))
            .find(|f| available.contains(f))
            .ok_or_else(|| unsupported(format!("{}: no GREY or YUYV format", path.display())))?;

        let mut fmt = device.format()?;
        fmt.fourcc = fourcc;
        // Prefer a modest resolution: detection runs at 640 px wide anyway.
        if fourcc == FourCC::new(b"YUYV") {
            fmt.width = 640;
            fmt.height = 480;
        }
        let fmt = device.set_format(&fmt)?;
        if fmt.fourcc != fourcc {
            return Err(unsupported(format!("{}: driver refused {fourcc}", path.display())));
        }
        let stream = Stream::with_buffers(&device, Type::VideoCapture, 4)?;
        Ok(Self { stream, width: fmt.width as usize, height: fmt.height as usize, fourcc, _device: device })
    }

    /// Capture the next frame as grayscale.
    pub fn frame(&mut self) -> io::Result<GrayFrame> {
        let (buf, meta) = self.stream.next()?;
        let used = (meta.bytesused as usize).min(buf.len());
        let buf = &buf[..used];
        let pixels = self.width * self.height;
        let data = if self.fourcc == FourCC::new(b"GREY") {
            buf.get(..pixels).map(<[u8]>::to_vec)
        } else {
            // YUYV: luma is every other byte.
            (buf.len() >= pixels * 2).then(|| buf.iter().step_by(2).take(pixels).copied().collect())
        };
        data.and_then(|d| GrayFrame::new(self.width, self.height, d))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "short frame"))
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }
}
