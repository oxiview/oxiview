//! Linear-time decimation retaining input order and finite samples.

use super::DataPoint;

/// Reduces a series to its largest-triangle representatives. Budgets below three
/// retain zero points, the first point, or both endpoints respectively.
pub fn decimate_lttb(points: &[DataPoint], threshold: usize) -> Vec<DataPoint> {
    if points.iter().all(|p| p.finite()) {
        return sample_finite(points, threshold);
    }
    sample_finite(&clean(points), threshold)
}

/// Emits the vertical extrema of each bucket in input order, retaining both endpoints.
/// An empty bucket budget yields an empty envelope.
pub fn decimate_min_max(points: &[DataPoint], buckets: usize) -> Vec<DataPoint> {
    if buckets == 0 {
        return Vec::new();
    }
    let points = clean(points);
    if points.len() <= buckets || points.len() < 3 {
        return points;
    }
    let mut out = vec![points[0]];
    let interior = &points[1..points.len() - 1];
    for chunk in interior.chunks(interior.len().div_ceil(buckets)) {
        let (mut lo, mut hi) = (0, 0);
        for (i, p) in chunk.iter().enumerate() {
            if p.y < chunk[lo].y {
                lo = i;
            }
            if p.y > chunk[hi].y {
                hi = i;
            }
        }
        out.push(chunk[lo.min(hi)]);
        if lo != hi {
            out.push(chunk[lo.max(hi)]);
        }
    }
    out.push(points[points.len() - 1]);
    out
}

fn clean(points: &[DataPoint]) -> Vec<DataPoint> {
    points.iter().copied().filter(|p| p.finite()).collect()
}

fn sample_finite(points: &[DataPoint], threshold: usize) -> Vec<DataPoint> {
    let n = points.len();
    if n <= threshold {
        return points.to_vec();
    }
    if threshold <= 1 {
        return points[..threshold].to_vec();
    }
    let mut out = Vec::with_capacity(threshold);
    out.push(points[0]);
    if threshold == 2 {
        out.push(points[n - 1]);
        return out;
    }
    // A common positive scale on each axis preserves triangle rankings while
    // keeping bucket sums and determinants finite across the full f64 domain.
    let (x_scale, y_scale) = points.iter().fold((0_f64, 0_f64), |(x, y), p| {
        (x.max(p.x.abs()), y.max(p.y.abs()))
    });
    let normalize = |p: DataPoint| {
        DataPoint::new(
            p.x / x_scale.max(f64::MIN_POSITIVE),
            p.y / y_scale.max(f64::MIN_POSITIVE),
        )
    };
    let mut anchor = normalize(points[0]);
    let buckets = threshold - 2;
    let edge = |i: usize| 1 + ((i as u128 * (n - 2) as u128) / buckets as u128) as usize;
    for i in 0..buckets {
        let next = edge(i + 1);
        let end = if i + 1 == buckets { n } else { edge(i + 2) };
        let future = &points[next..end];
        let weight = 1. / future.len() as f64;
        let mean = future.iter().fold(DataPoint::default(), |a, p| {
            let p = normalize(*p);
            DataPoint::new(a.x + p.x * weight, a.y + p.y * weight)
        });
        let area = |p: &DataPoint| {
            let p = normalize(*p);
            ((anchor.x - mean.x) * (p.y - anchor.y) - (anchor.x - p.x) * (mean.y - anchor.y)).abs()
        };
        if let Some(p) = points[edge(i)..next]
            .iter()
            .max_by(|a, b| area(a).total_cmp(&area(b)))
        {
            anchor = normalize(*p);
            out.push(*p);
        }
    }
    out.push(points[n - 1]);
    out
}
