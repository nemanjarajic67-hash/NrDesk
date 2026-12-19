pub const W: usize = 480;
pub const H: usize = 270;
pub const LAKE: usize = 174;
const MOON: i32 = 315;
pub const NAMES: [&str; 3] = ["Alpine dusk", "Polar night", "Apricot bay"];
const PALETTES: [[u32; 8]; 3] = [
    [
        0x100e34, 0x564487, 0xff998e, 0xffedc7, 0x704473, 0x382c59, 0x181735, 0x090d21,
    ],
    [
        0x030d22, 0x075063, 0x65e6bf, 0xe4ffdd, 0x156175, 0x0b394f, 0x082134, 0x040e1c,
    ],
    [
        0x362145, 0xd55959, 0xffc56c, 0xfff1bd, 0xb44e4c, 0x692e46, 0x301c34, 0x130f22,
    ],
];
fn mix(a: u32, b: u32, t: u32) -> u32 {
    let c = |k: u32| (((a >> k & 255) * (256 - t) + (b >> k & 255) * t) >> 8) << k;
    c(0) | c(8) | c(16)
}
fn hash(mut a: u32) -> u32 {
    a ^= a >> 16;
    a = a.wrapping_mul(0x7feb352d);
    a ^= a >> 15;
    a = a.wrapping_mul(0x846ca68b);
    a ^ (a >> 16)
}
pub struct Scene {
    base: Vec<u32>,
    pub pixels: Vec<u32>,
    light: u32,
}
impl Scene {
    pub fn new(theme: usize) -> Self {
        let p = PALETTES[theme];
        let mut b = vec![0; W * H];
        for y in 0..LAKE {
            let sky = if y < 100 {
                mix(p[0], p[1], y as u32 * 256 / 100)
            } else {
                mix(p[1], p[2], (y - 100) as u32 * 256 / 74)
            };
            for x in 0..W {
                let r = ((x as i32 - MOON).pow(2) + (y as i32 - 92).pow(2)) as u32;
                b[y * W + x] = if r < 24 * 24 {
                    p[3]
                } else {
                    mix(sky, p[2], 240000 / (r + 1200))
                };
            }
        }
        for layer in 0..3 {
            for x in 0..W {
                let mut h = 0;
                for (step, amp) in [(64, 40), (24, 14), (9, 6), (3, 3), (1, 2)] {
                    let n = |i: usize| hash((i + step * 157 + layer * 811) as u32) as usize % amp;
                    h += (n(x / step) * (step - x % step) + n(x / step + 1) * (x % step)) / step;
                }
                let valley = (x as i32 - MOON).unsigned_abs().min(130) as usize;
                let top = (117 + layer * 18 + h / 2 - valley * (3 - layer) / 10).min(LAKE - 1);
                for y in top..LAKE {
                    b[y * W + x] = mix(p[4 + layer], p[2], ((y - top) * 2).min(75) as u32);
                }
            }
        }
        for y in LAKE..H {
            let depth = y - LAKE;
            for x in 0..W {
                let drift = hash(y as u32) % ((depth / 3 + 2) as u32);
                let sx = (x + drift as usize).saturating_sub(depth / 6).min(W - 1);
                let reflection = b[(LAKE - 1 - depth) * W + sx];
                b[y * W + x] = mix(reflection, p[6], 85 + depth as u32);
            }
        }
        // Foreground pines on two rocky banks.
        for i in 0..145 {
            let seed = hash(i + 347);
            let d = (seed % 135) as usize;
            let x = if i % 3 == 0 { W - 1 - d * 2 / 3 } else { d };
            let ground = 229 - d / 5 + (seed % 7) as usize;
            let height = 6 + (seed as usize / 177 % 85) * (140 - d) / 140;
            for j in 0..H {
                let width = if j >= ground {
                    if j > ground + 10 {
                        continue;
                    } else {
                        (j - ground) / 2 + 2
                    }
                } else if j + height >= ground {
                    let k = j + height - ground;
                    (k * 2 / 3 + k % 7 + hash((i * 300 + j as u32) + 1) as usize % 4) / 5
                } else {
                    continue;
                };
                b[j * W + x.saturating_sub(width)..j * W + (x + width + 1).min(W)].fill(p[7]);
            }
        }
        for y in 204..H {
            let a = y - 204;
            let noise = hash(y as u32) as usize % 10;
            let left = if a < 12 { a * 12 } else { 144 - (a - 12) * 2 } + noise;
            let right = if a < 13 { a * 7 } else { 91 - (a - 13) * 3 / 2 } + noise;
            b[y * W..y * W + left].fill(p[7]);
            b[(y + 1) * W - right..(y + 1) * W].fill(p[7]);
        }
        Self {
            pixels: b.clone(),
            base: b,
            light: p[3],
        }
    }
    pub fn frame(&mut self, t: u32) {
        self.pixels[W * LAKE..].copy_from_slice(&self.base[W * LAKE..]);
        for i in 1..125 {
            let s = hash(i);
            let k = s as usize % (W * 88);
            let a = (s.wrapping_add(t.wrapping_mul(2 + i % 4)) % 512).abs_diff(256);
            self.pixels[k] = mix(self.base[k], self.light, a * 3 / 4);
        }
        for i in 1..680 {
            let s = hash(i + 500);
            let y = s as usize % (H - LAKE);
            let phase = t.wrapping_add(s) % 64;
            let x = (hash(i + 5000) as usize % W + phase as usize / 4) % W;
            let k = (y + LAKE) * W + x;
            let dx = (x as i32 - MOON).unsigned_abs();
            let shine = if dx < 12 + y as u32 / 4 {
                7
            } else if dx < 44 + y as u32 / 2 {
                3
            } else {
                1
            };
            let a = shine * (32 - phase.abs_diff(32));
            for j in k..k + (2 + y / 18).min(W - x) {
                if self.base[j] != self.base[W * H - 1] {
                    self.pixels[j] = mix(self.base[j], self.light, a);
                }
            }
        }
    }
}
#[test]
fn animated() {
    for theme in 0..3 {
        let mut s = Scene::new(theme);
        s.frame(0);
        let a = s.pixels.clone();
        s.frame(u32::MAX);
        assert_ne!(a, s.pixels);
        s.frame(0);
        assert_eq!(a, s.pixels);
    }
}
