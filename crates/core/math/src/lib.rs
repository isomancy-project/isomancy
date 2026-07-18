use std::ops::{Add, Sub, Mul};

#[derive(Debug, Copy, Clone, PartialEq)]
pub struct VectorHex<T> {
    pub q: T,
    pub r: T,
    pub s: T,
}

impl<T> VectorHex<T> {
    pub fn new(q: T, r: T, s: T) -> Self {
        VectorHex {q, r, s}
    }
}

impl<T> VectorHex<T>
where
    T: Add<Output = T> + Sub<Output = T> + Copy,
{
    pub fn add(&self, other: &self) -> Self {
        VectorHex {
            self.q + other.q,
            self.r + other.r,
            self.s + other.s
        }
    }

    pub fn sub(&self, other: &self) -> Self {
        VectorHex {
            self.q - other.q,
            self.r - other.r,
            self.s - other.s
        }
    }
}

impl<T> VectorHex<T>
where
    T: Mul<Output = T> + Copy,
{
    pub fn scale(&self, scalar: T) -> Self {
        VectorHex {
            self.q * scalar,
            self.r * scalar,
            self.s * scalar,
        }
    }
}

pub fn hex_to_screen(hex: VectorHex<T>) -> Vec<T> {
    vec![
        sqrt(3) * hex.q + sqrt(3) / 2 * hex.r,
        3 / 2 * r
    ]
}
