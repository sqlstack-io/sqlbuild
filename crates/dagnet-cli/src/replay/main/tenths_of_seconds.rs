/// Python's `f"{milliseconds / 1000:.1f}"`; both round the binary value half to even.
pub fn tenths_of_seconds(milliseconds: i64) -> String {
    let seconds = milliseconds as f64 / 1000.0;
    format!("{seconds:.1}")
}
