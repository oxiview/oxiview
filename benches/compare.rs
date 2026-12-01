//! Pixel comparison microbenchmarks; image preparation is outside measurement.

use oxiview_testing::{CompareOptions, RgbaImage, compare};

fn main() {
    divan::main();
}

#[divan::bench(args = [256, 1024], sample_count = 100, sample_size = 10)]
#[expect(
    clippy::expect_used,
    reason = "invalid pixels or comparison options must fail the benchmark"
)]
fn image_compare(bencher: divan::Bencher, size: u32) {
    let pixels = (0..size * size)
        .flat_map(|i| [(i % 256) as u8, 128, 64, 255])
        .collect();
    let image = RgbaImage::new(size, size, pixels).expect("valid image");
    let expected = image.clone();
    let options = CompareOptions::default();
    bencher.bench_local(|| {
        compare(
            divan::black_box(&image),
            divan::black_box(&expected),
            &options,
        )
        .expect("valid configuration")
    });
}
