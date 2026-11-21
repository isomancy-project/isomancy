//! `const fn` building blocks on raw `f32` arrays.
//!
//! The public types delegate their heavy lifting here so that it can also run
//! at compile time, e.g. to derive a [`Space`](super::Space)'s Gram matrix
//! and inverse basis. Matrices are column-major `[[f32; M]; N]` (`M` rows,
//! `N` columns): `m[c][r]` is the entry in row `r` of column `c`.

/// The transpose of an `M × N` matrix.
#[must_use]
pub const fn transpose<const M: usize, const N: usize>(m: &[[f32; M]; N]) -> [[f32; N]; M] {
    let mut output = [[0.0; N]; M];

    let mut j = 0;
    while j < M {
        let mut i = 0;
        while i < N {
            output[j][i] = m[i][j];
            i += 1;
        }
        j += 1;
    }
    output
}

/// The Gram matrix `mᵀ·m` of an `M × N` matrix: an `N × N` matrix of column
/// dot products.
#[must_use]
pub const fn gram<const M: usize, const N: usize>(m: &[[f32; M]; N]) -> [[f32; N]; N] {
    let mut g = [[0.0; N]; N];
    let mut j = 0;
    while j < N {
        let mut i = 0;
        while i < N {
            let mut k = 0;
            let mut s = 0.0;
            while k < M {
                s += m[j][k] * m[i][k];
                k += 1;
            }
            g[j][i] = s;
            i += 1;
        }
        j += 1;
    }
    g
}

/// One entry of a matrix product: row `j` of `lhs` times column `i` of
/// `rhs` (multiply-accumulate).
const fn dot_mac<const L: usize, const M: usize, const N: usize>(
    lhs: &[[f32; M]; L],
    rhs: &[[f32; L]; N],
    i: usize,
    j: usize,
) -> f32 {
    let mut s = 0.0;
    let mut k = 0;
    while k < L {
        s += lhs[k][j] * rhs[i][k];
        k += 1;
    }
    s
}

/// The matrix product `a · b` of an `M × L` and an `L × N` matrix: an
/// `M × N` matrix.
#[must_use]
pub const fn dot<const L: usize, const M: usize, const N: usize>(
    a: &[[f32; M]; L],
    b: &[[f32; L]; N],
) -> [[f32; M]; N] {
    let mut res = [[0.0; M]; N];
    let mut j = 0;
    while j < M {
        let mut i = 0;
        while i < N {
            res[i][j] = dot_mac(a, b, i, j);
            i += 1;
        }
        j += 1;
    }
    res
}

/// The largest magnitude `max |aᵢⱼ|` of any entry; `0.0` for an empty or
/// zero matrix.
#[must_use]
pub const fn const_abs_max<const M: usize, const N: usize>(a: &[[f32; M]; N]) -> f32 {
    let mut max = 0.0;
    let mut j = 0;
    while j < M {
        let mut i = 0;
        while i < N {
            if max < a[i][j].abs() {
                max = a[i][j].abs();
            }
            i += 1;
        }
        j += 1;
    }
    max
}

/// Whether `a` and `b` are equal up to `f32` rounding: every entry differs by
/// less than a few machine epsilons, relative to the largest entry of `a`.
///
/// A `const` stand-in for comparing computed matrices, where exact `==` would
/// trip over the last bit (e.g. `BᵀB` of a rotated orthonormal basis is
/// `0.99999994` on the diagonal).
#[must_use]
pub const fn const_matrix_eq<const M: usize, const N: usize>(
    a: &[[f32; M]; N],
    b: &[[f32; M]; N],
) -> bool {
    let mut res = true;
    let mut j = 0;
    let scale = f32::EPSILON * const_abs_max(a);
    let tol = 4.0 * scale;
    while j < M {
        let mut i = 0;
        while i < N {
            res = res && ((a[i][j] - b[i][j]).abs() <= tol);
            i += 1;
        }
        j += 1;
    }
    res
}

/// Square root usable in `const` contexts, by Newton–Raphson: `f32::sqrt` is
/// not a `const fn`. At runtime, prefer `f32::sqrt`.
///
/// # Panics
///
/// Panics if `x` is negative; in a `const` context that is a compile error.
/// A Gram matrix has a positive determinant, so this never trips for the root
/// of a real metric.
#[must_use]
pub const fn const_sqrt(x: f32) -> f32 {
    assert!(x >= 0.0, "const_sqrt of a negative value");
    if x == 0.0 {
        return 0.0;
    }
    // Quadratic convergence reaches full f32 precision in a handful of steps;
    // the iteration cap only guards against a last-ULP two-cycle.
    let mut guess = x;
    let mut i = 0;
    while i < 64 {
        let next = 0.5 * (guess + x / guess);
        if next == guess {
            break;
        }
        guess = next;
        i += 1;
    }
    guess
}

/// An `M × N` matrix with `1.0` on the main diagonal and `0.0` elsewhere.
#[must_use]
pub const fn identity<const M: usize, const N: usize>() -> [[f32; M]; N] {
    let depth = if M < N { M } else { N };
    let mut m = [[0.0; M]; N];
    let mut i = 0;
    while i < depth {
        m[i][i] = 1.0;
        i += 1;
    }
    m
}

/// The row at or below `c` with the largest magnitude in column `c` (partial
/// pivoting keeps the elimination numerically stable).
const fn find_pivot_row<const M: usize>(m: &[[f32; M]; M], c: usize) -> usize {
    let mut pivot_row = c;
    let mut j = c + 1;
    while j < M {
        if m[c][j].abs() > m[c][pivot_row].abs() {
            pivot_row = j;
        }
        j += 1;
    }
    pivot_row
}

/// Swap rows `a` and `b` of a column-major matrix (entry `a` and `b` of
/// every column).
const fn swap_rows<const M: usize, const N: usize>(m: &mut [[f32; M]; N], a: usize, b: usize) {
    let mut i = 0;
    while i < N {
        m[i].swap(a, b);
        i += 1;
    }
}

/// Divide the pivot row of `lhs` (and the same row of `rhs`) by the pivot, so
/// the pivot becomes `1.0`.
const fn scale_pivot_row<const M: usize, const N: usize>(
    lhs: &mut [[f32; M]; M],
    rhs: &mut [[f32; M]; N],
    pivot: usize,
) {
    let factor = 1.0 / lhs[pivot][pivot];
    lhs[pivot][pivot] = 1.0;

    let mut i = pivot + 1;
    while i < M {
        lhs[i][pivot] *= factor;
        i += 1;
    }

    i = 0;
    while i < N {
        rhs[i][pivot] *= factor;
        i += 1;
    }
}

/// Eliminate column `pivot` from the other rows by subtracting multiples of
/// the pivot row, in `lhs` and `rhs` alike. Only rows below the pivot unless
/// `FULL_REDUCTION` (Gauss–Jordan), which clears the rows above too.
const fn subtract_pivot_row<const M: usize, const N: usize, const FULL_REDUCTION: bool>(
    lhs: &mut [[f32; M]; M],
    rhs: &mut [[f32; M]; N],
    pivot: usize,
) {
    let mut j = if FULL_REDUCTION { 0 } else { pivot + 1 };
    while j < M {
        if FULL_REDUCTION && j == pivot {
            j += 1;
            continue;
        }

        let factor = lhs[pivot][j];
        lhs[pivot][j] = 0.0;

        let mut i = pivot + 1;
        while i < M {
            lhs[i][j] -= lhs[i][pivot] * factor;
            i += 1;
        }

        i = 0;
        while i < N {
            rhs[i][j] -= rhs[i][pivot] * factor;
            i += 1;
        }
        j += 1;
    }
}

/// Gaussian elimination with partial pivoting of the square matrix `lhs`,
/// applying the same row operations to `rhs`; returns the determinant.
///
/// With `FULL_REDUCTION` (Gauss–Jordan), `lhs` ends as the identity and `rhs`
/// as `lhs⁻¹ · rhs`, so an identity `rhs` becomes the inverse.
///
/// `tol` is the singularity cutoff: as soon as the best available pivot has
/// `|pivot| <= tol`, elimination stops and returns `0.0`, leaving `lhs` and
/// `rhs` partially reduced. Pass `0.0` to stop only on an exact zero pivot
/// (as [`det`](super::Matrix::det) does, so a tiny determinant is returned
/// as is), or a cutoff scaled to the matrix's largest entry to also treat
/// near-singular matrices as singular.
#[must_use]
pub const fn gauss<const M: usize, const N: usize, const FULL_REDUCTION: bool>(
    lhs: &mut [[f32; M]; M],
    rhs: &mut [[f32; M]; N],
    tol: f32,
) -> f32 {
    let mut det = 1.0;
    let mut i = 0;
    while i < M {
        let pivot_row = find_pivot_row(lhs, i);
        let pivot_val = lhs[i][pivot_row];

        if pivot_val.abs() <= tol {
            return 0.0;
        }

        if i != pivot_row {
            swap_rows(lhs, i, pivot_row);
            swap_rows(rhs, i, pivot_row);
            det = -det;
        }

        det *= pivot_val;
        scale_pivot_row(lhs, rhs, i);
        subtract_pivot_row::<M, N, FULL_REDUCTION>(lhs, rhs, i);

        i += 1;
    }
    det
}

/// The bits of `val` with every zero mapped to `+0.0` and every `NaN` to one
/// canonical `NaN`, so that equal-for-our-purposes floats compare and hash
/// equally. Backs the [`Eq`] and [`Hash`] impls of the math types.
#[must_use]
pub fn normalize_f32(val: f32) -> u32 {
    if val == 0.0 {
        0.0_f32.to_bits()
    } else if val.is_nan() {
        f32::NAN.to_bits()
    } else {
        val.to_bits()
    }
}
