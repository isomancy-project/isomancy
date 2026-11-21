//! Tests for `isomancy_core::math`.
//!
//! One `*_utest` module per source module, testing its items in isolation,
//! plus `itest` for properties that only show when the pieces work together
//! (change of basis, metric invariance, composition).

mod common;

mod add_utest;
mod consts_utest;
mod cross_utest;
mod div_utest;
mod dot_utest;
mod inv_utest;
mod matrix_utest;
mod mul_utest;
mod neg_utest;
mod rotation_utest;
mod space_utest;
mod sub_utest;
mod transform_utest;
mod vector_utest;

mod itest;
