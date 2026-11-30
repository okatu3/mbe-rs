//! D-STAR（AMBE 3600x2400）の符号器の往復。
//!
//! - 量子化は復号の逆: 乱数の欄 → 復号器のパラメータ → 同じ記憶で量子化し直すと、同じ欄（b1・b5..b8 は復号して同じになる値）に戻る。
//! - 符号化の経路: `Encoder::encode_params` の 9 バイトを誤り訂正で戻すと誤り 0 で同じ欄になり、通しの復号器（`Decoder`）が
//!   符号器の記録したパラメータを再構成する。あわせて量子化の誤差を測る。
use mbe::dstar;
use mbe::types::{MAX_L, MbeParams, ParamKind};

/// xorshift64*（試験の乱数）。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// 乱数の欄 → 復号 → 量子化し直すと同じ欄か、復号して同じパラメータになる欄。
#[test]
fn dstar_quantizer_inverts_the_decoder() {
    let mut rng = Rng(0xd57a_2400);
    let mut dec = dstar::params::ParamDecoder::default();
    let mut mem = dstar::quantize::Memory::new();
    let (mut checked, mut skipped, mut equivalent) = (0, 0, 0);
    for n in 0..4000 {
        let f = dstar::frame::Fields {
            b0: rng.below(124) as u8,
            b1: rng.below(16) as u8,
            // 利得は上の 3/4 から（下の方は log2 M̃l が下限を割るフレームが多い）
            b2: 16 + rng.below(48) as u8,
            b3: rng.below(512) as u16,
            b4: rng.below(128) as u8,
            b5: rng.below(16) as u8,
            b6: rng.below(16) as u8,
            b7: rng.below(16) as u8,
            b8: rng.below(8) as u8,
        };
        let before = dec.clone();
        let mem_before = mem;
        let p = dec.decode(&f, false);
        mem.update(&p);
        let l = p.l;
        if p.m[1..=l]
            .iter()
            .any(|&x| x.log2() < mbe::analysis::LOG2_FLOOR)
        {
            skipped += 1;
            continue;
        }
        let (q, _) = dstar::quantize::quantize(f.b0, &p, &mem_before);
        assert_eq!(q.b0, f.b0, "フレーム {n} の b0");
        // PRBA24・PRBA58 には同じ値の行がある（小さい番号を選ぶ）
        use mbe::tables::ambeplus::{PRBA24, PRBA58};
        assert_eq!(
            PRBA24[q.b3 as usize], PRBA24[f.b3 as usize],
            "フレーム {n} の b3"
        );
        assert_eq!(
            PRBA58[q.b4 as usize], PRBA58[f.b4 as usize],
            "フレーム {n} の b4"
        );
        // AP_GAIN64 の 62 と 63 は同じ値
        assert!(
            q.b2 == f.b2 || (f.b2 == 63 && q.b2 == 62),
            "フレーム {n} の b2"
        );
        if (q.b1, q.b2, q.b3, q.b4, q.b5, q.b6, q.b7, q.b8)
            != (f.b1, f.b2, f.b3, f.b4, f.b5, f.b6, f.b7, f.b8)
        {
            equivalent += 1;
        }
        let p2 = before.clone().decode(&q, false);
        assert_eq!(
            p2.voiced[1..=l],
            p.voiced[1..=l],
            "フレーム {n} の有声/無声"
        );
        for idx in 1..=l {
            let r = p2.m[idx] / p.m[idx];
            assert!((r - 1.0).abs() < 1e-3, "フレーム {n} の M{idx}: {r}");
        }
        checked += 1;
    }
    eprintln!("D-STAR: 一致 {checked}、下限で除外 {skipped}、同値の別の番号 {equivalent}");
    assert!(checked >= 3000, "除外が多すぎる: {skipped}");
}

/// 音声に似たパラメータの列: ピッチは 80〜250Hz を緩く動き、包絡は 2 つの山の滑らかな形、帯の有声/無声は低い帯ほど有声。
fn speech_like(n: usize, seed: u64) -> Vec<MbeParams> {
    let mut rng = Rng(seed);
    let mut f0 = 140.0f32;
    let mut level = 7.0f32;
    (0..n)
        .map(|_| {
            f0 = (f0 * (1.0 + 0.04 * (rng.unit() - 0.5))).clamp(80.0, 250.0);
            level = (level + 0.6 * (rng.unit() - 0.5)).clamp(3.0, 10.0);
            let w0 = 2.0 * core::f32::consts::PI * f0 / 8000.0;
            let l = mbe::analysis::harmonics_of(w0 as f64);
            let f1 = 500.0 + 300.0 * rng.unit();
            let f2 = 1500.0 + 600.0 * rng.unit();
            let cut = 0.3 + 0.7 * rng.unit();
            let mut voiced = [false; MAX_L + 1];
            let mut m = [0.0f32; MAX_L + 1];
            let mut log2_m = [0.0f32; MAX_L + 1];
            for idx in 1..=l {
                let f = idx as f32 * f0;
                let env = level - f / 900.0
                    + 2.0 * (-((f - f1) / 250.0).powi(2)).exp()
                    + 1.5 * (-((f - f2) / 350.0).powi(2)).exp();
                log2_m[idx] = env;
                m[idx] = env.exp2();
                voiced[idx] = (idx as f32) < cut * l as f32;
            }
            MbeParams {
                kind: ParamKind::Voice,
                w0,
                l,
                voiced,
                log2_m,
                m,
                gamma: 0.0,
            }
        })
        .collect()
}

/// 9 バイト → 誤り訂正 → 欄が同じ、通しの復号器が符号器の記録したパラメータを再構成する。量子化の誤差も測る。
#[test]
fn dstar_encoder_bytes_decode_to_the_same_fields() {
    let mut enc = dstar::encoder::Encoder::new();
    let mut dec = dstar::decoder::Decoder::new();
    let (mut se, mut n) = (0.0f64, 0usize);
    for (i, p) in speech_like(600, 0x5eed).iter().enumerate() {
        let e = enc.encode_params(p);
        let fr = dstar::fec::decode_bytes(&e.frame);
        assert_eq!(fr.error_total(), 0);
        assert_eq!(dstar::frame::Fields::from_bits(&e.speech), e.fields);
        let o = dec.decode_bytes(&e.frame);
        assert_eq!(o.fields, e.fields);
        assert_eq!(o.action, dstar::decoder::FrameAction::Normal);
        let op = o.params.expect("音声フレーム");
        assert_eq!(op.l, e.params.l);
        assert_eq!(op.w0, e.params.w0);
        assert_eq!(&op.log2_m[..], &e.params.log2_m[..], "フレーム {i}");
        if i >= 2 {
            for idx in 1..=e.params.l {
                let d = e.params.m[idx].log2() - e.target.m[idx].log2();
                se += (d as f64).powi(2);
                n += 1;
            }
        }
    }
    let rms_db = 6.0206 * (se / n as f64).sqrt();
    eprintln!("D-STAR の量子化の誤差（log2 振幅の RMS）: {rms_db:.2}dB");
    assert!(rms_db < 3.0, "{rms_db}");
}
