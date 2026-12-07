use mini_core::shapes::*;
use mini_core::util::inner;
use mini_core::{describe, total_area};

fn main() {
    let shapes = vec![Shape::new(3, 2.0)];
    println!("{} {}", total_area(&shapes), describe());
    println!("{}", area_of(&shapes[0]));
    println!("{}", inner::round(1.5));
    let mut v = Vec::new();
    v.push(1);
}
