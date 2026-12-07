pub fn round(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

pub fn label() -> String {
    "label".into()
}

pub mod inner {
    /// Same name as the outer `round`, on purpose: ambiguous when called bare from elsewhere.
    pub fn round(x: f64) -> f64 {
        x.floor()
    }
}
