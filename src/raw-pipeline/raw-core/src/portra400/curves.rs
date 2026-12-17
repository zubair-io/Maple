pub const CURVES: [[f64; 3]; 22] = [
    [0.23, 0.65, 0.87],
    [0.23, 0.66, 0.88],
    [0.24, 0.66, 0.91],
    [0.26, 0.70, 0.98],
    [0.33, 0.76, 1.08],
    [0.42, 0.86, 1.19],
    [0.50, 0.96, 1.30],
    [0.60, 1.06, 1.42],
    [0.69, 1.16, 1.53],
    [0.79, 1.26, 1.64],
    [0.88, 1.36, 1.75],
    [0.98, 1.46, 1.86],
    [1.08, 1.55, 1.98],
    [1.18, 1.65, 2.09],
    [1.28, 1.75, 2.20],
    [1.38, 1.85, 2.32],
    [1.48, 1.95, 2.43],
    [1.58, 2.05, 2.55],
    [1.68, 2.14, 2.67],
    [1.78, 2.23, 2.79],
    [1.88, 2.33, 2.90],
    [1.99, 2.43, 3.02],
];
pub const LAST: usize = CURVES.len() - 1;
pub const STEP: f64 = 10.0 / 56.0;
pub const START: f64 = 42.5 / 56.0 - 4.0;
// Approximate 0.82 red density at metered gray, E-4050 p.3.
pub const GRAY: f64 = -1.58;

pub fn density(log_h: f64, c: usize) -> f64 {
    let position = (log_h - START) / STEP;
    if position <= 0.0 {
        return CURVES[0][c];
    }
    if position >= LAST as f64 {
        return CURVES[LAST][c];
    }
    let i = position.floor() as usize;
    CURVES[i][c] + (position - i as f64) * (CURVES[i + 1][c] - CURVES[i][c])
}
