//! D-STAR（AMBE 3600x2400）のパラメータの量子化。MBE パラメータ → 欄 b0..b8（[`Fields`]）。
//!
//! 復号（[`super::params`]）の逆。手順は半速度の量子化（`halfrate::quantize`、TIA-102.BABA-1 §4.1〜4.3）と同じ形で、
//! 表と定数を D-STAR の復号器が使う値に替える（どれも `params` の doc にある出自のまま。新しい外部の情報源は使っていない）:
//! - b0 = 0..=123 のうち、実チップのピッチの則 [`super::params::f0_of`] の f0 が分析の f̂0 に**対数で**最も近い番号。
//!   L̃ は実チップの則 [`super::params::chip_l`]。（本実装の選択: 則が指数なので対数の距離にした。半速度は付属書 A の線形の距離。）
//!   124（背景雑音）・125..127 は出さない。
//! - b1 = `tables::dstar::VUV` の 16 通りすべてから、BABA-1 式 4〜6 の En = Σl |M̂l|² [v̂l ≠ νjl] が最小の番号
//!   （jl = ⌊16 l f0⌋、復号の `params::voicing` と同じ帯の割り当て）。
//! - Λ̂l は BABA-1 式 8（復号の式 46 の逆。D-STAR の復号器も同じ `linear_amplitudes_scaled` を使う。無声の倍率は
//!   [`super::params::UNVOICED_SCALE`] = 1 の前提）。
//! - 利得は**絶対値**（復号の既定 `GainMode::Absolute`）: γ̂ = (1/L̂) Σ Λ̂l（式 9）に最も近い `AP_GAIN64[b2]/2048` の番号。
//!   予測（式 10 の 0.5 γ̃(−1)）は無い。
//! - 予測残差 T̂l は式 11〜15 を予測係数 [`super::params::PREDICTION`] = 0.8（復号と同じ）で。
//! - DCT・PRBA（式 16〜25）は半速度と同じ。b3 = `PRBA24`（512 行）、b4 = `PRBA58`（128 行）。ブロック長は `LMPRBL`。
//! - b5..b7 = `HOC_B5..B7`（16 行）、b8 = `HOC_B8` の**偶数の行**だけから選び、番号 / 2（復号は `b8 << 1` の行を読む）。
//!   比べるのは最初の min(Ĵi − 2, 4) 要素、Ĵi ≤ 2 なら 0。
//! - 二乗誤差が同じ候補は小さい番号。log2 M̂l は 2^−3 で下を切る（`analysis::LOG2_FLOOR`）。
//! - 2000 bps（RATET 31）の量子化は持たない（2400 bps だけ）。

use super::frame::Fields;
use super::params::{PREDICTION, PitchLaw, chip_l, f0_of};
use crate::analysis::log2_floor;
use crate::halfrate::params::resample_previous;
use crate::tables::ambeplus::{AP_GAIN64, LMPRBL, PRBA24, PRBA58};
use crate::tables::dstar::{HOC_B5, HOC_B6, HOC_B7, HOC_B8, VUV};
use crate::types::{MAX_L, MbeParams};

use super::frame::Rate;

const PI: f32 = core::f32::consts::PI;
const TAU: f32 = 2.0 * PI;
/// 音声の b0 の上限（120..=123 もとても低いピッチの普通の音声）。
pub const MAX_VOICE_B0: u8 = 123;
/// Q11 の表（AP_GAIN64）→ log2。
const Q11: f32 = 1.0 / 2048.0;

/// b0 の f0 [周期/サンプル]（実チップの則、2400 bps）。
pub fn f0_of_b0(b0: u8) -> f32 {
    f0_of(b0.min(MAX_VOICE_B0), PitchLaw::Chip, Rate::R2400) as f32
}

/// b0 の ω0 [rad/サンプル]。
pub fn w0_of(b0: u8) -> f32 {
    TAU * f0_of_b0(b0)
}

/// b0 の L̃（実チップの則）。
pub fn l_of(b0: u8) -> usize {
    chip_l(f0_of(b0.min(MAX_VOICE_B0), PitchLaw::Chip, Rate::R2400))
}

/// ω̂0 [rad/サンプル] → 対数で最も近い b0（0..=123）。
pub fn b0_of(w0: f32) -> u8 {
    let target = (w0 as f64 / core::f64::consts::TAU).max(1e-9).log2();
    let mut best = (f64::INFINITY, 0u8);
    for b0 in 0..=MAX_VOICE_B0 {
        let d = (f0_of(b0, PitchLaw::Chip, Rate::R2400).log2() - target).abs();
        if d < best.0 {
            best = (d, b0);
        }
    }
    best.1
}

/// 予測の記憶（復号器が再構成した Λ̃l(−1)・L̃(−1)。初期値は復号器と同じ 1・15）。絶対値の利得なので γ̃(−1) は要らない。
#[derive(Clone, Copy, Debug)]
pub struct Memory {
    pub lambda: [f32; MAX_L + 1],
    pub l: usize,
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

impl Memory {
    pub fn new() -> Self {
        Self {
            lambda: [1.0; MAX_L + 1],
            l: 15,
        }
    }

    /// 復号器が返した音声フレームのパラメータ（`params::ParamDecoder::decode` の値）で記憶を更新する。
    pub fn update(&mut self, p: &MbeParams) {
        self.lambda = p.log2_m;
        self.l = p.l;
    }
}

/// 量子化の途中の値（解析・試験用）。
#[derive(Clone, Debug)]
pub struct Trace {
    /// Λ̂l（式 8、添字 1..=L）
    pub lambda: [f32; MAX_L + 1],
    /// γ̂（式 9）
    pub gamma: f32,
    /// 予測残差 T̂l（添字 1..=L）
    pub t: [f32; MAX_L + 1],
    /// PRBA の変換 Ĝ1..Ĝ8（添字 1..=8）
    pub g: [f32; 9],
    /// HOC ベクトル Ĥi,1..4（量子化の前）
    pub h: [[f32; 4]; 4],
}

/// 高調波 l の帯（復号の `params::voicing` と同じ）。
fn band(idx: usize, f0: f32) -> usize {
    ((idx as f32 * 16.0 * f0) as usize).min(7)
}

/// 式 4〜6: 高調波ごとの判定と振幅 → b1（16 通りすべてから）。
pub fn b1_of(b0: u8, p: &MbeParams) -> u8 {
    let l = l_of(b0);
    let f0 = f0_of_b0(b0);
    let mut best = (f64::INFINITY, 0usize);
    for (n, nu) in VUV.iter().enumerate() {
        let mut e = 0.0f64;
        for idx in 1..=l {
            if (nu[band(idx, f0)] == 1) != p.voiced[idx] {
                e += (p.m[idx] as f64).powi(2);
            }
        }
        if e < best.0 {
            best = (e, n);
        }
    }
    best.1 as u8
}

/// 二乗誤差が最小の行（比べるのは先頭 `n` 要素、`step` 行おき）。
fn nearest_row<const W: usize>(table: &[[f32; W]], x: &[f32], n: usize, step: usize) -> usize {
    let mut best = (f32::INFINITY, 0usize);
    for (i, row) in table.iter().enumerate().step_by(step) {
        let e: f32 = (0..n).map(|j| (x[j] - row[j]).powi(2)).sum();
        if e < best.0 {
            best = (e, i);
        }
    }
    best.1
}

/// γ̂ → 最も近い AP_GAIN64/2048 の番号。
pub fn b2_of(gamma: f32) -> u8 {
    let mut best = 0usize;
    for (i, &v) in AP_GAIN64.iter().enumerate() {
        if (v as f32 * Q11 - gamma).abs() < (AP_GAIN64[best] as f32 * Q11 - gamma).abs() {
            best = i;
        }
    }
    best as u8
}

/// `p`（本数 `p.l` = b0 の L̃、ω0 は b0 の値の格子）と記憶 → 欄 b0..b8。
#[allow(clippy::needless_range_loop)] // 式の添字 l のまま書く
pub fn quantize(b0: u8, p: &MbeParams, mem: &Memory) -> (Fields, Trace) {
    let b0 = b0.min(MAX_VOICE_B0);
    let l = l_of(b0);
    assert_eq!(
        p.l, l,
        "p の本数が b0 の L̃ と違う（analysis::resample で格子を写す）"
    );
    let f0 = f0_of_b0(b0);
    let w0 = TAU * f0;
    let b1 = b1_of(b0, p);

    // 式 7 で作り直した ṽl と式 8
    let nu = &VUV[b1 as usize];
    let lf = l as f32;
    let mut lambda = [0.0f32; MAX_L + 1];
    for idx in 1..=l {
        let lg = log2_floor(p.m[idx]);
        lambda[idx] = if nu[band(idx, f0)] == 1 {
            lg + 0.5 * lf.log2()
        } else {
            lg + 0.5 * (w0 * lf).log2() + 2.289
        };
    }
    // 式 9（絶対値の利得）
    let gamma = lambda[1..=l].iter().sum::<f32>() / lf;
    let b2 = b2_of(gamma);

    // 式 11〜15
    let pred = resample_previous(&mem.lambda, mem.l, l);
    let pred_mean = PREDICTION * pred[1..=l].iter().sum::<f32>() / lf;
    let mut t = [0.0f32; MAX_L + 1];
    for idx in 1..=l {
        t[idx] = lambda[idx] - PREDICTION * pred[idx] + pred_mean;
    }

    // 式 16: 4 ブロックの DCT
    let lens = &LMPRBL[l];
    let mut c = [[0.0f32; 18]; 4];
    let mut pos = 1;
    for (i, ci) in c.iter_mut().enumerate() {
        let ji = lens[i] as usize;
        for (k, ck) in ci.iter_mut().enumerate().take(ji + 1).skip(1) {
            let s: f32 = (1..=ji)
                .map(|j| {
                    t[pos + j - 1] * (PI * (k - 1) as f32 * (j as f32 - 0.5) / ji as f32).cos()
                })
                .sum();
            *ck = s / ji as f32;
        }
        pos += ji;
    }
    debug_assert_eq!(pos, l + 1, "LMPRBL のブロック長の合計が L でない");

    // 式 17〜24
    let s2 = core::f32::consts::SQRT_2;
    let mut r = [0.0f32; 9];
    for i in 0..4 {
        r[2 * i + 1] = c[i][1] + s2 * c[i][2];
        r[2 * i + 2] = c[i][1] - s2 * c[i][2];
    }
    // 式 25
    let mut g = [0.0f32; 9];
    for (m, gm) in g.iter_mut().enumerate().skip(1) {
        let s: f32 = (1..=8)
            .map(|i| r[i] * (PI * (m - 1) as f32 * (i as f32 - 0.5) / 8.0).cos())
            .sum();
        *gm = s / 8.0;
    }
    let b3 = nearest_row(&PRBA24, &g[2..5], 3, 1) as u16;
    let b4 = nearest_row(&PRBA58, &g[5..9], 4, 1) as u8;

    // 高次係数
    let mut h = [[0.0f32; 4]; 4];
    let mut hoc = [0u8; 4];
    for i in 0..4 {
        let ji = lens[i] as usize;
        if ji <= 2 {
            continue;
        }
        let n = (ji - 2).min(4);
        for j in 0..n {
            h[i][j] = c[i][j + 3];
        }
        hoc[i] = match i {
            0 => nearest_row(&HOC_B5, &h[0], n, 1),
            1 => nearest_row(&HOC_B6, &h[1], n, 1),
            2 => nearest_row(&HOC_B7, &h[2], n, 1),
            _ => nearest_row(&HOC_B8, &h[3], n, 2) / 2,
        } as u8;
    }

    (
        Fields {
            b0,
            b1,
            b2,
            b3,
            b4,
            b5: hoc[0],
            b6: hoc[1],
            b7: hoc[2],
            b8: hoc[3],
        },
        Trace {
            lambda,
            gamma,
            t,
            g,
            h,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b0_of_table_value_is_itself() {
        for b0 in 0..=MAX_VOICE_B0 {
            assert_eq!(b0_of(w0_of(b0)), b0);
        }
    }
}
