//! D-STAR の符号器を WAV で試す。
//!
//! 使い方:
//! - `dstar_encoder_wav enc <in.wav> <out接頭辞>`: 8kHz mono 16bit の WAV を符号化し、`<接頭辞>.ambe`（9 バイトの列）と
//!   mbe で復号した `<接頭辞>_mbe.wav` を書く。符号の遅れ（3 フレーム）を詰めて原音と揃え、フレームの音量の相関・平均の差を出す。
//! - `dstar_encoder_wav tandem <in.ambe>`: 別の符号器（例えば実チップ）が作った `.ambe` を mbe で復号し、それを本符号器で
//!   符号化し直して、欄ごとの一致・差を出す（b0 の差の分布、b1 の一致、b2 の差の平均）。
use mbe::dstar::decoder::Decoder;
use mbe::dstar::encoder::Encoder;

fn read_wav(path: &str) -> Vec<i16> {
    let d = std::fs::read(path).expect("WAV");
    assert!(&d[0..4] == b"RIFF" && &d[8..12] == b"WAVE", "WAV でない");
    let mut i = 12;
    let (mut ch, mut rate, mut bits) = (0u16, 0u32, 0u16);
    while i + 8 <= d.len() {
        let id = &d[i..i + 4];
        let n = u32::from_le_bytes(d[i + 4..i + 8].try_into().unwrap()) as usize;
        let body = &d[i + 8..(i + 8 + n).min(d.len())];
        if id == b"fmt " {
            ch = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            assert!(
                ch == 1 && rate == 8000 && bits == 16,
                "8kHz mono 16bit だけ"
            );
            return body
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]))
                .collect();
        }
        i += 8 + n + (n & 1);
    }
    panic!("data が無い");
}

fn write_wav(path: &str, pcm: &[i16]) {
    let mut b = Vec::new();
    let data = (pcm.len() * 2) as u32;
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    for v in [1u16, 1] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for v in [8000u32, 16000] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    for v in [2u16, 16] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for s in pcm {
        b.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(path, b).expect("WAV");
}

fn level_db(x: &[i16]) -> f64 {
    let e: f64 = x.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / x.len() as f64;
    (10.0 * (e / (32768.0f64 * 32768.0)).max(1e-10).log10()).max(-100.0)
}

fn enc(input: &str, prefix: &str) {
    let pcm = read_wav(input);
    let mut enc = Encoder::new();
    let mut dec = Decoder::new();
    let lat = Encoder::LATENCY_FRAMES;
    let n = pcm.len() / 160 + lat;
    let (mut ambe, mut out) = (Vec::new(), Vec::new());
    let t0 = std::time::Instant::now();
    for f in 0..n {
        let mut x = [0i16; 160];
        let s = f * 160;
        for (i, v) in x.iter_mut().enumerate() {
            *v = pcm.get(s + i).copied().unwrap_or(0);
        }
        let frame = enc.encode_bytes(&x);
        ambe.extend_from_slice(&frame);
        out.extend_from_slice(&dec.decode_bytes(&frame).pcm);
    }
    let us = t0.elapsed().as_secs_f64() * 1e6 / n as f64;
    std::fs::write(format!("{prefix}.ambe"), &ambe).expect("ambe");
    let out = &out[lat * 160..];
    write_wav(&format!("{prefix}_mbe.wav"), out);

    // フレームの音量（原音の最大 − 40dB 以上のフレーム）
    let frames = pcm.len() / 160;
    let la: Vec<f64> = (0..frames)
        .map(|f| level_db(&pcm[f * 160..f * 160 + 160]))
        .collect();
    let lb: Vec<f64> = (0..frames)
        .map(|f| level_db(&out[f * 160..f * 160 + 160]))
        .collect();
    let max = la.iter().cloned().fold(-100.0, f64::max);
    let idx: Vec<usize> = (0..frames).filter(|&i| la[i] > max - 40.0).collect();
    let m = idx.len() as f64;
    let (ma, mb) = (
        idx.iter().map(|&i| la[i]).sum::<f64>() / m,
        idx.iter().map(|&i| lb[i]).sum::<f64>() / m,
    );
    let cov: f64 = idx.iter().map(|&i| (la[i] - ma) * (lb[i] - mb)).sum();
    let va: f64 = idx.iter().map(|&i| (la[i] - ma).powi(2)).sum();
    let vb: f64 = idx.iter().map(|&i| (lb[i] - mb).powi(2)).sum();
    println!(
        "フレーム {frames}（有効 {}）、音量の相関 {:.4}、平均の差（mbe − 原音）{:+.2}dB、符号化 {us:.0}µs/フレーム（復号込み）",
        idx.len(),
        cov / (va * vb).sqrt(),
        mb - ma
    );
}

fn tandem(input: &str) {
    let d = std::fs::read(input).expect("ambe");
    let off = if d.starts_with(b"AMBE") { 4 } else { 0 };
    let frames: Vec<[u8; 9]> = d[off..].as_chunks::<9>().0.to_vec();
    let mut dec = Decoder::new();
    let mut enc = Encoder::new();
    let lat = Encoder::LATENCY_FRAMES;
    let mut ours = Vec::new();
    let mut theirs = Vec::new();
    for f in frames.iter().chain(std::iter::repeat_n(&[0u8; 9], lat)) {
        let o = if theirs.len() < frames.len() {
            let o = dec.decode_bytes(f);
            theirs.push((o.fields, o.params.is_some(), o.pcm));
            o.pcm
        } else {
            [0i16; 160]
        };
        let (e, _) = enc.encode(&o);
        ours.push(e.fields);
    }
    let ours = &ours[lat..];
    let (mut n, mut b0_same, mut b0_near, mut b1_same, mut db2, mut ab2) = (0, 0, 0, 0, 0.0, 0.0);
    let mut hist = std::collections::BTreeMap::new();
    for (i, (t, voice, pcm)) in theirs.iter().enumerate() {
        if !voice || t.b0 > 123 || level_db(pcm) < -45.0 {
            continue;
        }
        let o = &ours[i];
        n += 1;
        let d0 = o.b0 as i32 - t.b0 as i32;
        *hist.entry(d0.clamp(-10, 10)).or_insert(0) += 1;
        b0_same += (d0 == 0) as u32;
        b0_near += (d0.abs() <= 2) as u32;
        b1_same += (o.b1 == t.b1) as u32;
        db2 += o.b2 as f64 - t.b2 as f64;
        ab2 += (o.b2 as f64 - t.b2 as f64).abs();
    }
    let nf = n as f64;
    println!(
        "音声フレーム（−45dBFS 以上）{n}: b0 一致 {:.1}%、±2 以内 {:.1}%、b1 一致 {:.1}%、b2 の差 平均 {:+.2}・絶対値の平均 {:.2}（1 段 ≈ 0.14 log2）",
        100.0 * b0_same as f64 / nf,
        100.0 * b0_near as f64 / nf,
        100.0 * b1_same as f64 / nf,
        db2 / nf,
        ab2 / nf
    );
    println!("b0 の差（ours − theirs、±10 で切る）: {hist:?}");
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("enc") if a.len() == 4 => enc(&a[2], &a[3]),
        Some("tandem") if a.len() == 3 => tandem(&a[2]),
        _ => {
            eprintln!("usage: dstar_encoder_wav enc <in.wav> <out接頭辞> | tandem <in.ambe>");
            std::process::exit(2);
        }
    }
}
