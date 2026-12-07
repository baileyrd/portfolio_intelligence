//! Fixture crate for the code graph scanner. Text such as fn ghost() in comments is not code.
pub mod shapes;
pub mod util;

pub use shapes::Shape;

/// Total area of all shapes.
pub fn total_area(shapes: &[Shape]) -> f64 {
    shapes.iter().map(|s| s.area()).sum::<f64>() + util::round(0.0)
}

pub fn describe() -> String {
    let note = "Shape::new(1.0) inside a string is not a call";
    format!("{note} {}", util::label())
}
