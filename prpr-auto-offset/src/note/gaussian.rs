use crate::Signal;

/// A diagnostic note signal constructed by placing a Gaussian kernel at each
/// note time.
///
/// Prefer [`WeightedGaussianNote`](crate::WeightedGaussianNote) for
/// offset suggestions because it uses note kinds and suppresses drag-run
/// artifacts.
pub struct GaussianNote {
    times: Vec<f64>,
    sigma: f64,
}

impl GaussianNote {
    pub fn new(mut times: Vec<f64>, sigma: f64) -> Self {
        debug_assert!(sigma.is_finite(), "sigma must be finite");
        debug_assert!(sigma > 0.0, "sigma must be positive");
        times.sort_by(|a, b| a.total_cmp(b));
        Self { times, sigma }
    }
}

impl Signal for GaussianNote {
    fn samples(&self, ts: &[f64]) -> Vec<f32> {
        if ts.is_empty() || self.times.is_empty() {
            return vec![0.0; ts.len()];
        }
        let inv_sigma = 1.0 / self.sigma;
        let cutoff = 8.0 * self.sigma;
        let ts_sorted = ts.windows(2).all(|w| w[0] <= w[1]);
        let mut out = Vec::with_capacity(ts.len());
        if ts_sorted {
            let mut lo = 0usize;
            let mut hi = 0usize;
            for &t in ts {
                let min_t = t - cutoff;
                let max_t = t + cutoff;
                while lo < self.times.len() && self.times[lo] < min_t {
                    lo += 1;
                }
                if hi < lo {
                    hi = lo;
                }
                while hi < self.times.len() && self.times[hi] <= max_t {
                    hi += 1;
                }
                let sum: f32 = self.times[lo..hi]
                    .iter()
                    .map(|&nt| {
                        let d = (t - nt) * inv_sigma;
                        ((-0.5 * d * d).exp()) as f32
                    })
                    .sum();
                out.push(sum);
            }
        } else {
            for &t in ts {
                let lo = self.times.partition_point(|&nt| nt < t - cutoff);
                let hi = self.times.partition_point(|&nt| nt <= t + cutoff);
                let sum: f32 = self.times[lo..hi]
                    .iter()
                    .map(|&nt| {
                        let d = (t - nt) * inv_sigma;
                        ((-0.5 * d * d).exp()) as f32
                    })
                    .sum();
                out.push(sum);
            }
        }
        out
    }
}
