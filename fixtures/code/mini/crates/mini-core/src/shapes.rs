use crate::util::{self, round};
use std::fmt;

pub trait Area {
    fn area(&self) -> f64;
}

#[derive(Debug)]
pub struct Shape {
    pub sides: u32,
    pub size: f64,
}

impl Shape {
    pub fn new(sides: u32, size: f64) -> Self {
        Self::checked(Shape { sides, size })
    }
    fn checked(s: Shape) -> Self {
        let _ = util::label();
        s
    }
}

impl Area for Shape {
    fn area(&self) -> f64 {
        round(self.size * self.size)
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-gon", self.sides)
    }
}

pub fn area_of(s: &Shape) -> f64 {
    s.area()
}
