use wasm_bindgen::prelude::*;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

const WIN: usize = 256;          // 分析窗口（约 4s @60Hz）
const FFT_N: usize = 256;        // FFT 点数

#[wasm_bindgen]
pub struct Engine {
    sample_rate: f32,
    // 环形缓冲：加速度合矢量(去重力后)、陀螺仪角速度合矢量
    acc_buf: Vec<f32>,
    gyro_buf: Vec<f32>,
    idx: usize,
    count: usize,
    // 上一次重力估计（低通）
    gravity: [f32; 3],
    // 判别阈值（可由标定接口覆盖）
    vib_on: f32,       // 发动机运转振动能量阈值
    action_on: f32,    // 液压动作低频方差阈值
    gyro_on: f32,      // 角速度方差阈值
    // 状态平滑
    history: Vec<u8>,
    fft: Arc<dyn RealToComplex<f32>>,
    scratch_in: Vec<f32>,
    scratch_out: Vec<realfft::num_complex::Complex<f32>>,
}

#[wasm_bindgen]
impl Engine {
    #[wasm_bindgen(constructor)]
    pub fn new(sample_rate: f32) -> Engine {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_N);
        Engine {
            sample_rate,
            acc_buf: vec![0.0; WIN],
            gyro_buf: vec![0.0; WIN],
            idx: 0,
            count: 0,
            gravity: [0.0, 0.0, 0.0],
            vib_on: 0.35,
            action_on: 0.60,
            gyro_on: 8.0,
            history: Vec::with_capacity(8),
            scratch_in: vec![0.0; FFT_N],
            scratch_out: vec![realfft::num_complex::Complex::new(0.0, 0.0); FFT_N / 2 + 1],
            fft,
        }
    }

    /// 写入一帧加速度（含重力，m/s²）和陀螺仪（°/s）
    pub fn push(&mut self, ax: f32, ay: f32, az: f32, gx: f32, gy: f32, gz: f32) {
        // 低通估计重力（alpha 越小越稳）
        let a = 0.02;
        self.gravity[0] = self.gravity[0] * (1.0 - a) + ax * a;
        self.gravity[1] = self.gravity[1] * (1.0 - a) + ay * a;
        self.gravity[2] = self.gravity[2] * (1.0 - a) + az * a;

        // 去重力后的线性加速度模长
        let lx = ax - self.gravity[0];
        let ly = ay - self.gravity[1];
        let lz = az - self.gravity[2];
        let lin = (lx * lx + ly * ly + lz * lz).sqrt();

        // 角速度模长
        let gmag = (gx * gx + gy * gy + gz * gz).sqrt();

        self.acc_buf[self.idx] = lin;
        self.gyro_buf[self.idx] = gmag;
        self.idx = (self.idx + 1) % WIN;
        if self.count < WIN { self.count += 1; }
    }

    /// 标定：在已知状态下采一段，自动设定阈值
    /// state: 0=关停, 1=怠速, 2=作业
    pub fn calibrate(&mut self, state: u8) {
        let (vib, action, gyro) = self.compute_features();
        match state {
            0 => { // 关停：振动/动作都应很低，阈值设在其上方
                self.vib_on = vib * 3.0 + 0.05;
                self.action_on = action * 3.0 + 0.05;
                self.gyro_on = gyro * 3.0 + 1.0;
            }
            1 => { // 怠速：振动有、动作低
                self.vib_on = vib * 0.6;
                self.action_on = action * 3.0 + 0.05;
                self.gyro_on = gyro * 3.0 + 1.0;
            }
            2 => { // 作业：动作/角速度高
                self.action_on = action * 0.6;
                self.gyro_on = gyro * 0.6;
            }
            _ => {}
        }
    }

    fn compute_features(&mut self) -> (f32, f32, f32) {
        let n = self.count.max(1);
        // 1) 低频动作：线性加速度方差
        let mut mean = 0.0f32;
        for i in 0..n { mean += self.acc_buf[i]; }
        mean /= n as f32;
        let mut var = 0.0f32;
        for i in 0..n { let d = self.acc_buf[i] - mean; var += d * d; }
        var /= n as f32;

        // 2) 角速度方差
        let mut gmean = 0.0f32;
        for i in 0..n { gmean += self.gyro_buf[i]; }
        gmean /= n as f32;
        let mut gvar = 0.0f32;
        for i in 0..n { let d = self.gyro_buf[i] - gmean; gvar += d * d; }
        gvar /= n as f32;

        // 3) 高频振动能量：用 FFT 谱在 8–60Hz 的能量
        let vib = self.band_energy(8.0, 60.0);
        (vib, var, gvar)
    }

    fn band_energy(&mut self, lo: f32, hi: f32) -> f32 {
        // 拷贝最新 FFT_N 个样本到输入缓冲（不足补零）
        let n = self.count.min(FFT_N);
        for i in 0..FFT_N {
            self.scratch_in[i] = if i < n {
                let src = (self.idx + WIN - n + i) % WIN;
                self.acc_buf[src]
            } else { 0.0 };
        }
        // 去均值
        let m: f32 = self.scratch_in.iter().take(n).sum::<f32>() / n.max(1) as f32;
        for i in 0..n { self.scratch_in[i] -= m; }

        let mut buf = self.scratch_in.clone();
        if self.fft.process(&mut buf, &mut self.scratch_out).is_err() {
            return 0.0;
        }
        let bin_hz = self.sample_rate / FFT_N as f32;
        let mut e = 0.0f32;
        for (i, c) in self.scratch_out.iter().enumerate() {
            let f = i as f32 * bin_hz;
            if f >= lo && f <= hi { e += c.norm_sqr(); }
        }
        (e / n.max(1) as f32).sqrt()
    }

    /// 返回 [state, confidence]；state: 0=关停 1=怠速 2=作业
    pub fn analyze(&mut self) -> Vec<f32> {
        let (vib, action, gvar) = self.compute_features();

        // 分层判别
        let engine_on = vib > self.vib_on;
        let working = action > self.action_on || gvar > self.gyro_on;

        let raw_state: u8 = if !engine_on {
            0
        } else if working {
            2
        } else {
            1
        };

        // 平滑：最近 5 次多数投票
        self.history.push(raw_state);
        if self.history.len() > 5 { self.history.remove(0); }
        let mut cnt = [0u32; 3];
        for &s in &self.history { cnt[s as usize] += 1; }
        let (state, votes) = cnt.iter().enumerate()
            .max_by_key(|(_, &c)| c).map(|(i, &c)| (i as u8, c)).unwrap();

        let conf = votes as f32 / self.history.len() as f32;
        vec![state as f32, conf, vib, action, gvar]
    }
}