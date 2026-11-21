//! `Matrix`: construction, determinant, inverse, transpose, Gram matrix,
//! conversions.

use isomancy_core::math::{consts, ConstOne, ConstZero, Dot, Matrix, OrthSpace, Zero};

use crate::common::{approx, assert_close, hash_of, rows, O2, O3};

#[test]
fn determinant() {
    let mat = Matrix::new([
        [1.1, 2.3, 4.5, 9.0],
        [5.0, 0.0, 7.6, 1.0],
        [5.0, 2.9, 6.8, 6.9],
        [5.0, 3.0, 0.1, 4.2],
    ]);

    assert!((250.9712 - mat.det()).abs() < 1e-3);
}

#[test]
fn determinant_edge_cases() {
    assert_eq!(1.0, Matrix::<4, 4>::IDENTITY.det());
    assert_eq!(
        -1.0,
        Matrix::new([[0.0, 1.0], [1.0, 0.0]]).det(),
        "row swap flips the sign"
    );
    assert_eq!(
        6.0,
        Matrix::new([[2.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 1.0]]).det()
    );
    assert_eq!(0.0, Matrix::new([[1.0, 2.0], [2.0, 4.0]]).det());
    assert_eq!(0.0, Matrix::<3, 3>::ZERO.det());
    assert_eq!(7.0, Matrix::new([[7.0]]).det());
}

#[test]
fn inverse() {
    let m = Matrix::new([
        [1.0, 2.0, 3.0, 4.0],
        [3.0, 1.0, -1.0, -3.0],
        [5.0, 3.0, 3.0, 5.0],
        [-7.0, 2.0, 0.0, -5.0],
    ]);
    let Some(inv) = m.inverse() else {
        panic!("{m:?} is invertible (det = -80)");
    };

    assert_close(
        inv,
        Matrix::new([
            [11.0 / 40.0, 21.0 / 80.0, -3.0 / 16.0, -1.0 / 8.0],
            [-49.0 / 40.0, -39.0 / 80.0, 17.0 / 16.0, 3.0 / 8.0],
            [89.0 / 40.0, 79.0 / 80.0, -25.0 / 16.0, -3.0 / 8.0],
            [-7.0 / 8.0, -9.0 / 16.0, 11.0 / 16.0, 1.0 / 8.0],
        ]),
    );
}

#[test]
fn inverse_needs_pivoting() {
    // A zero on the diagonal: only works with row swaps.
    let swap = Matrix::new([[0.0, 1.0], [1.0, 0.0]]);
    assert_eq!(Some(swap), swap.inverse());
}

#[test]
fn singular_matrix_has_no_inverse() {
    let m = Matrix::new([[1.0, 1.5, 3.0], [5.0, 1.0, 2.0], [10.0, 2.0, 4.0]]);
    assert_eq!(None, m.inverse());
    assert_eq!(None, Matrix::<2, 2>::ZERO.inverse());
}

#[test]
fn singularity_cutoff_scales_with_the_matrix() {
    // k·I is perfectly conditioned at any scale: the cutoff must follow k,
    // neither rejecting tiny matrices nor huge ones.
    for k in [1e-9, 1e-7, 1e-3, 1.0, 1e3, 1e7, 1e12] {
        let m = Matrix::<4, 4>::IDENTITY * k;
        let Some(inv) = m.inverse() else {
            panic!("{k:e} · I is invertible");
        };
        assert_close(inv.dot(&m), Matrix::<4, 4>::IDENTITY);
    }
}

#[test]
fn singular_up_to_rounding_has_no_inverse() {
    // Columns (0.1, 0.2) and (0.3, 0.6) are dependent, but neither 0.1 nor 0.3
    // is exact in f32, so the last pivot is rounding noise, not zero.
    assert_eq!(None, Matrix::new([[0.1, 0.2], [0.3, 0.6]]).inverse());
}

#[test]
fn singularity_cutoff_uses_the_largest_magnitude() {
    // The largest entry is -5: the cutoff must scale with |-5|, which puts a
    // last pivot of 1e-6 (≈ 2 ulp of 5) below it. Scaling by the largest
    // *signed* entry (1) would wrongly accept it.
    assert_eq!(None, Matrix::new([[-5.0, 1.0], [0.0, 1e-6]]).inverse());
    assert!(Matrix::new([[-5.0, 1.0], [0.0, 1e-3]]).inverse().is_some());
    assert!(Matrix::new([[-2.0, -1.0], [-1.0, -3.0]])
        .inverse()
        .is_some());
}

#[test]
fn zero_matrix_has_zero_determinant_and_no_inverse() {
    let zero = Matrix::<3, 3>::ZERO;
    assert_eq!(0.0, zero.det());
    assert_eq!(None, zero.inverse());
}

#[test]
fn determinant_keeps_tiny_values() {
    // `det` has no cutoff: a tiny but non-zero determinant is returned as is.
    let det = (Matrix::<4, 4>::IDENTITY * 1e-3).det();
    assert!((det - 1e-12).abs() < 1e-15, "{det:e}");
}

#[test]
fn inverse_in_const_context() {
    const INV: Option<Matrix<2, 2>> = Matrix::new([[2.0, 0.0], [0.0, 4.0]]).inverse();
    assert_eq!(Some(Matrix::new([[0.5, 0.0], [0.0, 0.25]])), INV);
}

#[test]
fn transpose() {
    let m = Matrix::new([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);

    assert_eq!(
        Matrix::new([[1.0, 4.0], [2.0, 5.0], [3.0, 6.0]]),
        m.transpose()
    );
    assert_eq!(m, m.transpose().transpose());
}

#[test]
fn gram() {
    // Columns: the hex axes q, r and the height h.
    let m = Matrix::new([
        [1.0, 0.0, 0.0],
        [-0.5, consts::SQRT_3 / 2.0, 0.0],
        [0.0, 0.0, 1.0],
    ]);

    assert_close(
        m.gram(),
        Matrix::new([[1.0, -0.5, 0.0], [-0.5, 1.0, 0.0], [0.0, 0.0, 1.0]]),
    );
}

#[test]
fn gram_of_non_square_matrix() {
    // Columns (1, 0, 1) and (2, 1, 0): |a|² = 2, a·b = 2, |b|² = 5.
    let m: Matrix<3, 2> = Matrix::new([[1.0, 0.0, 1.0], [2.0, 1.0, 0.0]]);
    assert_eq!(Matrix::new([[2.0, 2.0], [2.0, 5.0]]), m.gram());
}

#[test]
fn identity() {
    assert_eq!(
        Matrix::new([
            [1.0, 0.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 0.0, 1.0],
        ]),
        Matrix::<5, 5>::IDENTITY
    );

    assert_eq!(
        rows([
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, 0.0],
        ]),
        Matrix::<5, 4>::IDENTITY
    );

    assert_eq!(
        rows([
            [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        ]),
        Matrix::<3, 6>::IDENTITY
    );
}

#[test]
fn zero_ones_and_default() {
    assert_eq!(Matrix::new([[0.0; 2]; 3]), Matrix::<2, 3>::ZERO);
    assert_eq!(Matrix::new([[1.0; 2]; 3]), Matrix::<2, 3>::ONE);
    assert_eq!(Matrix::<2, 3>::ZERO, Matrix::default());
    assert!(Matrix::<2, 2>::ZERO.is_zero());
}

#[test]
fn literals_and_indexing_are_column_major() {
    let mut m = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);

    assert_eq!(
        rows([[1.0, 3.0], [2.0, 4.0]]),
        m,
        "each inner array is a column"
    );
    assert_eq!([3.0, 4.0], m[1], "indexing yields a column");
    m[1][0] = 5.0;
    assert_eq!(
        Matrix::new([[1.0, 2.0], [5.0, 4.0]]),
        m,
        "row 0 of column 1"
    );
}

#[test]
fn rows_helper_matches_textbook_layout() {
    // A 2 × 3 matrix: two rows, three columns.
    let m: Matrix<2, 3> = rows([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
    assert_eq!(Matrix::new([[1.0, 4.0], [2.0, 5.0], [3.0, 6.0]]), m);
}

#[test]
fn columns_round_trip_through_vectors() {
    let m = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);
    let [c0, c1] = m.to_vectors::<OrthSpace<2>>();

    assert_eq!(O2::new(1.0, 2.0), c0);
    assert_eq!(O2::new(3.0, 4.0), c1);
    assert_eq!(m, Matrix::from_vectors([c0, c1]));
}

#[test]
fn non_square_columns_round_trip_through_vectors() {
    // More rows than columns: two 3D column vectors.
    let m: Matrix<3, 2> = rows([[1.0, 4.0], [2.0, 5.0], [3.0, 6.0]]);
    let [c0, c1] = m.to_vectors::<OrthSpace<3>>();

    assert_eq!(O3::new(1.0, 2.0, 3.0), c0);
    assert_eq!(O3::new(4.0, 5.0, 6.0), c1);
    assert_eq!(m, Matrix::from_vectors([c0, c1]));
}

#[test]
fn from_iter_fills_column_major() {
    let m: Matrix<2, 2> = [1.0, 2.0, 3.0].into_iter().collect();
    assert_eq!(Matrix::new([[1.0, 2.0], [3.0, 0.0]]), m);

    let m: Matrix<2, 2> = [[1.0, 2.0], [3.0, 4.0], [5.0, 6.0]].into_iter().collect();
    assert_eq!(Matrix::new([[1.0, 2.0], [3.0, 4.0]]), m);
}

#[test]
fn iterates_column_major() {
    let m = Matrix::new([[1.0, 2.0], [3.0, 4.0]]);
    assert_eq!(
        vec![1.0, 2.0, 3.0, 4.0],
        m.iter().copied().collect::<Vec<_>>()
    );
    assert_eq!(
        vec![1.0, 2.0, 3.0, 4.0],
        (&m).into_iter().collect::<Vec<_>>()
    );
    assert_eq!(vec![1.0, 2.0, 3.0, 4.0], m.into_iter().collect::<Vec<_>>());
}

#[test]
fn iter_mut_writes_through_column_major() {
    let mut m = Matrix::<2, 2>::ZERO;
    for (entry, value) in m.iter_mut().zip([1.0, 2.0, 3.0, 4.0]) {
        *entry = value;
    }
    assert_eq!(Matrix::new([[1.0, 2.0], [3.0, 4.0]]), m);
}

#[test]
#[should_panic]
fn indexing_a_column_out_of_bounds_panics() {
    let _ = Matrix::<2, 3>::ZERO[3];
}

#[test]
fn equality_identifies_signed_zeros_and_nans() {
    let m = Matrix::new([[0.0, f32::NAN], [1.0, 2.0]]);
    let same = Matrix::new([[-0.0, -f32::NAN], [1.0, 2.0]]);

    assert_eq!(m, same);
    assert_eq!(hash_of(&m), hash_of(&same));
    assert_ne!(m, Matrix::new([[0.0, f32::NAN], [1.0, 2.000_001]]));
}

#[test]
fn array_conversions() {
    let columns = [[1.0, 2.0], [3.0, 4.0]];
    let m = Matrix::from(columns);

    assert_eq!(Matrix::new(columns), m);
    assert_eq!(m, Matrix::from(&columns));
    assert_eq!(columns, <[[f32; 2]; 2]>::from(m));
    assert_eq!(columns, <[[f32; 2]; 2]>::from(&m));
    assert_eq!(&columns, m.as_ref());
    assert!(approx(4.0, m.const_ref()[1][1]));
}

#[test]
fn homogeneous_places_the_map_translation_and_bottom_row() {
    let a = rows([[1.0, 2.0], [3.0, 4.0]]);
    let m: Matrix<3, 3> = Matrix::homogeneous(&a, &O2::new(5.0, 6.0));

    assert_eq!(rows([[1.0, 2.0, 5.0], [3.0, 4.0, 6.0], [0.0, 0.0, 1.0]]), m);
}

#[test]
fn homogeneous_of_a_non_square_map() {
    // Drop z from a 3D point and shift the result: a 3 × 4 homogeneous map.
    let drop_z = rows([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]);
    let m: Matrix<3, 4> = Matrix::homogeneous(&drop_z, &O2::new(5.0, 6.0));

    assert_eq!(
        rows([
            [1.0, 0.0, 0.0, 5.0],
            [0.0, 1.0, 0.0, 6.0],
            [0.0, 0.0, 0.0, 1.0],
        ]),
        m
    );
}

#[test]
fn homogeneous_of_identity_and_zero_is_identity() {
    let m: Matrix<4, 4> = Matrix::homogeneous(&Matrix::<3, 3>::IDENTITY, &O3::ZERO);
    assert_eq!(Matrix::IDENTITY, m);
}

#[test]
fn homogeneous_in_const_context() {
    const M: Matrix<3, 3> = Matrix::homogeneous(&Matrix::<2, 2>::IDENTITY, &O2::new(5.0, 6.0));
    assert_eq!([5.0, 6.0, 1.0], M[2]);
}
